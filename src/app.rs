use crate::{
    browser::{BrowserEngine, NEWTAB_URL},
    settings::{
        app_data_dir, load_settings, mix, save_settings, ChromeAppearance, ChromeBackground,
        ChromeColorPreset, ChromePalette, CloseTabMode, SearchEngine, Settings, SiteEntry,
    },
};
use eframe::egui::{
    self, Color32, FontId, Margin, Pos2, Rect, RichText, Rounding, Sense, Shadow, Shape, Stroke, Vec2,
};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SidePanelTab {
    Customize,
    TabsAndMemory,
    Security,
}

enum UiAction {
    NewTab(Option<String>, bool),
    SwitchTab(usize),
    CloseTab(usize),
    ReopenClosedTab,
    Navigate(String),
    GoBack,
    GoForward,
    Reload,
    GoHome,
    ToggleBookmarkCurrent,
    ToggleBookmarksBar,
    ToggleAdblock(bool),
    ToggleStrictAdblock(bool),
    ToggleWhitelist(String),
    ClearBrowsingData,
    SleepAllBackground,
    PickWallpaper,
    ClearWallpaper,
    ResetThemeDefaults,
}

pub struct ChromeRustApp {
    data_dir: PathBuf,
    settings: Settings,
    engine: BrowserEngine,
    url_input: String,
    home_search: String,
    focus_url_next: bool,
    side_panel_open: bool,
    side_panel_tab: SidePanelTab,
    add_shortcut_open: bool,
    new_shortcut_name: String,
    new_shortcut_url: String,
    toast: Option<(String, Instant)>,
    last_sleep_check: Instant,
    settings_dirty_at: Option<Instant>,
    wallpaper_tex: Option<egui::TextureHandle>,
    last_dark_visuals: Option<bool>,
}

