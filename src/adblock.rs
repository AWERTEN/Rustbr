use std::{
    collections::HashSet,
    sync::{Arc, RwLock},
};

const DEFAULT_BLOCKED_DOMAINS: &[&str] = &[
    "doubleclick.net",
    "googlesyndication.com",
    "googleadservices.com",
    "adservice.google.com",
    "an.yandex.ru",
    "mc.yandex.ru",
    "adfox.ru",
    "ads.vk.com",
    "taboola.com",
    "outbrain.com",
    "criteo.com",
    "mgid.com",
    "popads.net",
];

struct AdBlockState {
    enabled: bool,
    whitelist: HashSet<String>,
    blocked_domains: &'static [&'static str],
}

#[derive(Clone)]
pub struct AdBlocker(Arc<RwLock<AdBlockState>>);

impl Default for AdBlocker {
    fn default() -> Self {
        Self(Arc::new(RwLock::new(AdBlockState {
            enabled: true,
            whitelist: HashSet::new(),
            blocked_domains: DEFAULT_BLOCKED_DOMAINS,
        })))
    }
}

#[inline]
fn host_matches(host: &str, domain: &str) -> bool {
    host == domain
        || (host.len() > domain.len()
            && host.ends_with(domain)
            && host.as_bytes()[host.len() - domain.len() - 1] == b'.')
}

impl AdBlocker {
    pub fn enabled(&self) -> bool {
        self.0.read().map(|s| s.enabled).unwrap_or(true)
    }

    pub fn set_enabled(&self, enabled: bool) {
        if let Ok(mut s) = self.0.write() {
            s.enabled = enabled;
        }
    }

    pub fn is_whitelisted(&self, host: &str) -> bool {
        self.0
            .read()
            .map(|s| s.whitelist.contains(host))
            .unwrap_or(false)
    }

    pub fn toggle_host(&self, host: String) -> bool {
        if let Ok(mut s) = self.0.write() {
            if !s.whitelist.remove(&host) {
                s.whitelist.insert(host);
                return true;
            }
        }
        false
    }

    pub fn rules_count(&self) -> usize {
        self.0
            .read()
            .map(|s| s.blocked_domains.len())
            .unwrap_or(0)
    }

    pub fn is_blocked_url(&self, raw_url: &str) -> bool {
        let Ok(state) = self.0.read() else {
            return false;
        };
        if !state.enabled {
            return false;
        }
        let Ok(parsed) = url::Url::parse(raw_url) else {
            return false;
        };
        let Some(host) = parsed.host_str() else {
            return false;
        };
        if state.whitelist.contains(host) {
            return false;
        }
        state.blocked_domains.iter().any(|d| host_matches(host, d))
    }

    pub fn build_injection_script(&self) -> String {
        let Ok(state) = self.0.read() else {
            return String::new();
        };
        let domains_json = serde_json::to_string(state.blocked_domains).unwrap_or_default();
        let whitelist_json = serde_json::to_string(&state.whitelist).unwrap_or_default();
        let enabled = state.enabled;

        format!(
            r#"
            (() => {{
                if (window.__kleverAdblockInstalled) return;
                window.__kleverAdblockInstalled = true;

                const blocked = {domains_json};
                const cfg = {{ enabled: {enabled}, whitelist: new Set({whitelist_json}) }};
                const CSS_ID = '__klever_adblock_css';
                const CSS_RULES = `
                    [id*="adfox"], [class*="adfox"], [class*="yandex_rtb"],
                    ins.adsbygoogle, iframe[src*="doubleclick"], iframe[src*="googlesyndication"],
                    .ad-banner, .ads-container, [data-ad-slot] {{
                        display: none !important;
                    }}
                `;

                const isActive = () => cfg.enabled && !cfg.whitelist.has(location.hostname);

                const isBlocked = (u) => {{
                    if (!isActive() || !u) return false;
                    try {{
                        const h = new URL(u, location.href).hostname;
                        return blocked.some(d => h === d || h.endsWith('.' + d));
                    }} catch {{ return false; }}
                }};

                const applyCss = () => {{
                    const existing = document.getElementById(CSS_ID);
                    if (isActive()) {{
                        if (existing) return;
                        const target = document.head || document.documentElement;
                        if (!target) return;
                        const style = document.createElement('style');
                        style.id = CSS_ID;
                        style.textContent = CSS_RULES;
                        target.appendChild(style);
                    }} else if (existing) {{
                        existing.remove();
                    }}
                }};

                if (document.documentElement) applyCss();
                document.addEventListener('DOMContentLoaded', applyCss, {{ once: true }});

                const origFetch = window.fetch;
                window.fetch = function(...args) {{
                    const target = typeof args[0] === 'string' ? args[0] : args[0]?.url;
                    if (isBlocked(target)) {{
                        return Promise.resolve(new Response('', {{ status: 204 }}));
                    }}
                    return origFetch.apply(this, args);
                }};

                const origOpen = XMLHttpRequest.prototype.open;
                const origSend = XMLHttpRequest.prototype.send;
                XMLHttpRequest.prototype.open = function(method, url, ...rest) {{
                    this.__kbBlocked = isBlocked(typeof url === 'string' ? url : String(url));
                    return origOpen.call(this, method, url, ...rest);
                }};
                XMLHttpRequest.prototype.send = function(...args) {{
                    if (this.__kbBlocked) return;
                    return origSend.apply(this, args);
                }};

                window.__kleverSetAdblock = (en, wl) => {{
                    cfg.enabled = !!en;
                    cfg.whitelist = new Set(wl || []);
                    applyCss();
                }};
            }})();
            "#
        )
    }

    pub fn build_live_update_script(&self) -> String {
        let Ok(state) = self.0.read() else {
            return String::new();
        };
        let whitelist_json = serde_json::to_string(&state.whitelist).unwrap_or_default();
        format!(
            "window.__kleverSetAdblock && window.__kleverSetAdblock({}, {});",
            state.enabled, whitelist_json
        )
    }
}
