use crate::{adblock::AdBlocker, settings::SearchEngine};
use eframe::egui;
use std::{
    path::Path,
    sync::mpsc::{self, Receiver, Sender},
    time::{Duration, Instant},
};
use wry::{
    dpi::{LogicalPosition, LogicalSize},
    PageLoadEvent, Rect, WebContext, WebView, WebViewBuilder,
};

pub const NEWTAB_URL: &str = "klever://newtab";

const DESKTOP_USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36";

pub enum BrowserEvent {
    TitleChanged(usize, String),
    UrlChanged(usize, String),
    OpenNewTab(String, bool),
}

pub struct Tab {
    pub id: usize,
    pub title: String,
    pub url: String,
    pub incognito: bool,
    pub last_active: Instant,
    webview: Option<WebView>,
    visible: bool,
    last_bounds: Option<(i32, i32, i32, i32)>,
}

impl Tab {
    pub fn is_newtab(&self) -> bool {
        self.url == NEWTAB_URL
    }

    pub fn is_sleeping(&self) -> bool {
        !self.is_newtab() && self.webview.is_none()
    }

    pub fn has_live_webview(&self) -> bool {
        self.webview.is_some()
    }
}

pub struct BrowserEngine {
    web_context: WebContext,
    pub adblock: AdBlocker,
    pub tabs: Vec<Tab>,
    pub active_tab: usize,
    next_id: usize,
    closed_history: Vec<(String, String)>,
    tx: Sender<BrowserEvent>,
    rx: Receiver<BrowserEvent>,
}

impl BrowserEngine {
    pub fn new(data_dir: &Path, adblock_enabled: bool, adblock_strict: bool) -> Self {
        let (tx, rx) = mpsc::channel();
        let web_context = WebContext::new(Some(data_dir.join("profile")));
        let first_tab = Tab {
            id: 1,
            title: "Новая вкладка".to_string(),
            url: NEWTAB_URL.to_string(),
            incognito: false,
            last_active: Instant::now(),
            webview: None,
            visible: false,
            last_bounds: None,
        };
        Self {
            web_context,
            adblock: AdBlocker::new(adblock_enabled, adblock_strict),
            tabs: vec![first_tab],
            active_tab: 1,
            next_id: 2,
            closed_history: Vec::new(),
            tx,
            rx,
        }
    }

    pub fn active_tab(&self) -> Option<&Tab> {
        self.tabs.iter().find(|t| t.id == self.active_tab)
    }

    pub fn active_url(&self) -> &str {
        self.active_tab()
            .map(|t| t.url.as_str())
            .unwrap_or(NEWTAB_URL)
    }

    pub fn active_title(&self) -> &str {
        self.active_tab()
            .map(|t| t.title.as_str())
            .unwrap_or("Новая вкладка")
    }

    pub fn active_host(&self) -> String {
        url::Url::parse(self.active_url())
            .ok()
            .and_then(|u| u.host_str().map(str::to_string))
            .unwrap_or_default()
    }

    pub fn live_webviews_count(&self) -> usize {
        self.tabs.iter().filter(|t| t.has_live_webview()).count()
    }

    pub fn normalize_url(raw: &str, https_only: bool, engine: SearchEngine) -> String {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed == NEWTAB_URL {
            return NEWTAB_URL.to_string();
        }
        let lower = trimmed.to_ascii_lowercase();
        if lower.starts_with("file://")
            || lower.starts_with("javascript:")
            || lower.starts_with("vbscript:")
        {
            return NEWTAB_URL.to_string();
        }
        if trimmed.starts_with("http://") {
            if https_only {
                return format!("https://{}", &trimmed[7..]);
            }
            return trimmed.to_string();
        }
        if trimmed.starts_with("https://") {
            return trimmed.to_string();
        }
        if trimmed.contains('.') && !trimmed.contains(char::is_whitespace) {
            return format!("https://{trimmed}");
        }
        engine.search_url(trimmed)
    }

    pub fn add_tab(&mut self, url: String, incognito: bool) {
        let id = self.next_id;
        self.next_id += 1;
        let title = if url == NEWTAB_URL {
            if incognito {
                "Инкогнито".to_string()
            } else {
                "Новая вкладка".to_string()
            }
        } else {
            url.clone()
        };
        self.tabs.push(Tab {
            id,
            title,
            url,
            incognito,
            last_active: Instant::now(),
            webview: None,
            visible: false,
            last_bounds: None,
        });
        self.active_tab = id;
    }