impl ChromeRustApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        setup_fonts(&cc.egui_ctx);
        let data_dir = app_data_dir();
        let settings = load_settings(&data_dir);
        let engine = BrowserEngine::new(&data_dir, settings.adblock_enabled, settings.adblock_strict);
        let wallpaper_tex = settings
            .wallpaper_path
            .as_deref()
            .and_then(|p| load_wallpaper_texture(&cc.egui_ctx, p));

        Self {
            data_dir,
            settings,
            engine,
            url_input: String::new(),
            home_search: String::new(),
            focus_url_next: false,
            side_panel_open: false,
            side_panel_tab: SidePanelTab::Customize,
            add_shortcut_open: false,
            new_shortcut_name: String::new(),
            new_shortcut_url: "https://".to_string(),
            toast: None,
            last_sleep_check: Instant::now(),
            settings_dirty_at: None,
            wallpaper_tex,
            last_dark_visuals: None,
        }
    }

    fn mark_dirty(&mut self) {
        self.settings_dirty_at = Some(Instant::now());
    }

    fn show_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now() + Duration::from_secs(3)));
    }

    fn sync_url_field(&mut self) {
        let u = self.engine.active_url();
        self.url_input = if u == NEWTAB_URL {
            String::new()
        } else {
            u.to_string()
        };
    }

    fn sync_egui_visuals(&mut self, ctx: &egui::Context, pal: &ChromePalette) {
        if self.last_dark_visuals == Some(pal.is_dark) {
            return;
        }
        self.last_dark_visuals = Some(pal.is_dark);
        let mut visuals = if pal.is_dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        visuals.selection.bg_fill = pal.accent_soft;
        visuals.selection.stroke = Stroke::new(1.0, pal.accent);
        visuals.window_rounding = Rounding::same(12.0);
        ctx.set_visuals(visuals);
    }

    fn is_current_bookmarked(&self) -> bool {
        let cur = self.engine.active_url();
        cur != NEWTAB_URL && self.settings.bookmarks.iter().any(|b| b.url == cur)
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context, actions: &mut Vec<UiAction>) {
        ctx.input(|i| {
            let cmd = i.modifiers.command;
            let shift = i.modifiers.shift;
            if cmd && !shift && i.key_pressed(egui::Key::T) {
                actions.push(UiAction::NewTab(None, false));
            }
            if cmd && shift && i.key_pressed(egui::Key::T) {
                actions.push(UiAction::ReopenClosedTab);
            }
            if cmd && shift && i.key_pressed(egui::Key::N) {
                actions.push(UiAction::NewTab(None, true));
            }
            if cmd && shift && i.key_pressed(egui::Key::B) {
                actions.push(UiAction::ToggleBookmarksBar);
            }
            if cmd && !shift && i.key_pressed(egui::Key::D) {
                actions.push(UiAction::ToggleBookmarkCurrent);
            }
            if cmd && !shift && i.key_pressed(egui::Key::W) {
                actions.push(UiAction::CloseTab(self.engine.active_tab));
            }
            if cmd && i.key_pressed(egui::Key::L) {
                self.focus_url_next = true;
            }
            if i.key_pressed(egui::Key::F5) || (cmd && i.key_pressed(egui::Key::R)) {
                actions.push(UiAction::Reload);
            }
        });
    }

    fn apply_actions(&mut self, ctx: &egui::Context, actions: Vec<UiAction>) {
        for act in actions {
            match act {
                UiAction::NewTab(url, incognito) => {
                    let target = url
                        .map(|u| {
                            BrowserEngine::normalize_url(
                                &u,
                                self.settings.https_only,
                                self.settings.search_engine,
                            )
                        })
                        .unwrap_or_else(|| NEWTAB_URL.to_string());
                    self.engine.add_tab(target, incognito);
                    self.sync_url_field();
                }
                UiAction::SwitchTab(id) => {
                    self.engine.active_tab = id;
                    self.sync_url_field();
                }
                UiAction::CloseTab(id) => {
                    self.engine.close_tab(id);
                    self.sync_url_field();
                }
                UiAction::ReopenClosedTab => {
                    if self.engine.reopen_closed_tab() {
                        self.sync_url_field();
                    }
                }
                UiAction::Navigate(url) => {
                    self.engine.navigate_active(
                        &url,
                        self.settings.https_only,
                        self.settings.search_engine,
                    );
                    self.sync_url_field();
                }
                UiAction::GoBack => self.engine.go_back(),
                UiAction::GoForward => self.engine.go_forward(),
                UiAction::Reload => self.engine.reload(),
                UiAction::GoHome => {
                    let home = self.settings.home_url.clone();
                    self.engine.navigate_active(
                        &home,
                        self.settings.https_only,
                        self.settings.search_engine,
                    );
                    self.sync_url_field();
                }
                UiAction::ToggleBookmarkCurrent => {
                    let url = self.engine.active_url().to_string();
                    if url == NEWTAB_URL {
                        continue;
                    }
                    if let Some(pos) = self.settings.bookmarks.iter().position(|b| b.url == url) {
                        self.settings.bookmarks.remove(pos);
                        self.show_toast("Закладка удалена");
                    } else {
                        let raw_title = self.engine.active_title();
                        let label: String = if raw_title.is_empty() {
                            self.engine.active_host()
                        } else {
                            raw_title.chars().take(20).collect()
                        };
                        self.settings.bookmarks.push(SiteEntry { label, url });
                        self.show_toast("Страница добавлена в закладки");
                    }
                    self.mark_dirty();
                }
                UiAction::ToggleBookmarksBar => {
                    self.settings.show_bookmarks_bar = !self.settings.show_bookmarks_bar;
                    self.mark_dirty();
                }
                UiAction::ToggleAdblock(en) => {
                    self.settings.adblock_enabled = en;
                    self.engine.adblock.set_enabled(en);
                    self.engine.broadcast_adblock_update();
                    self.mark_dirty();
                }
                UiAction::ToggleStrictAdblock(strict) => {
                    self.settings.adblock_strict = strict;
                    self.engine.adblock.set_strict_network(strict);
                    self.mark_dirty();
                }
                UiAction::ToggleWhitelist(host) => {
                    if !host.is_empty() {
                        let added = self.engine.adblock.toggle_host(host.clone());
                        self.engine.broadcast_adblock_update();
                        self.show_toast(if added {
                            format!("Сайт {host} добавлен в исключения")
                        } else {
                            format!("Сайт {host} убран из исключений")
                        });
                    }
                }
                UiAction::ClearBrowsingData => {
                    self.engine.clear_all_browsing_data();
                    self.show_toast("История, куки и кеш очищены");
                }
                UiAction::SleepAllBackground => {
                    let n = self.engine.sleep_inactive_tabs(Duration::ZERO, true);
                    self.show_toast(format!("Освобождено фоновых вкладок: {n}"));
                }
                UiAction::PickWallpaper => {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("Изображения", &["png", "jpg", "jpeg"])
                        .pick_file()
                    {
                        let p_str = path.to_string_lossy().to_string();
                        if let Some(tex) = load_wallpaper_texture(ctx, &p_str) {
                            self.wallpaper_tex = Some(tex);
                            self.settings.wallpaper_path = Some(p_str);
                            self.mark_dirty();
                        } else {
                            self.show_toast("Не удалось открыть изображение");
                        }
                    }
                }
                UiAction::ClearWallpaper => {
                    self.wallpaper_tex = None;
                    self.settings.wallpaper_path = None;
                    self.mark_dirty();
                }
                UiAction::ResetThemeDefaults => {
                    self.settings.appearance = ChromeAppearance::Light;
                    self.settings.color_preset = ChromeColorPreset::Default;
                    self.settings.background = ChromeBackground::ThemeSolid;
                    self.settings.wallpaper_path = None;
                    self.wallpaper_tex = None;
                    self.mark_dirty();
                    self.show_toast("Оформление сброшено до стандартного Chrome");
                }
            }
        }
    }

    fn draw_chrome_header(
        &mut self,
        ctx: &egui::Context,
        pal: &ChromePalette,
        actions: &mut Vec<UiAction>,
    ) {
        egui::TopBottomPanel::top("chrome_header")
            .resizable(false)
            .frame(egui::Frame::default().fill(pal.tab_strip_bg).inner_margin(Margin::same(0.0)))
            .show(ctx, |ui| {
                // 1. Полоса вкладок Chrome Refresh
                egui::Frame::default()
                    .fill(pal.tab_strip_bg)
                    .inner_margin(Margin {
                        left: 10.0,
                        right: 10.0,
                        top: 7.0,
                        bottom: 0.0,
                    })
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;

                            egui::ScrollArea::horizontal()
                                .id_salt("chrome_tabs_scroll")
                                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        let close_mode = self.settings.close_tab_mode;
                                        let show_cross = matches!(
                                            close_mode,
                                            CloseTabMode::Both | CloseTabMode::CrossOnly
                                        );
                                        let allow_dbl = matches!(
                                            close_mode,
                                            CloseTabMode::Both | CloseTabMode::DoubleClickOnly
                                        );
                                        let tab_count = self.engine.tabs.len();
                                        let avail = (ui.available_width() - 42.0).max(160.0);
                                        let tab_width = (avail / tab_count.max(1) as f32).clamp(112.0, 224.0);

                                        for idx in 0..tab_count {
                                            let tab = &self.engine.tabs[idx];
                                            let is_active = tab.id == self.engine.active_tab;
                                            let next_active = idx + 1 < tab_count
                                                && self.engine.tabs[idx + 1].id == self.engine.active_tab;

                                            let tab_height = 33.0;
                                            let (rect, resp) = ui.allocate_exact_size(
                                                Vec2::new(tab_width, tab_height),
                                                Sense::click(),
                                            );

                                            if is_active {
                                                // Активная вкладка бесшовно соединяется с тулбаром Chrome
                                                let tab_rounding = Rounding {
                                                    nw: 10.0,
                                                    ne: 10.0,
                                                    sw: 0.0,
                                                    se: 0.0,
                                                };
                                                ui.painter().rect_filled(rect, tab_rounding, pal.toolbar_bg);
                                            } else {
                                                let hover_rect = rect.shrink2(Vec2::new(2.0, 3.0));
                                                if resp.hovered() {
                                                    ui.painter().rect_filled(
                                                        hover_rect,
                                                        Rounding::same(8.0),
                                                        pal.tab_hover,
                                                    );
                                                }
                                                // Тонкий вертикальный разделитель Chrome между неактивными вкладками
                                                if !next_active && idx + 1 < tab_count && !resp.hovered() {
                                                    let x = rect.max.x;
                                                    ui.painter().line_segment(
                                                        [
                                                            Pos2::new(x, rect.center().y - 7.5),
                                                            Pos2::new(x, rect.center().y + 7.5),
                                                        ],
                                                        Stroke::new(1.0, pal.tab_divider),
                                                    );
                                                }
                                            }

                                            // Круглый цветной фавикон-значок вкладки
                                            let (badge_ch, badge_col) = site_monogram(&tab.url, tab.incognito, pal.accent);
                                            let icon_center = Pos2::new(rect.min.x + 16.0, rect.center().y);
                                            ui.painter().circle_filled(icon_center, 8.0, badge_col);
                                            ui.painter().text(
                                                icon_center,
                                                egui::Align2::CENTER_CENTER,
                                                badge_ch,
                                                FontId::proportional(9.5),
                                                Color32::WHITE,
                                            );

                                            // Заголовок вкладки
                                            let prefix = if tab.is_sleeping() { "Zz " } else { "" };
                                            let max_chars = ((tab_width - if show_cross { 56.0 } else { 36.0 }) / 6.7).max(6.0) as usize;
                                            let mut label = format!("{prefix}{}", tab.title);
                                            if label.chars().count() > max_chars {
                                                label = label.chars().take(max_chars.saturating_sub(1)).collect::<String>() + "…";
                                            }
                                            let title_col = if is_active {
                                                pal.text
                                            } else if tab.is_sleeping() {
                                                pal.muted.linear_multiply(0.7)
                                            } else {
                                                pal.muted
                                            };
                                            ui.painter().text(
                                                Pos2::new(rect.min.x + 30.0, rect.center().y),
                                                egui::Align2::LEFT_CENTER,
                                                label,
                                                FontId::proportional(12.2),
                                                title_col,
                                            );

                                            // Кнопка закрытия (×)
                                            let mut closed_by_x = false;
                                            if show_cross {
                                                let x_rect = Rect::from_center_size(
                                                    Pos2::new(rect.max.x - 15.0, rect.center().y),
                                                    Vec2::splat(17.0),
                                                );
                                                let x_resp = ui.interact(
                                                    x_rect,
                                                    ui.id().with(("chrome_tab_x", tab.id)),
                                                    Sense::click(),
                                                );
                                                if x_resp.hovered() {
                                                    ui.painter().circle_filled(
                                                        x_rect.center(),
                                                        8.5,
                                                        Color32::from_rgba_unmultiplied(128, 128, 128, 55),
                                                    );
                                                }
                                                ui.painter().text(
                                                    x_rect.center(),
                                                    egui::Align2::CENTER_CENTER,
                                                    "×",
                                                    FontId::proportional(13.5),
                                                    pal.muted,
                                                );
                                                if x_resp.clicked() {
                                                    actions.push(UiAction::CloseTab(tab.id));
                                                    closed_by_x = true;
                                                }
                                            }

                                            if !closed_by_x {
                                                if resp.middle_clicked()
                                                    || (allow_dbl && resp.double_clicked())
                                                {
                                                    actions.push(UiAction::CloseTab(tab.id));
                                                } else if resp.clicked() {
                                                    actions.push(UiAction::SwitchTab(tab.id));
                                                }
                                            }
                                        }

                                        // Кнопка "+" (Новая вкладка Chrome)
                                        ui.add_space(4.0);
                                        if draw_circle_icon_btn(ui, "+", 28.0, 16.0, pal.text, pal.tab_hover, "Новая вкладка (Ctrl+T)") {
                                            actions.push(UiAction::NewTab(None, false));
                                        }
                                    });
                                });
                        });
                    });

                // 2. Панель инструментов (Toolbar + Omnibox Chrome)
                egui::Frame::default()
                    .fill(pal.toolbar_bg)
                    .inner_margin(Margin::symmetric(10.0, 6.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;

                            if draw_circle_icon_btn(ui, "←", 30.0, 15.0, pal.text, pal.chip_hover, "Назад") {
                                actions.push(UiAction::GoBack);
                            }
                            if draw_circle_icon_btn(ui, "→", 30.0, 15.0, pal.text, pal.chip_hover, "Вперёд") {
                                actions.push(UiAction::GoForward);
                            }
                            if draw_circle_icon_btn(ui, "↻", 30.0, 15.0, pal.text, pal.chip_hover, "Обновить (F5)") {
                                actions.push(UiAction::Reload);
                            }
                            if self.settings.show_home_button
                                && draw_circle_icon_btn(ui, "⌂", 30.0, 16.0, pal.text, pal.chip_hover, "Домашняя страница")
                            {
                                actions.push(UiAction::GoHome);
                            }

                            ui.add_space(4.0);

                            // Омнибокс (Овальная адресная строка Chrome с фокусом, статусом HTTPS и звездой закладок)
                            let right_w = 180.0;
                            let omnibox_w = (ui.available_width() - right_w).max(160.0);
                            let omnibox_id = ui.id().with("chrome_omnibox");
                            let is_focused = ctx.memory(|m| m.has_focus(omnibox_id));

                            let active_url = self.engine.active_url().to_string();
                            let active_inc = self.engine.active_tab().map(|t| t.incognito).unwrap_or(false);
                            let (sec_txt, sec_col, sec_tip) = if active_inc {
                                ("Инк", Color32::from_rgb(168, 199, 250), "Вкладка Инкогнито")
                            } else if active_url == NEWTAB_URL {
                                ("Поиск", pal.muted, "Новая вкладка")
                            } else if active_url.starts_with("https://") {
                                ("HTTPS", Color32::from_rgb(24, 148, 72), "Защищённое HTTPS-соединение")
                            } else {
                                ("HTTP!", Color32::from_rgb(217, 119, 6), "Незащищённое HTTP-соединение")
                            };

                            egui::Frame::default()
                                .fill(if is_focused { pal.omnibox_focus_bg } else { pal.omnibox_bg })
                                .stroke(if is_focused {
                                    Stroke::new(2.0, pal.accent)
                                } else {
                                    Stroke::new(1.0, Color32::TRANSPARENT)
                                })
                                .rounding(Rounding::same(16.0))
                                .inner_margin(Margin::symmetric(10.0, 4.0))
                                .show(ui, |ui| {
                                    ui.set_width(omnibox_w);
                                    ui.horizontal(|ui| {
                                        // Пилюля безопасности слева внутри омнибокса
                                        let sec_btn = egui::Button::new(
                                            RichText::new(sec_txt).size(11.0).strong().color(sec_col),
                                        )
                                        .fill(pal.chip_bg)
                                        .stroke(Stroke::NONE)
                                        .rounding(Rounding::same(10.0));
                                        if ui.add_sized([0.0, 22.0], sec_btn).on_hover_text(sec_tip).clicked() {
                                            self.side_panel_open = true;
                                            self.side_panel_tab = SidePanelTab::Security;
                                        }

                                        let edit = egui::TextEdit::singleline(&mut self.url_input)
                                            .id(omnibox_id)
                                            .frame(false)
                                            .desired_width((ui.available_width() - 28.0).max(60.0))
                                            .text_color(pal.text)
                                            .hint_text(format!(
                                                "Поиск в {} или введите URL",
                                                self.settings.search_engine.title()
                                            ));
                                        let resp = ui.add(edit);
                                        if self.focus_url_next {
                                            resp.request_focus();
                                            self.focus_url_next = false;
                                        }
                                        if resp.lost_focus()
                                            && ui.input(|i| i.key_pressed(egui::Key::Enter))
                                        {
                                            actions.push(UiAction::Navigate(self.url_input.clone()));
                                        }

                                        // Звезда закладок справа внутри омнибокса
                                        if active_url != NEWTAB_URL {
                                            let starred = self.is_current_bookmarked();
                                            let star_col = if starred { pal.accent } else { pal.muted };
                                            let star_ch = if starred { "★" } else { "☆" };
                                            if draw_circle_icon_btn(
                                                ui,
                                                star_ch,
                                                22.0,
                                                14.0,
                                                star_col,
                                                pal.chip_hover,
                                                if starred { "Удалить из закладок (Ctrl+D)" } else { "Добавить в закладки (Ctrl+D)" },
                                            ) {
                                                actions.push(UiAction::ToggleBookmarkCurrent);
                                            }
                                        }
                                    });
                                });

                            ui.add_space(4.0);

                            // Правые кнопки панели Chrome: Инкогнито, Щит, Настроить, Меню ⋮
                            let pill = |ui: &mut egui::Ui, label: &str, active: bool, tip: &str| -> bool {
                                let b = egui::Button::new(
                                    RichText::new(label)
                                        .size(12.0)
                                        .color(if active { pal.accent } else { pal.text }),
                                )
                                .fill(if active { pal.accent_soft } else { Color32::TRANSPARENT })
                                .stroke(Stroke::NONE)
                                .rounding(Rounding::same(14.0));
                                ui.add_sized([0.0, 28.0], b).on_hover_text(tip).clicked()
                            };

                            if pill(ui, "Инк", false, "Новая вкладка Инкогнито (Ctrl+Shift+N)") {
                                actions.push(UiAction::NewTab(None, true));
                            }
                            let shield_active = self.side_panel_open && self.side_panel_tab == SidePanelTab::Security;
                            let shield_lbl = if self.settings.adblock_enabled { "Щит" } else { "Щит!" };
                            if pill(ui, shield_lbl, shield_active, "Защита и блокировщик рекламы") {
                                self.toggle_panel(SidePanelTab::Security);
                            }
                            let cust_active = self.side_panel_open && self.side_panel_tab == SidePanelTab::Customize;
                            if pill(ui, "Тема", cust_active, "Настроить Chrome") {
                                self.toggle_panel(SidePanelTab::Customize);
                            }
                            if draw_circle_icon_btn(ui, "⋮", 28.0, 16.0, pal.text, pal.chip_hover, "Настройки вкладок и памяти") {
                                self.toggle_panel(SidePanelTab::TabsAndMemory);
                            }
                        });
                    });

                // 3. Панель закладок Chrome (Bookmarks Bar)
                if self.settings.show_bookmarks_bar {
                    egui::Frame::default()
                        .fill(pal.toolbar_bg)
                        .inner_margin(Margin {
                            left: 12.0,
                            right: 12.0,
                            top: 0.0,
                            bottom: 6.0,
                        })
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                let mut remove_bm = None;
                                for (idx, bm) in self.settings.bookmarks.iter().enumerate() {
                                    let (ch, dot_col) = site_monogram(&bm.url, false, pal.accent);
                                    let galley = ui.painter().layout_no_wrap(
                                        bm.label.clone(),
                                        FontId::proportional(12.0),
                                        pal.text,
                                    );
                                    let item_w = (galley.size().x + 34.0).clamp(52.0, 160.0);
                                    let (bm_rect, resp) = ui.allocate_exact_size(
                                        Vec2::new(item_w, 24.0),
                                        Sense::click(),
                                    );
                                    if resp.hovered() {
                                        ui.painter().rect_filled(
                                            bm_rect,
                                            Rounding::same(12.0),
                                            pal.chip_hover,
                                        );
                                    }
                                    let dot_pos = Pos2::new(bm_rect.min.x + 12.0, bm_rect.center().y);
                                    ui.painter().circle_filled(dot_pos, 6.5, dot_col);
                                    ui.painter().text(
                                        dot_pos,
                                        egui::Align2::CENTER_CENTER,
                                        ch,
                                        FontId::proportional(8.5),
                                        Color32::WHITE,
                                    );
                                    ui.painter().text(
                                        Pos2::new(bm_rect.min.x + 23.0, bm_rect.center().y),
                                        egui::Align2::LEFT_CENTER,
                                        &bm.label,
                                        FontId::proportional(12.0),
                                        pal.text,
                                    );
                                    let resp = resp.on_hover_text(format!("{} (ПКМ — удалить)", bm.url));
                                    if resp.clicked() {
                                        actions.push(UiAction::Navigate(bm.url.clone()));
                                    }
                                    if resp.secondary_clicked() {
                                        remove_bm = Some(idx);
                                    }
                                }
                                if let Some(idx) = remove_bm {
                                    self.settings.bookmarks.remove(idx);
                                    self.mark_dirty();
                                }
                                if self.settings.bookmarks.is_empty() {
                                    ui.label(
                                        RichText::new("Нажмите ☆ в адресной строке, чтобы добавить закладку")
                                            .size(11.5)
                                            .color(pal.muted),
                                    );
                                }
                            });
                        });
                }

                // Нижняя тонкая линия-разделитель под панелью Chrome
                let (sep_rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
                ui.painter().rect_filled(sep_rect, Rounding::ZERO, pal.border);
            });
    }

    fn toggle_panel(&mut self, tab: SidePanelTab) {
        if self.side_panel_open && self.side_panel_tab == tab {
            self.side_panel_open = false;
        } else {
            self.side_panel_open = true;
            self.side_panel_tab = tab;
        }
    }

    fn draw_chrome_side_panel(
        &mut self,
        ctx: &egui::Context,
        pal: &ChromePalette,
        actions: &mut Vec<UiAction>,
    ) {
        if !self.side_panel_open {
            return;
        }

        egui::SidePanel::right("chrome_side_panel")
            .resizable(false)
            .exact_width(344.0)
            .frame(
                egui::Frame::default()
                    .fill(pal.panel_bg)
                    .inner_margin(Margin::same(14.0))
                    .stroke(Stroke::new(1.0, pal.border)),
            )
            .show(ctx, |ui| {
                // Заголовок боковой панели «Настроить Chrome»
                ui.horizontal(|ui| {
                    let heading = match self.side_panel_tab {
                        SidePanelTab::Customize => "Настроить Chrome",
                        SidePanelTab::TabsAndMemory => "Вкладки и память",
                        SidePanelTab::Security => "Защита и приватность",
                    };
                    ui.label(RichText::new(heading).size(16.5).strong().color(pal.text));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if draw_circle_icon_btn(ui, "×", 26.0, 15.0, pal.muted, pal.chip_hover, "Закрыть") {
                            self.side_panel_open = false;
                        }
                    });
                });
                ui.add_space(8.0);

                // Вкладки панели в стиле Chrome Segmented Buttons
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for (tab, label) in [
                        (SidePanelTab::Customize, "Оформление"),
                        (SidePanelTab::TabsAndMemory, "Вкладки"),
                        (SidePanelTab::Security, "Защита"),
                    ] {
                        let active = self.side_panel_tab == tab;
                        let btn = egui::Button::new(
                            RichText::new(label)
                                .size(12.2)
                                .strong()
                                .color(if active { pal.accent } else { pal.muted }),
                        )
                        .fill(if active { pal.accent_soft } else { pal.card_bg })
                        .stroke(Stroke::new(1.0, if active { pal.accent } else { pal.border }))
                        .rounding(Rounding::same(16.0));
                        if ui.add_sized([99.0, 30.0], btn).clicked() {
                            self.side_panel_tab = tab;
                        }
                    }
                });
                ui.add_space(10.0);

                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 10.0;
                    match self.side_panel_tab {
                        SidePanelTab::Customize => self.draw_panel_customize(ui, pal, actions),
                        SidePanelTab::TabsAndMemory => self.draw_panel_tabs(ui, pal, actions),
                        SidePanelTab::Security => self.draw_panel_security(ui, pal, actions),
                    }
                });
            });
    }

    fn draw_panel_customize(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ChromePalette,
        actions: &mut Vec<UiAction>,
    ) {
        // Карточка 1: Режим темы (Светлая / Тёмная)
        chrome_card(ui, pal, "Режим отображения", |ui| {
            ui.horizontal(|ui| {
                for (mode, lbl) in [
                    (ChromeAppearance::Light, "☀ Светлая"),
                    (ChromeAppearance::Dark, "☾ Тёмная"),
                ] {
                    let active = self.settings.appearance == mode;
                    let b = egui::Button::new(
                        RichText::new(lbl)
                            .size(13.0)
                            .color(if active { pal.accent } else { pal.text }),
                    )
                    .fill(if active { pal.accent_soft } else { pal.panel_bg })
                    .stroke(Stroke::new(1.2, if active { pal.accent } else { pal.border }))
                    .rounding(Rounding::same(10.0));
                    if ui.add_sized([136.0, 34.0], b).clicked() {
                        self.settings.appearance = mode;
                        self.mark_dirty();
                    }
                }
            });
        });

        // Карточка 2: Цветовая палитра Chrome (двухцветные кружки как в Chrome!)
        chrome_card(ui, pal, "Цвет и тема Chrome", |ui| {
            let mut idx = 0;
            while idx < ChromeColorPreset::ALL.len() {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    for col in 0..5 {
                        if idx + col >= ChromeColorPreset::ALL.len() {
                            break;
                        }
                        let preset = ChromeColorPreset::ALL[idx + col];
                        let selected = self.settings.color_preset == preset;
                        let rgb = preset.seed_rgb(self.settings.custom_color);
                        let seed = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                        let top_c = if preset == ChromeColorPreset::Default {
                            Color32::from_rgb(211, 227, 253)
                        } else {
                            mix(Color32::WHITE, seed, 0.30)
                        };
                        if draw_chrome_swatch(ui, top_c, seed, selected, pal.accent, preset.title()) {
                            self.settings.color_preset = preset;
                            self.mark_dirty();
                        }
                    }
                });
                ui.add_space(6.0);
                idx += 5;
            }

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Свой цвет (пипетка):").size(12.5).color(pal.text));
                let mut custom = Color32::from_rgb(
                    self.settings.custom_color[0],
                    self.settings.custom_color[1],
                    self.settings.custom_color[2],
                );
                if ui.color_edit_button_srgba(&mut custom).changed() {
                    self.settings.custom_color = [custom.r(), custom.g(), custom.b()];
                    self.settings.color_preset = ChromeColorPreset::Custom;
                    self.mark_dirty();
                }
            });
        });

        // Карточка 3: Фон новой вкладки
        chrome_card(ui, pal, "Фон новой вкладки", |ui| {
            egui::ComboBox::from_id_salt("chrome_bg_combo")
                .width(284.0)
                .selected_text(self.settings.background.title())
                .show_ui(ui, |ui| {
                    for bg in ChromeBackground::ALL {
                        if ui
                            .selectable_value(&mut self.settings.background, *bg, bg.title())
                            .changed()
                        {
                            self.mark_dirty();
                        }
                    }
                });

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let up_btn = egui::Button::new(RichText::new("Загрузить с устройства...").size(12.5).color(pal.text))
                    .fill(pal.chip_bg)
                    .rounding(Rounding::same(14.0));
                if ui.add_sized([180.0, 30.0], up_btn).clicked() {
                    actions.push(UiAction::PickWallpaper);
                }
                if self.wallpaper_tex.is_some() {
                    let clr_btn = egui::Button::new(RichText::new("Убрать").size(12.5).color(pal.text))
                        .fill(pal.panel_bg)
                        .rounding(Rounding::same(14.0));
                    if ui.add_sized([84.0, 30.0], clr_btn).clicked() {
                        actions.push(UiAction::ClearWallpaper);
                    }
                }
            });
            if self.wallpaper_tex.is_some() {
                ui.add_space(4.0);
                if ui
                    .add(
                        egui::Slider::new(&mut self.settings.wallpaper_dim, 0.0..=0.75)
                            .text("Затемнение"),
                    )
                    .changed()
                {
                    self.mark_dirty();
                }
            }
        });

        // Карточка 4: Элементы интерфейса и ярлыки
        chrome_card(ui, pal, "Панель и ярлыки", |ui| {
            if ui
                .checkbox(&mut self.settings.show_shortcuts, "Показывать ярлыки на новой вкладке")
                .changed()
            {
                self.mark_dirty();
            }
            if ui
                .checkbox(&mut self.settings.show_bookmarks_bar, "Показывать панель закладок (Ctrl+Shift+B)")
                .changed()
            {
                self.mark_dirty();
            }
            if ui
                .checkbox(&mut self.settings.show_home_button, "Показывать кнопку «Домой»")
                .changed()
            {
                self.mark_dirty();
            }
        });

        let reset_btn = egui::Button::new(RichText::new("Сбросить оформление Chrome").size(12.5).color(pal.text))
            .fill(pal.card_bg)
            .stroke(Stroke::new(1.0, pal.border))
            .rounding(Rounding::same(16.0));
        if ui.add_sized([312.0, 32.0], reset_btn).clicked() {
            actions.push(UiAction::ResetThemeDefaults);
        }
    }

    fn draw_panel_tabs(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ChromePalette,
        actions: &mut Vec<UiAction>,
    ) {
        chrome_card(ui, pal, "Способ закрытия вкладок", |ui| {
            let cur_lbl = match self.settings.close_tab_mode {
                CloseTabMode::Both => "Крестик + двойной клик (Оба)",
                CloseTabMode::CrossOnly => "Только крестик (×)",
                CloseTabMode::DoubleClickOnly => "Только двойной клик по вкладке",
            };
            egui::ComboBox::from_id_salt("chrome_close_mode")
                .width(284.0)
                .selected_text(cur_lbl)
                .show_ui(ui, |ui| {
                    if ui.selectable_value(&mut self.settings.close_tab_mode, CloseTabMode::Both, "Крестик + двойной клик (Оба)").changed() {
                        self.mark_dirty();
                    }
                    if ui.selectable_value(&mut self.settings.close_tab_mode, CloseTabMode::CrossOnly, "Только крестик (×)").changed() {
                        self.mark_dirty();
                    }
                    if ui.selectable_value(&mut self.settings.close_tab_mode, CloseTabMode::DoubleClickOnly, "Только двойной клик по вкладке").changed() {
                        self.mark_dirty();
                    }
                });
            ui.label(
                RichText::new("Закрытие средней кнопкой мыши и Ctrl+W работают всегда.")
                    .size(11.5)
                    .color(pal.muted),
            );
        });

        chrome_card(ui, pal, "Поисковая система по умолчанию", |ui| {
            egui::ComboBox::from_id_salt("chrome_search_engine")
                .width(284.0)
                .selected_text(self.settings.search_engine.title())
                .show_ui(ui, |ui| {
                    for eng in [
                        SearchEngine::Google,
                        SearchEngine::DuckDuckGo,
                        SearchEngine::Yandex,
                        SearchEngine::Bing,
                    ] {
                        if ui
                            .selectable_value(&mut self.settings.search_engine, eng, eng.title())
                            .changed()
                        {
                            self.mark_dirty();
                        }
                    }
                });
        });

        chrome_card(ui, pal, "Экономия памяти (Memory Saver)", |ui| {
            ui.label(
                RichText::new(format!(
                    "Открыто вкладок: {}  •  Активных WebView в ОЗУ: {}",
                    self.engine.tabs.len(),
                    self.engine.live_webviews_count()
                ))
                .size(12.5)
                .color(pal.text),
            );
            ui.add_space(4.0);
            if ui
                .add(
                    egui::Slider::new(&mut self.settings.sleep_minutes, 1..=60)
                        .text("Сон вкладок (мин)"),
                )
                .changed()
            {
                self.mark_dirty();
            }
            ui.add_space(4.0);
            let sleep_btn = egui::Button::new(RichText::new("Освободить память фоновых вкладок").size(12.5).color(pal.text))
                .fill(pal.chip_bg)
                .rounding(Rounding::same(14.0));
            if ui.add_sized([284.0, 30.0], sleep_btn).clicked() {
                actions.push(UiAction::SleepAllBackground);
            }
        });
    }

    fn draw_panel_security(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ChromePalette,
        actions: &mut Vec<UiAction>,
    ) {
        chrome_card(ui, pal, "Безопасность соединения", |ui| {
            if ui
                .checkbox(&mut self.settings.https_only, "Всегда использовать HTTPS")
                .changed()
            {
                self.mark_dirty();
            }
            ui.label(
                RichText::new("Переводит http:// в https:// и блокирует file:// / javascript:. Нативная оболочка на Rust полностью изолирована от веб-страниц.")
                    .size(11.5)
                    .color(pal.muted),
            );
        });

        chrome_card(ui, pal, "Блокировка рекламы и трекеров", |ui| {
            let mut ab = self.settings.adblock_enabled;
            if ui.checkbox(&mut ab, "Косметическая защита (безопасна для YouTube)").changed() {
                actions.push(UiAction::ToggleAdblock(ab));
            }
            let mut strict = self.settings.adblock_strict;
            if ui.checkbox(&mut strict, "Жёсткая сетевая блокировка трекеров").changed() {
                actions.push(UiAction::ToggleStrictAdblock(strict));
            }
            let host = self.engine.active_host();
            ui.label(
                RichText::new(format!(
                    "Фильтров трекеров: {}  •  Сайт: {}",
                    self.engine.adblock.rules_count(),
                    if host.is_empty() { "новая вкладка" } else { &host }
                ))
                .size(12.0)
                .color(pal.muted),
            );
            if !host.is_empty() {
                let is_wl = self.engine.adblock.is_whitelisted(&host);
                let lbl = if is_wl {
                    "Убрать сайт из исключений"
                } else {
                    "Добавить сайт в исключения"
                };
                let wl_btn = egui::Button::new(RichText::new(lbl).size(12.5).color(pal.text))
                    .fill(pal.chip_bg)
                    .rounding(Rounding::same(14.0));
                if ui.add_sized([284.0, 30.0], wl_btn).clicked() {
                    actions.push(UiAction::ToggleWhitelist(host));
                }
            }
        });

        chrome_card(ui, pal, "Приватность и очистка данных", |ui| {
            let inc_btn = egui::Button::new(RichText::new("Открыть вкладку Инкогнито (Ctrl+Shift+N)").size(12.5).color(pal.text))
                .fill(pal.chip_bg)
                .rounding(Rounding::same(14.0));
            if ui.add_sized([284.0, 30.0], inc_btn).clicked() {
                actions.push(UiAction::NewTab(None, true));
                self.side_panel_open = false;
            }
            ui.add_space(6.0);
            let clear_btn = egui::Button::new(RichText::new("Очистить историю, куки и кеш").size(12.5).color(Color32::WHITE))
                .fill(Color32::from_rgb(186, 44, 56))
                .rounding(Rounding::same(14.0));
            if ui.add_sized([284.0, 30.0], clear_btn).clicked() {
                actions.push(UiAction::ClearBrowsingData);
            }
        });
    }

    fn draw_chrome_newtab(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ChromePalette,
        actions: &mut Vec<UiAction>,
    ) {
        let rect = ui.max_rect();
        let active_inc = self.engine.active_tab().map(|t| t.incognito).unwrap_or(false);
        let has_photo = !active_inc && self.wallpaper_tex.is_some();

        // 1. Фон новой вкладки (фото, градиент Chrome или однотонный цвет темы)
        if has_photo {
            if let Some(tex) = &self.wallpaper_tex {
                let uv = compute_cover_uv(tex.size_vec2(), rect.size());
                ui.painter().image(tex.id(), rect, uv, Color32::WHITE);
                let alpha = (self.settings.wallpaper_dim.clamp(0.0, 0.85) * 255.0) as u8;
                ui.painter().rect_filled(
                    rect,
                    Rounding::ZERO,
                    Color32::from_rgba_unmultiplied(0, 0, 0, alpha),
                );
            }
        } else if !active_inc {
            if let Some((c_top, c_bot)) = self.settings.bg_gradient_colors(pal) {
                let mut mesh = egui::Mesh::default();
                mesh.colored_vertex(rect.left_top(), c_top);
                mesh.colored_vertex(rect.right_top(), c_top);
                mesh.colored_vertex(rect.right_bottom(), c_bot);
                mesh.colored_vertex(rect.left_bottom(), c_bot);
                mesh.add_triangle(0, 1, 2);
                mesh.add_triangle(0, 2, 3);
                ui.painter().add(Shape::mesh(mesh));
            } else {
                ui.painter().rect_filled(rect, Rounding::ZERO, pal.ntp_bg);
            }
        } else {
            ui.painter().rect_filled(rect, Rounding::ZERO, pal.ntp_bg);
        }

        // 2. Центральный блок (Логотип Google, Поиск-пилюля с тенью, Сетка круглых ярлыков)
        let center_w = rect.width().min(584.0);
        let center_y = rect.center().y - 24.0;
        let center_rect = Rect::from_center_size(
            Pos2::new(rect.center().x, center_y),
            Vec2::new(center_w, 360.0),
        );

        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(center_rect), |ui| {
            ui.vertical_centered(|ui| {
                if active_inc {
                    ui.label(
                        RichText::new("Режим инкогнито")
                            .size(34.0)
                            .strong()
                            .color(pal.text),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("История просмотров, куки и данные сайтов не сохраняются на этом устройстве.")
                            .size(13.5)
                            .color(pal.muted),
                    );
                } else {
                    // Фирменный логотип Google (цветной на светлом/чистом фоне или белый на фото/тёмной теме как в Chrome)
                    let use_mono_logo = has_photo
                        || (pal.is_dark && self.settings.color_preset != ChromeColorPreset::Default);
                    ui.horizontal(|ui| {
                        let word_w = 224.0;
                        ui.add_space(((ui.available_width() - word_w) * 0.5).max(0.0));
                        ui.spacing_mut().item_spacing.x = 0.0;
                        let letters = [
                            ("G", Color32::from_rgb(66, 133, 244)),
                            ("o", Color32::from_rgb(234, 67, 53)),
                            ("o", Color32::from_rgb(251, 188, 5)),
                            ("g", Color32::from_rgb(66, 133, 244)),
                            ("l", Color32::from_rgb(52, 168, 83)),
                            ("e", Color32::from_rgb(234, 67, 53)),
                        ];
                        for (ch, col) in letters {
                            let c = if use_mono_logo { Color32::WHITE } else { col };
                            ui.label(RichText::new(ch).size(66.0).strong().color(c));
                        }
                    });
                }

                ui.add_space(24.0);

                // Поисковая строка Chrome с мягкой тенью
                let search_shadow = Shadow {
                    offset: Vec2::new(0.0, 2.0),
                    blur: 12.0,
                    spread: 0.0,
                    color: Color32::from_rgba_unmultiplied(0, 0, 0, if pal.is_dark { 90 } else { 32 }),
                };
                egui::Frame::default()
                    .fill(pal.ntp_search_bg)
                    .stroke(Stroke::new(1.0, pal.border.linear_multiply(0.6)))
                    .rounding(Rounding::same(24.0))
                    .shadow(search_shadow)
                    .inner_margin(Margin::symmetric(18.0, 11.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("⌕").size(18.0).color(pal.muted));
                            ui.add_space(6.0);
                            let edit = egui::TextEdit::singleline(&mut self.home_search)
                                .frame(false)
                                .desired_width(ui.available_width() - 10.0)
                                .font(FontId::proportional(15.0))
                                .text_color(pal.text)
                                .hint_text(format!(
                                    "Введите поисковый запрос в {} или URL",
                                    self.settings.search_engine.title()
                                ));
                            let resp = ui.add(edit);
                            if resp.lost_focus()
                                && ui.input(|i| i.key_pressed(egui::Key::Enter))
                                && !self.home_search.trim().is_empty()
                            {
                                let q = self.home_search.clone();
                                self.home_search.clear();
                                actions.push(UiAction::Navigate(q));
                            }
                        });
                    });

                // Сетка круглых ярлыков Chrome (Shortcuts)
                if self.settings.show_shortcuts && !active_inc {
                    ui.add_space(28.0);
                    let total_items = self.settings.shortcuts.len() + 1;
                    let per_row = 5usize.min(total_items.max(1));
                    let mut remove_idx = None;

                    let mut offset = 0;
                    while offset < total_items {
                        let row_count = (total_items - offset).min(per_row);
                        let tile_w = 104.0;
                        let row_w = row_count as f32 * tile_w;

                        ui.horizontal(|ui| {
                            ui.add_space(((ui.available_width() - row_w) * 0.5).max(0.0));
                            ui.spacing_mut().item_spacing.x = 4.0;

                            for i in offset..(offset + row_count) {
                                let (tile_rect, resp) = ui.allocate_exact_size(
                                    Vec2::new(100.0, 96.0),
                                    Sense::click(),
                                );
                                if resp.hovered() {
                                    ui.painter().rect_filled(
                                        tile_rect,
                                        Rounding::same(10.0),
                                        Color32::from_rgba_unmultiplied(128, 128, 128, 34),
                                    );
                                }

                                let circle_center = Pos2::new(tile_rect.center().x, tile_rect.min.y + 34.0);
                                let text_color = if has_photo { Color32::WHITE } else { pal.text };

                                if i < self.settings.shortcuts.len() {
                                    let sc = &self.settings.shortcuts[i];
                                    let (ch, badge_col) = site_monogram(&sc.url, false, pal.accent);
                                    ui.painter().circle_filled(circle_center, 23.0, pal.chip_bg);
                                    ui.painter().circle_filled(circle_center, 15.0, badge_col);
                                    ui.painter().text(
                                        circle_center,
                                        egui::Align2::CENTER_CENTER,
                                        ch,
                                        FontId::proportional(14.5),
                                        Color32::WHITE,
                                    );
                                    let short_lbl: String = if sc.label.chars().count() > 13 {
                                        sc.label.chars().take(12).collect::<String>() + "…"
                                    } else {
                                        sc.label.clone()
                                    };
                                    ui.painter().text(
                                        Pos2::new(tile_rect.center().x, tile_rect.min.y + 74.0),
                                        egui::Align2::CENTER_CENTER,
                                        short_lbl,
                                        FontId::proportional(12.2),
                                        text_color,
                                    );
                                    let resp = resp.on_hover_text(format!("{} (ПКМ — удалить)", sc.url));
                                    if resp.clicked() {
                                        actions.push(UiAction::Navigate(sc.url.clone()));
                                    }
                                    if resp.secondary_clicked() {
                                        remove_idx = Some(i);
                                    }
                                } else {
                                    // Кнопка "+ Добавить ярлык"
                                    ui.painter().circle_filled(circle_center, 23.0, pal.chip_bg);
                                    ui.painter().text(
                                        circle_center,
                                        egui::Align2::CENTER_CENTER,
                                        "+",
                                        FontId::proportional(22.0),
                                        pal.text,
                                    );
                                    ui.painter().text(
                                        Pos2::new(tile_rect.center().x, tile_rect.min.y + 74.0),
                                        egui::Align2::CENTER_CENTER,
                                        "Добавить",
                                        FontId::proportional(12.2),
                                        text_color,
                                    );
                                    if resp.clicked() {
                                        self.add_shortcut_open = true;
                                        self.new_shortcut_name.clear();
                                        self.new_shortcut_url = "https://".to_string();
                                    }
                                }
                            }
                        });
                        ui.add_space(6.0);
                        offset += row_count;
                    }

                    if let Some(idx) = remove_idx {
                        self.settings.shortcuts.remove(idx);
                        self.mark_dirty();
                    }
                }
            });
        });

        // 3. Фирменная плавающая кнопка «✎ Настроить Chrome» в правом нижнем углу новой вкладки
        if !active_inc {
            let btn_rect = Rect::from_min_size(
                Pos2::new(rect.max.x - 186.0, rect.max.y - 48.0),
                Vec2::new(168.0, 32.0),
            );
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(btn_rect), |ui| {
                let btn_shadow = Shadow {
                    offset: Vec2::new(0.0, 2.0),
                    blur: 8.0,
                    spread: 0.0,
                    color: Color32::from_rgba_unmultiplied(0, 0, 0, 42),
                };
                egui::Frame::default()
                    .fill(pal.chip_bg)
                    .rounding(Rounding::same(16.0))
                    .shadow(btn_shadow)
                    .show(ui, |ui| {
                        let b = egui::Button::new(
                            RichText::new("✎  Настроить Chrome")
                                .size(12.2)
                                .color(pal.accent),
                        )
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::NONE)
                        .rounding(Rounding::same(16.0));
                        if ui.add_sized([168.0, 32.0], b).clicked() {
                            self.toggle_panel(SidePanelTab::Customize);
                        }
                    });
            });
        }
    }

    fn draw_modals_and_toast(&mut self, ctx: &egui::Context, pal: &ChromePalette) {
        if self.add_shortcut_open {
            egui::Window::new("Добавить ярлык")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.set_width(300.0);
                    ui.label("Название:");
                    ui.text_edit_singleline(&mut self.new_shortcut_name);
                    ui.add_space(4.0);
                    ui.label("URL-адрес:");
                    ui.text_edit_singleline(&mut self.new_shortcut_url);
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let ok = egui::Button::new(RichText::new("Готово").color(Color32::WHITE))
                            .fill(pal.accent)
                            .rounding(Rounding::same(14.0));
                        if ui.add_sized([90.0, 28.0], ok).clicked()
                            && !self.new_shortcut_url.trim().is_empty()
                        {
                            let url = BrowserEngine::normalize_url(
                                &self.new_shortcut_url,
                                self.settings.https_only,
                                self.settings.search_engine,
                            );
                            let label = if self.new_shortcut_name.trim().is_empty() {
                                url::Url::parse(&url)
                                    .ok()
                                    .and_then(|u| u.host_str().map(str::to_string))
                                    .unwrap_or_else(|| "Сайт".to_string())
                            } else {
                                self.new_shortcut_name.trim().to_string()
                            };
                            self.settings.shortcuts.push(SiteEntry { label, url });
                            self.mark_dirty();
                            self.add_shortcut_open = false;
                        }
                        if ui.button("Отмена").clicked() {
                            self.add_shortcut_open = false;
                        }
                    });
                });
        }

        if let Some((msg, until)) = &self.toast {
            if Instant::now() < *until {
                let screen = ctx.screen_rect();
                let box_rect = Rect::from_min_size(
                    Pos2::new(screen.center().x - 150.0, screen.max.y - 54.0),
                    Vec2::new(300.0, 36.0),
                );
                let painter = ctx.layer_painter(egui::LayerId::new(
                    egui::Order::Foreground,
                    egui::Id::new("chrome_toast"),
                ));
                painter.rect(
                    box_rect,
                    Rounding::same(10.0),
                    Color32::from_rgb(32, 33, 36),
                    Stroke::new(1.0, pal.accent),
                );
                painter.text(
                    box_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    msg,
                    FontId::proportional(12.5),
                    Color32::WHITE,
                );
            } else {
                self.toast = None;
            }
        }
    }
}

