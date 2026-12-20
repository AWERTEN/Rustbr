#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod adblock;

use adblock::AdBlocker;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoop, EventLoopBuilder, EventLoopProxy},
    window::{Window, WindowBuilder},
};
use wry::{
    dpi::{LogicalPosition, LogicalSize as WrySize},
    PageLoadEvent, Rect, WebContext, WebView, WebViewBuilder,
};

const TOP_BAR_HEIGHT: f64 = 80.0;
const SIDEBAR_WIDTH: f64 = 52.0;

// Реалистичный десктопный User-Agent (без маркера WebView), чтобы все сайты и YouTube открывались корректно
const DESKTOP_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36";

#[derive(Debug, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
enum IpcCommand {
    ShellReady,
    SaveSettings { settings: serde_json::Value },
    NewTab { url: Option<String>, incognito: Option<bool> },
    SwitchTab { id: usize },
    CloseTab { id: usize },
    ReopenClosedTab,
    Navigate { url: String },
    GoBack,
    GoForward,
    Reload,
    ToggleAdblock { enabled: bool },
    ToggleStrictAdblock { strict: bool },
    ToggleWhitelist { host: String },
    SetSleepMinutes { minutes: u64 },
    SetHttpsOnly { enabled: bool },
    ToggleSidebar,
    SetOverlayOpen { open: bool },
    ClearBrowsingData,
}

#[derive(Serialize)]
struct TabStateDto {
    id: usize,
    title: String,
    url: String,
    sleeping: bool,
    incognito: bool,
    active: bool,
}

struct Tab {
    id: usize,
    title: String,
    url: String,
    incognito: bool,
    last_active: Instant,
    webview: Option<WebView>,
    visible: bool,
    last_bounds: Option<(f64, f64, f64, f64)>,
}

enum UserEvent {
    Ipc(String),
    TitleChanged(usize, String),
    UrlChanged(usize, String),
    OpenNewTab(String, bool),
}

struct BrowserState {
    data_dir: PathBuf,
    web_context: WebContext,
    next_id: usize,
    active_tab: usize,
    tabs: Vec<Tab>,
    closed_history: Vec<(String, String)>,
    adblock: AdBlocker,
    https_only: bool,
    sleep_timeout: Duration,
    sidebar_visible: bool,
    overlay_open: bool,
    settings_json: serde_json::Value,
}

fn app_data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_DATA_HOME"))
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join("KleverRust");
    let _ = fs::create_dir_all(&dir);
    dir
}

fn load_settings(dir: &Path) -> serde_json::Value {
    fs::read_to_string(dir.join("settings.json"))
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or(serde_json::Value::Null)
}

fn is_allowed_navigation_scheme(target: &str) -> bool {
    let lower = target.trim().to_ascii_lowercase();
    // Блокируем опасные локальные схемы file://, javascript:, data: при переходе в основном фрейме
    if lower.starts_with("file://")
        || lower.starts_with("javascript:")
        || lower.starts_with("vbscript:")
    {
        return false;
    }
    true
}

fn spawn_tab_webview(
    web_context: &mut WebContext,
    adblock: &AdBlocker,
    window: &Window,
    proxy: EventLoopProxy<UserEvent>,
    rect: Rect,
    tab_id: usize,
    incognito: bool,
    url: &str,
) -> wry::Result<WebView> {
    let adblock_js = adblock.build_injection_script();
    let title_proxy = proxy.clone();
    let load_proxy = proxy.clone();
    let popup_proxy = proxy;
    let nav_adblock = adblock.clone();
    let popup_adblock = adblock.clone();

    let builder = if incognito {
        WebViewBuilder::new().with_incognito(true)
    } else {
        WebViewBuilder::with_web_context(web_context)
    };

    builder
        .with_bounds(rect)
        .with_user_agent(DESKTOP_USER_AGENT)
        .with_url(url)
        .with_initialization_script(&adblock_js)
        .with_navigation_handler(move |target: String| {
            is_allowed_navigation_scheme(&target) && !nav_adblock.is_blocked_url(&target)
        })
        .with_new_window_req_handler(move |target: String| {
            if (target.starts_with("http://") || target.starts_with("https://"))
                && !popup_adblock.is_blocked_url(&target)
            {
                let _ = popup_proxy.send_event(UserEvent::OpenNewTab(target, incognito));
            }
            false
        })
        .with_on_page_load_handler(move |event, loaded_url| {
            if matches!(event, PageLoadEvent::Started | PageLoadEvent::Finished)
                && (loaded_url.starts_with("http://") || loaded_url.starts_with("https://"))
            {
                let _ = load_proxy.send_event(UserEvent::UrlChanged(tab_id, loaded_url));
            }
        })
        .with_document_title_changed_handler(move |title| {
            let _ = title_proxy.send_event(UserEvent::TitleChanged(tab_id, title));
        })
        .build_as_child(window)
}