    pub fn close_tab(&mut self, id: usize) {
        if let Some(pos) = self.tabs.iter().position(|t| t.id == id) {
            let removed = self.tabs.remove(pos);
            if !removed.is_newtab() && !removed.incognito {
                self.closed_history.push((removed.title, removed.url));
                if self.closed_history.len() > 25 {
                    self.closed_history.remove(0);
                }
            }
            if self.tabs.is_empty() {
                self.add_tab(NEWTAB_URL.to_string(), false);
            } else if self.active_tab == id {
                let next_idx = pos.min(self.tabs.len() - 1);
                self.active_tab = self.tabs[next_idx].id;
            }
        }
    }

    pub fn reopen_closed_tab(&mut self) -> bool {
        if let Some((title, url)) = self.closed_history.pop() {
            self.add_tab(url, false);
            if let Some(last) = self.tabs.last_mut() {
                last.title = title;
            }
            true
        } else {
            false
        }
    }

    pub fn navigate_active(&mut self, raw: &str, https_only: bool, engine: SearchEngine) {
        let norm = Self::normalize_url(raw, https_only, engine);
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == self.active_tab) {
            tab.url = norm.clone();
            if norm == NEWTAB_URL {
                tab.title = if tab.incognito {
                    "Инкогнито".to_string()
                } else {
                    "Новая вкладка".to_string()
                };
                tab.webview = None;
                tab.visible = false;
                tab.last_bounds = None;
            } else if let Some(wv) = &tab.webview {
                let _ = wv.load_url(&norm);
            }
        }
    }

    pub fn go_back(&self) {
        if let Some(wv) = self.active_tab().and_then(|t| t.webview.as_ref()) {
            let _ = wv.evaluate_script("history.back()");
        }
    }

    pub fn go_forward(&self) {
        if let Some(wv) = self.active_tab().and_then(|t| t.webview.as_ref()) {
            let _ = wv.evaluate_script("history.forward()");
        }
    }

    pub fn reload(&self) {
        if let Some(wv) = self.active_tab().and_then(|t| t.webview.as_ref()) {
            let _ = wv.evaluate_script("location.reload()");
        }
    }

    pub fn broadcast_adblock_update(&self) {
        let js = self.adblock.build_live_update_script();
        for tab in &self.tabs {
            if let Some(wv) = &tab.webview {
                let _ = wv.evaluate_script(&js);
            }
        }
    }

    pub fn clear_all_browsing_data(&mut self) {
        self.closed_history.clear();
        for tab in &self.tabs {
            if let Some(wv) = &tab.webview {
                let _ = wv.clear_all_browsing_data();
            }
        }
    }

    pub fn sleep_inactive_tabs(&mut self, timeout: Duration, force_now: bool) -> usize {
        let now = Instant::now();
        let mut count = 0;
        for tab in &mut self.tabs {
            if tab.id != self.active_tab
                && !tab.incognito
                && tab.webview.is_some()
                && (force_now || now.duration_since(tab.last_active) >= timeout)
            {
                tab.webview = None;
                tab.visible = false;
                tab.last_bounds = None;
                count += 1;
            }
        }
        count
    }

    pub fn poll_events(&mut self) -> bool {
        let mut active_url_updated = false;
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                BrowserEvent::TitleChanged(id, title) => {
                    if !title.is_empty() {
                        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                            tab.title = title;
                        }
                    }
                }
                BrowserEvent::UrlChanged(id, url) => {
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                        if tab.url != url {
                            tab.url = url;
                            if id == self.active_tab {
                                active_url_updated = true;
                            }
                        }
                    }
                }
                BrowserEvent::OpenNewTab(url, incognito) => {
                    self.add_tab(url, incognito);
                    active_url_updated = true;
                }
            }
        }
        active_url_updated
    }

    pub fn sync_webview(
        &mut self,
        frame: &eframe::Frame,
        ctx: &egui::Context,
        content_rect: egui::Rect,
        hide_overlay: bool,
    ) {
        let valid_size = content_rect.width() >= 10.0 && content_rect.height() >= 10.0;
        let bounds_key = (
            content_rect.min.x.round() as i32,
            content_rect.min.y.round() as i32,
            content_rect.width().round() as i32,
            content_rect.height().round() as i32,
        );
        let wry_rect = Rect {
            position: LogicalPosition::new(content_rect.min.x as f64, content_rect.min.y as f64)
                .into(),
            size: LogicalSize::new(content_rect.width() as f64, content_rect.height() as f64)
                .into(),
        };

        let active_tab = self.active_tab;
        let web_context = &mut self.web_context;
        let adblock = &self.adblock;
        let tx = &self.tx;

        for tab in &mut self.tabs {
            let should_show = tab.id == active_tab && !tab.is_newtab() && !hide_overlay && valid_size;
            if should_show {
                tab.last_active = Instant::now();
                if tab.webview.is_none() {
                    if let Ok(wv) = spawn_tab_webview(
                        web_context,
                        adblock,
                        frame,
                        ctx,
                        tx.clone(),
                        wry_rect,
                        tab.id,
                        tab.incognito,
                        &tab.url,
                    ) {
                        tab.webview = Some(wv);
                        tab.visible = true;
                        tab.last_bounds = Some(bounds_key);
                    }
                }
                if let Some(wv) = &tab.webview {
                    if tab.last_bounds != Some(bounds_key) {
                        let _ = wv.set_bounds(wry_rect);
                        tab.last_bounds = Some(bounds_key);
                    }
                    if !tab.visible {
                        let _ = wv.set_visible(true);
                        tab.visible = true;
                    }
                }
            } else if let Some(wv) = &tab.webview {
                if tab.visible {
                    let _ = wv.set_visible(false);
                    tab.visible = false;
                }
            }
        }
    }
}