impl eframe::App for ChromeRustApp {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if self.engine.poll_events() {
            self.sync_url_field();
        }

        if self.last_sleep_check.elapsed() >= Duration::from_secs(15) {
            self.last_sleep_check = Instant::now();
            let timeout = Duration::from_secs(self.settings.sleep_minutes.clamp(1, 240) * 60);
            self.engine.sleep_inactive_tabs(timeout, false);
        }

        if let Some(dirty) = self.settings_dirty_at {
            if dirty.elapsed() >= Duration::from_millis(300) {
                save_settings(&self.data_dir, &self.settings);
                self.settings_dirty_at = None;
            }
        }

        let active_inc = self.engine.active_tab().map(|t| t.incognito).unwrap_or(false);
        let pal = self.settings.palette(active_inc);
        self.sync_egui_visuals(ctx, &pal);

        let mut actions = Vec::new();
        self.handle_shortcuts(ctx, &mut actions);
        self.draw_chrome_header(ctx, &pal, &mut actions);
        self.draw_chrome_side_panel(ctx, &pal, &mut actions);

        let is_newtab = self.engine.active_tab().map(|t| t.is_newtab()).unwrap_or(true);
        let mut content_rect = Rect::NOTHING;

        egui::CentralPanel::default()
            .frame(egui::Frame::default().fill(pal.ntp_bg).inner_margin(Margin::same(0.0)))
            .show(ctx, |ui| {
                content_rect = ui.max_rect();
                if is_newtab {
                    self.draw_chrome_newtab(ui, &pal, &mut actions);
                }
            });

