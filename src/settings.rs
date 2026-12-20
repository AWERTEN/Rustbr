use eframe::egui::Color32;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChromeAppearance {
    Light,
    Dark,
}

impl Default for ChromeAppearance {
    fn default() -> Self {
        Self::Light
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChromeColorPreset {
    Default,
    OceanBlue,
    SkyCyan,
    MintGreen,
    ForestSage,
    WarmAmber,
    Terracotta,
    BlossomPink,
    Lavender,
    SlateGray,
    Custom,
}

impl Default for ChromeColorPreset {
    fn default() -> Self {
        Self::Default
    }
}

impl ChromeColorPreset {
    pub const ALL: &'static [ChromeColorPreset] = &[
        Self::Default,
        Self::OceanBlue,
        Self::SkyCyan,
        Self::MintGreen,
        Self::ForestSage,
        Self::WarmAmber,
        Self::Terracotta,
        Self::BlossomPink,
        Self::Lavender,
        Self::SlateGray,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Default => "Стандартная",
            Self::OceanBlue => "Синяя",
            Self::SkyCyan => "Лазурная",
            Self::MintGreen => "Мятная",
            Self::ForestSage => "Шалфей",
            Self::WarmAmber => "Янтарная",
            Self::Terracotta => "Коралловая",
            Self::BlossomPink => "Розовая",
            Self::Lavender => "Лавандовая",
            Self::SlateGray => "Графитовая",
            Self::Custom => "Свой цвет",
        }
    }