fn is_allowed_scheme(target: &str) -> bool {
    let lower = target.trim().to_ascii_lowercase();
    !(lower.starts_with("file://")
        || lower.starts_with("javascript:")
        || lower.starts_with("vbscript:"))
}

#[allow(clippy::too_many_arguments)]
fn spawn_tab_webview(
    web_context: &mut WebContext,
    adblock: &AdBlocker,
    frame: &eframe::Frame,
    ctx: &egui::Context,
    tx: Sender<BrowserEvent>,
    rect: Rect,
    tab_id: usize,
    incognito: bool,
    url: &str,
) -> wry::Result<WebView> {
    let adblock_js = adblock.build_injection_script();
    let title_tx = tx.clone();
    let load_tx = tx.clone();
    let popup_tx = tx;
    let title_ctx = ctx.clone();
    let load_ctx = ctx.clone();
    let popup_ctx = ctx.clone();
    let nav_adblock = adblock.clone();
    let popup_adblock = adblock.clone();

    WebViewBuilder::with_web_context(web_context)
        .with_incognito(incognito)
        .with_bounds(rect)
        .with_user_agent(DESKTOP_USER_AGENT)
        .with_devtools(cfg!(debug_assertions))
        .with_url(url)
        .with_initialization_script(&adblock_js)
        .with_navigation_handler(move |target: String| {
            is_allowed_scheme(&target) && !nav_adblock.is_blocked_url(&target)
        })
        .with_new_window_req_handler(move |target: String| {
            if (target.starts_with("http://") || target.starts_with("https://"))
                && !popup_adblock.is_blocked_url(&target)
            {
                let _ = popup_tx.send(BrowserEvent::OpenNewTab(target, incognito));
                popup_ctx.request_repaint();
            }
            false
        })
        .with_on_page_load_handler(move |event, loaded_url| {
            if matches!(event, PageLoadEvent::Started | PageLoadEvent::Finished)
                && (loaded_url.starts_with("http://") || loaded_url.starts_with("https://"))
            {
                let _ = load_tx.send(BrowserEvent::UrlChanged(tab_id, loaded_url));
                load_ctx.request_repaint();
            }
        })
        .with_document_title_changed_handler(move |title| {
            let _ = title_tx.send(BrowserEvent::TitleChanged(tab_id, title));
            title_ctx.request_repaint();
        })
        .build_as_child(frame)
}