        self.draw_modals_and_toast(ctx, &pal);
        self.apply_actions(ctx, actions);

        let hide_webview = self.add_shortcut_open;
        self.engine.sync_webview(frame, ctx, content_rect, hide_webview);

        if self.toast.is_some() {
            ctx.request_repaint_after(Duration::from_millis(400));
        } else {
            ctx.request_repaint_after(Duration::from_secs(15));
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        save_settings(&self.data_dir, &self.settings);
    }
}

fn chrome_card(
    ui: &mut egui::Ui,
    pal: &ChromePalette,
    title: &str,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    egui::Frame::default()
        .fill(pal.card_bg)
        .stroke(Stroke::new(1.0, pal.border))
        .rounding(Rounding::same(12.0))
        .inner_margin(Margin::same(12.0))
        .show(ui, |ui| {
            ui.set_width(288.0);
            ui.label(RichText::new(title).size(13.0).strong().color(pal.text));
            ui.add_space(6.0);
            add_contents(ui);
        });
}

fn draw_circle_icon_btn(
    ui: &mut egui::Ui,
    glyph: &str,
    diameter: f32,
    font_size: f32,
    color: Color32,
    hover_bg: Color32,
    tooltip: &str,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(diameter), Sense::click());
    if resp.hovered() {
        ui.painter().circle_filled(rect.center(), diameter * 0.5, hover_bg);
    }
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        glyph,
        FontId::proportional(font_size),
        color,
    );
    resp.on_hover_text(tooltip).clicked()
}

