use crate::command::Backend;
use crate::i18n::Language;

use super::runtime::ShortcutHintCache;

/// Where the GUI runs: the desktop app, or the browser demo backed by a simulated drive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Host {
    Desktop,
    WebDemo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ThemeChoice {
    System,
    Dark,
    Light,
}

impl ThemeChoice {
    pub fn to_egui(self) -> eframe::egui::ThemePreference {
        match self {
            Self::System => eframe::egui::ThemePreference::System,
            Self::Dark => eframe::egui::ThemePreference::Dark,
            Self::Light => eframe::egui::ThemePreference::Light,
        }
    }
}

/// Persisted user settings, stored via eframe `Storage` and restored on launch.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct PersistedSettings {
    pub backend: Backend,
    pub tool_path: String,
    pub sdf_path: String,
    pub auto_detected: bool,
    pub language: Language,
    pub theme: ThemeChoice,
}

impl Default for PersistedSettings {
    fn default() -> Self {
        Self {
            backend: Backend::SdfTool,
            tool_path: String::new(),
            sdf_path: String::new(),
            auto_detected: false,
            language: Language::Auto,
            theme: ThemeChoice::System,
        }
    }
}

/// eframe `Storage` key under which [`PersistedSettings`] is saved.
pub const SETTINGS_STORAGE_KEY: &str = "sdf-flash-gui-settings";

#[derive(Debug)]
pub struct Chrome {
    pub shortcut_hints: ShortcutHintCache,
    pub exiting: bool,
    pub show_settings: bool,
    pub show_about: bool,
    pub show_quit_confirmation: bool,
    pub show_flash_failure_dialog: bool,
    /// egui time until which the Settings toolbar button should pulse (no-backend nudge).
    pub settings_nudge_until: Option<f64>,
    pub language: Language,
    pub resolved_lang: Language,
    pub theme: ThemeChoice,
    pub host: Host,
}