    pub fn seed_rgb(self, custom: [u8; 3]) -> [u8; 3] {
        match self {
            Self::Default => [26, 115, 232],
            Self::OceanBlue => [11, 87, 208],
            Self::SkyCyan => [0, 128, 152],
            Self::MintGreen => [24, 128, 56],
            Self::ForestSage => [82, 110, 83],
            Self::WarmAmber => [194, 108, 0],
            Self::Terracotta => [197, 57, 41],
            Self::BlossomPink => [194, 24, 91],
            Self::Lavender => [118, 39, 187],
            Self::SlateGray => [95, 99, 104],
            Self::Custom => custom,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChromeBackground {
    ThemeSolid,
    OceanGradient,
    SunsetGradient,
    AuroraGradient,
    ForestGradient,
}

impl Default for ChromeBackground {
    fn default() -> Self {
        Self::ThemeSolid
    }
}

impl ChromeBackground {
    pub const ALL: &'static [ChromeBackground] = &[
        Self::ThemeSolid,
        Self::OceanGradient,
        Self::SunsetGradient,
        Self::AuroraGradient,
        Self::ForestGradient,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::ThemeSolid => "Классический (в цвет темы)",
            Self::OceanGradient => "Океан",
            Self::SunsetGradient => "Тёплый закат",
            Self::AuroraGradient => "Северное сияние",
            Self::ForestGradient => "Лесной туман",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CloseTabMode {
    Both,
    CrossOnly,
    DoubleClickOnly,
}

impl Default for CloseTabMode {
    fn default() -> Self {
        Self::Both
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SearchEngine {
    Google,
    DuckDuckGo,
    Yandex,
    Bing,
}

impl Default for SearchEngine {
    fn default() -> Self {
        Self::Google
    }
}

impl SearchEngine {
    pub fn title(self) -> &'static str {
        match self {
            Self::Google => "Google",
            Self::DuckDuckGo => "DuckDuckGo",
            Self::Yandex => "Яндекс",
            Self::Bing => "Bing",
        }
    }

    pub fn search_url(self, query: &str) -> String {
        let (base, param) = match self {
            Self::Google => ("https://www.google.com/search", "q"),
            Self::DuckDuckGo => ("https://duckduckgo.com/", "q"),
            Self::Yandex => ("https://yandex.ru/search/", "text"),
            Self::Bing => ("https://www.bing.com/search", "q"),
        };
        url::Url::parse_with_params(base, &[(param, query)])
            .map(|u| u.to_string())
            .unwrap_or_else(|_| base.to_string())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SiteEntry {
    pub label: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub appearance: ChromeAppearance,
    pub color_preset: ChromeColorPreset,
    pub custom_color: [u8; 3],
    pub background: ChromeBackground,
    pub wallpaper_path: Option<String>,
    pub wallpaper_dim: f32,
    pub show_shortcuts: bool,
    pub show_bookmarks_bar: bool,
    pub show_home_button: bool,
    pub home_url: String,
    pub search_engine: SearchEngine,
    pub close_tab_mode: CloseTabMode,
    pub sleep_minutes: u64,
    pub https_only: bool,
    pub adblock_enabled: bool,
    pub adblock_strict: bool,
    pub shortcuts: Vec<SiteEntry>,
    pub bookmarks: Vec<SiteEntry>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            appearance: ChromeAppearance::Light,
            color_preset: ChromeColorPreset::Default,
            custom_color: [26, 115, 232],
            background: ChromeBackground::ThemeSolid,
            wallpaper_path: None,
            wallpaper_dim: 0.28,
            show_shortcuts: true,
            show_bookmarks_bar: true,
            show_home_button: true,
            home_url: "klever://newtab".to_string(),
            search_engine: SearchEngine::Google,
            close_tab_mode: CloseTabMode::Both,
            sleep_minutes: 5,
            https_only: true,
            adblock_enabled: true,
            adblock_strict: false,
            shortcuts: vec![
                SiteEntry {
                    label: "YouTube".to_string(),
                    url: "https://youtube.com".to_string(),
                },
                SiteEntry {
                    label: "GitHub".to_string(),
                    url: "https://github.com".to_string(),
                },
                SiteEntry {
                    label: "Google".to_string(),
                    url: "https://google.com".to_string(),
                },
                SiteEntry {
                    label: "Rust".to_string(),
                    url: "https://rust-lang.org".to_string(),
                },
            ],
            bookmarks: vec![
                SiteEntry {
                    label: "YouTube".to_string(),
                    url: "https://youtube.com".to_string(),
                },
                SiteEntry {
                    label: "GitHub".to_string(),
                    url: "https://github.com".to_string(),
                },
                SiteEntry {
                    label: "Wikipedia".to_string(),
                    url: "https://ru.wikipedia.org".to_string(),
                },
            ],
        }
    }
}

/// Вычисляемая палитра Google Chrome (Material You / Chrome Refresh)
#[derive(Debug, Clone, Copy)]
pub struct ChromePalette {
    pub is_dark: bool,
    pub tab_strip_bg: Color32,
    pub tab_hover: Color32,
    pub tab_divider: Color32,
    pub toolbar_bg: Color32,
    pub omnibox_bg: Color32,
    pub omnibox_focus_bg: Color32,
    pub ntp_bg: Color32,
    pub ntp_search_bg: Color32,
    pub chip_bg: Color32,
    pub chip_hover: Color32,
    pub panel_bg: Color32,
    pub card_bg: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub border: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
}

impl Settings {
    pub fn palette(&self, incognito: bool) -> ChromePalette {
        if incognito {
            return ChromePalette {
                is_dark: true,
                tab_strip_bg: Color32::from_rgb(27, 28, 31),
                tab_hover: Color32::from_rgb(44, 46, 52),
                tab_divider: Color32::from_rgba_unmultiplied(255, 255, 255, 34),
                toolbar_bg: Color32::from_rgb(50, 52, 58),
                omnibox_bg: Color32::from_rgb(32, 33, 36),
                omnibox_focus_bg: Color32::from_rgb(24, 25, 28),
                ntp_bg: Color32::from_rgb(32, 33, 36),
                ntp_search_bg: Color32::from_rgb(45, 47, 52),
                chip_bg: Color32::from_rgb(48, 50, 56),
                chip_hover: Color32::from_rgb(62, 65, 73),
                panel_bg: Color32::from_rgb(32, 33, 36),
                card_bg: Color32::from_rgb(42, 44, 49),
                text: Color32::from_rgb(232, 234, 237),
                muted: Color32::from_rgb(154, 160, 166),
                border: Color32::from_rgb(70, 73, 80),
                accent: Color32::from_rgb(168, 199, 250),
                accent_soft: Color32::from_rgb(45, 58, 78),
            };
        }

        let seed_arr = self.color_preset.seed_rgb(self.custom_color);
        let seed = Color32::from_rgb(seed_arr[0], seed_arr[1], seed_arr[2]);
        let is_default = self.color_preset == ChromeColorPreset::Default;

        match self.appearance {
            ChromeAppearance::Light => {
                let tab_strip_bg = if is_default {
                    Color32::from_rgb(211, 227, 253) // Фирменный оттенок Chrome Refresh Light
                } else {
                    mix(Color32::from_rgb(242, 244, 248), seed, 0.24)
                };
                let toolbar_bg = if is_default {
                    Color32::WHITE
                } else {
                    mix(Color32::WHITE, seed, 0.03)
                };
                let omnibox_bg = if is_default {
                    Color32::from_rgb(237, 242, 250)
                } else {
                    mix(Color32::from_rgb(241, 243, 246), seed, 0.11)
                };
                let ntp_bg = if is_default {
                    Color32::WHITE
                } else {
                    mix(Color32::WHITE, seed, 0.09)
                };
                ChromePalette {
                    is_dark: false,
                    tab_strip_bg,
                    tab_hover: mix(tab_strip_bg, seed, 0.14),
                    tab_divider: Color32::from_rgba_unmultiplied(31, 31, 31, 38),
                    toolbar_bg,
                    omnibox_bg,
                    omnibox_focus_bg: Color32::WHITE,
                    ntp_bg,
                    ntp_search_bg: Color32::WHITE,
                    chip_bg: mix(Color32::WHITE, seed, 0.15),
                    chip_hover: mix(Color32::WHITE, seed, 0.24),
                    panel_bg: Color32::from_rgb(248, 249, 250),
                    card_bg: Color32::WHITE,
                    text: Color32::from_rgb(31, 31, 31),
                    muted: Color32::from_rgb(95, 99, 104),
                    border: Color32::from_rgb(218, 220, 224),
                    accent: if is_default {
                        Color32::from_rgb(11, 87, 208)
                    } else {
                        seed
                    },
                    accent_soft: mix(Color32::WHITE, seed, 0.18),
                }
            }
            ChromeAppearance::Dark => {
                let tab_strip_bg = if is_default {
                    Color32::from_rgb(31, 32, 36)
                } else {
                    mix(Color32::from_rgb(26, 28, 32), seed, 0.18)
                };
                let toolbar_bg = if is_default {
                    Color32::from_rgb(53, 54, 58)
                } else {
                    mix(Color32::from_rgb(46, 48, 54), seed, 0.14)
                };
                let omnibox_bg = if is_default {
                    Color32::from_rgb(32, 33, 36)
                } else {
                    mix(Color32::from_rgb(30, 32, 37), seed, 0.10)
                };
                let ntp_bg = if is_default {
                    Color32::from_rgb(32, 33, 36)
                } else {
                    mix(Color32::from_rgb(30, 32, 37), seed, 0.13)
                };
                let accent = if is_default {
                    Color32::from_rgb(168, 199, 250)
                } else {
                    mix(seed, Color32::WHITE, 0.45)
                };
                ChromePalette {
                    is_dark: true,
                    tab_strip_bg,
                    tab_hover: mix(tab_strip_bg, Color32::WHITE, 0.10),
                    tab_divider: Color32::from_rgba_unmultiplied(255, 255, 255, 36),
                    toolbar_bg,
                    omnibox_bg,
                    omnibox_focus_bg: Color32::from_rgb(24, 25, 28),
                    ntp_bg,
                    ntp_search_bg: mix(Color32::from_rgb(48, 50, 56), seed, 0.08),
                    chip_bg: mix(Color32::from_rgb(48, 50, 56), seed, 0.22),
                    chip_hover: mix(Color32::from_rgb(64, 67, 75), seed, 0.26),
                    panel_bg: Color32::from_rgb(32, 33, 36),
                    card_bg: Color32::from_rgb(42, 44, 50),
                    text: Color32::from_rgb(227, 227, 227),
                    muted: Color32::from_rgb(154, 160, 166),
                    border: Color32::from_rgb(72, 75, 82),
                    accent,
                    accent_soft: mix(Color32::from_rgb(38, 40, 46), seed, 0.30),
                }
            }
        }
    }

    pub fn bg_gradient_colors(&self, pal: &ChromePalette) -> Option<(Color32, Color32)> {
        match self.background {
            ChromeBackground::ThemeSolid => None,
            ChromeBackground::OceanGradient => Some(if pal.is_dark {
                (Color32::from_rgb(15, 39, 64), Color32::from_rgb(18, 62, 78))
            } else {
                (Color32::from_rgb(219, 238, 255), Color32::from_rgb(206, 242, 245))
            }),
            ChromeBackground::SunsetGradient => Some(if pal.is_dark {
                (Color32::from_rgb(66, 28, 48), Color32::from_rgb(92, 47, 36))
            } else {
                (Color32::from_rgb(255, 228, 221), Color32::from_rgb(255, 241, 212))
            }),
            ChromeBackground::AuroraGradient => Some(if pal.is_dark {
                (Color32::from_rgb(22, 48, 56), Color32::from_rgb(47, 32, 72))
            } else {
                (Color32::from_rgb(216, 247, 236), Color32::from_rgb(230, 224, 255))
            }),
            ChromeBackground::ForestGradient => Some(if pal.is_dark {
                (Color32::from_rgb(20, 42, 32), Color32::from_rgb(32, 54, 46))
            } else {
                (Color32::from_rgb(222, 243, 227), Color32::from_rgb(236, 246, 232))
            }),
        }
    }
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let ch = |x: u8, y: u8| -> u8 { (x as f32 + (y as f32 - x as f32) * t).round() as u8 };
    Color32::from_rgb(ch(a.r(), b.r()), ch(a.g(), b.g()), ch(a.b(), b.b()))
}

pub fn app_data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_DATA_HOME"))
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join("KleverRust");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn load_settings(dir: &Path) -> Settings {
    fs::read_to_string(dir.join("chrome_settings_v5.json"))
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

pub fn save_settings(dir: &Path, settings: &Settings) {
    if let Ok(text) = serde_json::to_string_pretty(settings) {
        let _ = fs::write(dir.join("chrome_settings_v5.json"), text);
    }
}