/// Двухцветный круглый индикатор темы (как в «Настроить Chrome»)
fn draw_chrome_swatch(
    ui: &mut egui::Ui,
    top_half: Color32,
    bottom_half: Color32,
    selected: bool,
    ring_color: Color32,
    tooltip: &str,
) -> bool {
    let size = 42.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let center = rect.center();
    let r = 17.5;

    // Верхняя/левая часть круга
    ui.painter().circle_filled(center, r, top_half);

    // Нижняя/правая диагональная половина круга
    let mut pts = Vec::with_capacity(18);
    for step in 0..=16 {
        let angle = -std::f32::consts::FRAC_PI_4 + (step as f32 / 16.0) * std::f32::consts::PI;
        pts.push(Pos2::new(
            center.x + r * angle.cos(),
            center.y + r * angle.sin(),
        ));
    }
    ui.painter().add(Shape::convex_polygon(pts, bottom_half, Stroke::NONE));

    if selected {
        ui.painter().circle_stroke(center, r + 3.0, Stroke::new(2.2, ring_color));
        ui.painter().text(
            center,
            egui::Align2::CENTER_CENTER,
            "✓",
            FontId::proportional(14.0),
            Color32::WHITE,
        );
    } else if resp.hovered() {
        ui.painter().circle_stroke(
            center,
            r + 2.0,
            Stroke::new(1.5, Color32::from_rgba_unmultiplied(128, 128, 128, 130)),
        );
    }

    resp.on_hover_text(tooltip).clicked()
}