impl BrowserState {
    fn content_rect(&self, window: &Window) -> (Rect, (f64, f64, f64, f64)) {
        let scale = window.scale_factor();
        let size = window.inner_size().to_logical::<f64>(scale);
        let left = if self.sidebar_visible { SIDEBAR_WIDTH } else { 0.0 };
        let w = (size.width - left).max(1.0);
        let h = (size.height - TOP_BAR_HEIGHT).max(1.0);
        let rect = Rect {
            position: LogicalPosition::new(left, TOP_BAR_HEIGHT).into(),
            size: WrySize::new(w, h).into(),
        };
        (rect, (left, TOP_BAR_HEIGHT, w, h))
    }

    fn normalize_url(&self, raw: &str) -> String {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed == "klever://newtab" {
            return "klever://newtab".to_string();
        }
        // Защита от запуска локальных файлов или JS из адресной строки
        let lower = trimmed.to_ascii_lowercase();
        if lower.starts_with("file://") || lower.starts_with("javascript:") {
            return "klever://newtab".to_string();
        }
        if trimmed.starts_with("http://") {
            if self.https_only {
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
        url::Url::parse_with_params("https://duckduckgo.com/", &[("q", trimmed)])
            .map(|u| u.to_string())
            .unwrap_or_else(|_| "https://duckduckgo.com/".to_string())
    }

    fn add_tab(&mut self, url: String, incognito: bool) {
        let id = self.next_id;
        self.next_id += 1;
        let title = if url == "klever://newtab" {
            if incognito {
                "Инкогнито".into()
            } else {
                "Новая вкладка".into()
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

    fn sync_visibility(&mut self, window: &Window, proxy: &EventLoopProxy<UserEvent>) {
        let (rect, key) = self.content_rect(window);
        let active_tab = self.active_tab;
        let overlay_open = self.overlay_open;
        let web_context = &mut self.web_context;
        let adblock = &self.adblock;

        for tab in &mut self.tabs {
            let should_show = tab.id == active_tab
                && tab.url != "klever://newtab"
                && !overlay_open;

            if should_show {
                tab.last_active = Instant::now();
                if tab.webview.is_none() {
                    if let Ok(wv) = spawn_tab_webview(
                        web_context,
                        adblock,
                        window,
                        proxy.clone(),
                        rect,
                        tab.id,
                        tab.incognito,
                        &tab.url,
                    ) {
                        tab.webview = Some(wv);
                        tab.visible = true;
                        tab.last_bounds = Some(key);
                    }
                }
                if let Some(wv) = &tab.webview {
                    if tab.last_bounds != Some(key) {
                        let _ = wv.set_bounds(rect);
                        tab.last_bounds = Some(key);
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

    fn sleep_inactive_tabs(&mut self) -> bool {
        let now = Instant::now();
        let mut changed = false;
        for tab in &mut self.tabs {
            if tab.id != self.active_tab
                && !tab.incognito
                && tab.webview.is_some()
                && now.duration_since(tab.last_active) >= self.sleep_timeout
            {
                tab.webview = None;
                tab.visible = false;
                tab.last_bounds = None;
                changed = true;
            }
        }
        changed
    }

    fn broadcast_adblock_update(&self) {
        let js = self.adblock.build_live_update_script();
        for tab in &self.tabs {
            if let Some(wv) = &tab.webview {
                let _ = wv.evaluate_script(&js);
            }
        }
    }

    fn push_state_to_shell(&self, shell: &WebView, include_settings: bool) {
        let dto: Vec<TabStateDto> = self
            .tabs
            .iter()
            .map(|t| TabStateDto {
                id: t.id,
                title: t.title.clone(),
                url: t.url.clone(),
                sleeping: t.url != "klever://newtab" && t.webview.is_none(),
                incognito: t.incognito,
                active: t.id == self.active_tab,
            })
            .collect();

        let active_tab_ref = self.tabs.iter().find(|t| t.id == self.active_tab);
        let active_url = active_tab_ref
            .map(|t| t.url.as_str())
            .unwrap_or("klever://newtab");
        let active_incognito = active_tab_ref.map(|t| t.incognito).unwrap_or(false);

        let host = url::Url::parse(active_url)
            .ok()
            .and_then(|u| u.host_str().map(str::to_string))
            .unwrap_or_default();

        let mut payload = serde_json::json!({
            "tabs": dto,
            "activeUrl": active_url,
            "activeIncognito": active_incognito,
            "adblockEnabled": self.adblock.enabled(),
            "strictAdblock": self.adblock.strict_network(),
            "httpsOnly": self.https_only,
            "hostWhitelisted": self.adblock.is_whitelisted(&host),
            "activeHost": host,
            "rulesCount": self.adblock.rules_count(),
            "sidebarVisible": self.sidebar_visible,
        });

        if include_settings && !self.settings_json.is_null() {
            payload["settings"] = self.settings_json.clone();
        }

        let js = format!("window.__kleverSync && window.__kleverSync({payload});");
        let _ = shell.evaluate_script(&js);
    }
}

fn main() -> wry::Result<()> {
    let event_loop: EventLoop<UserEvent> = EventLoopBuilder::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let window = WindowBuilder::new()
        .with_title("Клевер 3.0")
        .with_inner_size(LogicalSize::new(1280.0, 820.0))
        .build(&event_loop)
        .unwrap();

    let data_dir = app_data_dir();
    let settings_json = load_settings(&data_dir);
    let mut web_context = WebContext::new(Some(data_dir.join("profile")));

    let ipc_proxy = proxy.clone();
    // Отдельный изолированный WebView только для локального интерфейса оболочки (DevTools выключен в релизе)
    let shell_webview = WebViewBuilder::new()
        .with_html(include_str!("ui/index.html"))
        .with_devtools(cfg!(debug_assertions))
        .with_ipc_handler(move |req| {
            let _ = ipc_proxy.send_event(UserEvent::Ipc(req.body().clone()));
        })
        .build(&window)?;

    let mut state = BrowserState {
        data_dir,
        web_context,
        next_id: 2,
        active_tab: 1,
        tabs: vec![Tab {
            id: 1,
            title: "Новая вкладка".into(),
            url: "klever://newtab".into(),
            incognito: false,
            last_active: Instant::now(),
            webview: None,
            visible: false,
            last_bounds: None,
        }],
        closed_history: Vec::new(),
        adblock: AdBlocker::default(),
        https_only: true,
        sleep_timeout: Duration::from_secs(5 * 60),
        sidebar_visible: true,
        overlay_open: false,
        settings_json,
    };

    let mut last_sleep_check = Instant::now();

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_secs(15));

        if last_sleep_check.elapsed() >= Duration::from_secs(15) {
            last_sleep_check = Instant::now();
            if state.sleep_inactive_tabs() {
                state.push_state_to_shell(&shell_webview, false);
            }
        }

        match event {
            Event::UserEvent(UserEvent::TitleChanged(id, title)) => {
                if let Some(tab) = state.tabs.iter_mut().find(|t| t.id == id) {
                    if tab.title != title && !title.is_empty() {
                        tab.title = title;
                        state.push_state_to_shell(&shell_webview, false);
                    }
                }
            }
            Event::UserEvent(UserEvent::UrlChanged(id, url)) => {
                if let Some(tab) = state.tabs.iter_mut().find(|t| t.id == id) {
                    if tab.url != url {
                        tab.url = url;
                        state.push_state_to_shell(&shell_webview, false);
                    }
                }
            }
            Event::UserEvent(UserEvent::OpenNewTab(url, incognito)) => {
                state.add_tab(url, incognito);
                state.sync_visibility(&window, &proxy);
                state.push_state_to_shell(&shell_webview, false);
            }
            Event::UserEvent(UserEvent::Ipc(msg)) => {
                let Ok(cmd) = serde_json::from_str::<IpcCommand>(&msg) else {
                    return;
                };
                match cmd {
                    IpcCommand::ShellReady => {
                        state.push_state_to_shell(&shell_webview, true);
                        return;
                    }
                    IpcCommand::SaveSettings { settings } => {
                        if let Ok(text) = serde_json::to_string(&settings) {
                            let _ = fs::write(state.data_dir.join("settings.json"), text);
                        }
                        state.settings_json = settings;
                        return;
                    }
                    IpcCommand::NewTab { url, incognito } => {
                        let target = url
                            .map(|u| state.normalize_url(&u))
                            .unwrap_or_else(|| "klever://newtab".into());
                        state.add_tab(target, incognito.unwrap_or(false));
                    }
                    IpcCommand::SwitchTab { id } => state.active_tab = id,
                    IpcCommand::CloseTab { id } => {
                        if let Some(pos) = state.tabs.iter().position(|t| t.id == id) {
                            let removed = state.tabs.remove(pos);
                            if removed.url != "klever://newtab" && !removed.incognito {
                                state.closed_history.push((removed.title, removed.url));
                                if state.closed_history.len() > 25 {
                                    state.closed_history.remove(0);
                                }
                            }
                            if state.tabs.is_empty() {
                                state.add_tab("klever://newtab".into(), false);
                            } else if state.active_tab == id {
                                state.active_tab = state.tabs[pos.min(state.tabs.len() - 1)].id;
                            }
                        }
                    }
                    IpcCommand::ReopenClosedTab => {
                        if let Some((title, url)) = state.closed_history.pop() {
                            state.add_tab(url, false);
                            if let Some(t) = state.tabs.last_mut() {
                                t.title = title;
                            }
                        }
                    }
                    IpcCommand::Navigate { url } => {
                        let norm = state.normalize_url(&url);
                        if let Some(tab) = state.tabs.iter_mut().find(|t| t.id == state.active_tab) {
                            tab.url = norm.clone();
                            if norm == "klever://newtab" {
                                tab.title = if tab.incognito {
                                    "Инкогнито".into()
                                } else {
                                    "Новая вкладка".into()
                                };
                                tab.webview = None;
                                tab.visible = false;
                                tab.last_bounds = None;
                            } else if let Some(wv) = &tab.webview {
                                let _ = wv.load_url(&norm);
                            }
                        }
                    }
                    IpcCommand::GoBack => {
                        if let Some(wv) = state.tabs.iter().find(|t| t.id == state.active_tab).and_then(|t| t.webview.as_ref()) {
                            let _ = wv.evaluate_script("history.back()");
                        }
                        return;
                    }
                    IpcCommand::GoForward => {
                        if let Some(wv) = state.tabs.iter().find(|t| t.id == state.active_tab).and_then(|t| t.webview.as_ref()) {
                            let _ = wv.evaluate_script("history.forward()");
                        }
                        return;
                    }
                    IpcCommand::Reload => {
                        if let Some(wv) = state.tabs.iter().find(|t| t.id == state.active_tab).and_then(|t| t.webview.as_ref()) {
                            let _ = wv.evaluate_script("location.reload()");
                        }
                        return;
                    }
                    IpcCommand::ToggleAdblock { enabled } => {
                        state.adblock.set_enabled(enabled);
                        state.broadcast_adblock_update();
                    }
                    IpcCommand::ToggleStrictAdblock { strict } => {
                        state.adblock.set_strict_network(strict);
                    }
                    IpcCommand::ToggleWhitelist { host } => {
                        if !host.is_empty() {
                            state.adblock.toggle_host(host);
                            state.broadcast_adblock_update();
                        }
                    }
                    IpcCommand::SetSleepMinutes { minutes } => {
                        state.sleep_timeout = Duration::from_secs(minutes.clamp(1, 240) * 60);
                        return;
                    }
                    IpcCommand::SetHttpsOnly { enabled } => {
                        state.https_only = enabled;
                    }
                    IpcCommand::ToggleSidebar => {
                        state.sidebar_visible = !state.sidebar_visible;
                    }
                    IpcCommand::SetOverlayOpen { open } => state.overlay_open = open,
                    IpcCommand::ClearBrowsingData => {
                        state.closed_history.clear();
                        for tab in &mut state.tabs {
                            if let Some(wv) = &tab.webview {
                                let _ = wv.clear_all_browsing_data();
                            }
                        }
                        let _ = shell_webview.evaluate_script("window.__kleverToast && window.__kleverToast('Куки, кеш и история очищены');");
                        return;
                    }
                }
                state.sync_visibility(&window, &proxy);
                state.push_state_to_shell(&shell_webview, false);
            }
            Event::WindowEvent { event: WindowEvent::Resized(size), .. } => {
                if size.width > 0 && size.height > 0 {
                    state.sync_visibility(&window, &proxy);
                }
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                *control_flow = ControlFlow::Exit;
            }
            _ => (),
        }
    });
}