fn site_monogram(raw_url: &str, incognito: bool, fallback_accent: Color32) -> (String, Color32) {
    if incognito {
        return ("И".to_string(), Color32::from_rgb(95, 99, 104));
    }
    if raw_url == NEWTAB_URL {
        return ("G".to_string(), fallback_accent);
    }
    let host = url::Url::parse(raw_url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .unwrap_or_default();
    let clean = host.trim_start_matches("www.");
    if clean.contains("youtube.com") || clean.contains("youtu.be") {
        return ("▶".to_string(), Color32::from_rgb(220, 38, 38));
    }
    if clean.contains("github.com") {
        return ("G".to_string(), Color32::from_rgb(36, 41, 47));
    }
    if clean.contains("google.") {
        return ("G".to_string(), Color32::from_rgb(66, 133, 244));
    }
    if clean.contains("rust-lang.org") {
        return ("R".to_string(), Color32::from_rgb(206, 66, 43));
    }
    if clean.contains("wikipedia.org") {
        return ("W".to_string(), Color32::from_rgb(80, 86, 94));
    }
    if clean.contains("yandex.") {
        return ("Я".to_string(), Color32::from_rgb(235, 50, 40));
    }
    let ch = clean
        .chars()
        .next()
        .unwrap_or('W')
        .to_uppercase()
        .to_string();
    let hash: u32 = clean.bytes().fold(0u32, |acc, b| acc.wrapping_mul(31).wrapping_add(b as u32));
    let palette = [
        Color32::from_rgb(26, 115, 232),
        Color32::from_rgb(24, 128, 56),
        Color32::from_rgb(147, 51, 234),
        Color32::from_rgb(217, 119, 6),
        Color32::from_rgb(14, 116, 144),
        Color32::from_rgb(190, 24, 93),
    ];
    (ch, palette[(hash as usize) % palette.len()])
}

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    #[cfg(target_os = "windows")]
    let candidates = [r"C:\Windows\Fonts\segoeui.ttf", r"C:\Windows\Fonts\arial.ttf"];
    #[cfg(not(target_os = "windows"))]
    let candidates: [&str; 0] = [];

    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("system_ui".to_owned(), egui::FontData::from_owned(bytes).into());
            if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
                family.insert(0, "system_ui".to_owned());
            }
            break;
        }
    }
    ctx.set_fonts(fonts);
}

fn load_wallpaper_texture(ctx: &egui::Context, path: &str) -> Option<egui::TextureHandle> {
    let img = image::open(path).ok()?.thumbnail(1920, 1080);
    let rgba = img.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    let color_image = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
    Some(ctx.load_texture("chrome_wallpaper", color_image, egui::TextureOptions::LINEAR))
}

fn compute_cover_uv(tex_size: Vec2, rect_size: Vec2) -> Rect {
    if tex_size.x <= 0.0 || tex_size.y <= 0.0 || rect_size.x <= 0.0 || rect_size.y <= 0.0 {
        return Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    }
    let tex_aspect = tex_size.x / tex_size.y;
    let rect_aspect = rect_size.x / rect_size.y;
    if tex_aspect > rect_aspect {
        let scale = rect_aspect / tex_aspect;
        let pad = (1.0 - scale) * 0.5;
        Rect::from_min_max(Pos2::new(pad, 0.0), Pos2::new(1.0 - pad, 1.0))
    } else {
        let scale = tex_aspect / rect_aspect;
        let pad = (1.0 - scale) * 0.5;
        Rect::from_min_max(Pos2::new(0.0, pad), Pos2::new(1.0, 1.0 - pad))
    }
}
