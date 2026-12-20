pub mod demo;
pub mod file_dialog;
mod ops;
mod start_gate;
pub mod state;
mod theme;
mod update;
mod validation;
mod views;
mod workers;

pub use crate::drive::find_sdf_bin;

use eframe::egui;

use state::{AppState, PersistedSettings, SETTINGS_STORAGE_KEY};
use theme::apply_app_text_styles;
use update::App;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) use theme::window_icon;
pub(crate) use theme::{
    button_text_size, combo_label_text, icon_button, icon_rich, section_heading,
    toolbar_icon_button, GAP_MEDIUM, GAP_SMALL, GAP_TINY,
};
#[doc(hidden)]
pub use workers::{drain_worker_messages, StreamEvent, WorkerMsg};

#[cfg(not(target_arch = "wasm32"))]
const WINDOW_WIDTH: f32 = 480.0;
#[cfg(not(target_arch = "wasm32"))]
const WINDOW_HEIGHT: f32 = 720.0;
#[cfg(not(target_arch = "wasm32"))]
const WINDOW_MIN_WIDTH: f32 = 400.0;
#[cfg(not(target_arch = "wasm32"))]
const WINDOW_MIN_HEIGHT: f32 = 620.0;

pub(crate) const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OperationMode {
    Read,
    Write,
    Recover,
}

fn configure_context(cc: &eframe::CreationContext<'_>) -> AppState {
    let mut fonts = egui::FontDefinitions::default();
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    cc.egui_ctx.set_fonts(fonts);
    apply_app_text_styles(&cc.egui_ctx);

    let persisted = cc
        .storage
        .and_then(|s| eframe::get_value::<PersistedSettings>(s, SETTINGS_STORAGE_KEY));
    let state = AppState::with_persisted(persisted.as_ref());
    cc.egui_ctx.set_theme(state.chrome.theme.to_egui());
    state
}

#[cfg(not(target_arch = "wasm32"))]
pub fn run() -> Result<(), eframe::Error> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([WINDOW_WIDTH, WINDOW_HEIGHT])
            .with_min_inner_size([WINDOW_MIN_WIDTH, WINDOW_MIN_HEIGHT])
            .with_resizable(true)
            .with_icon(window_icon()),
        ..Default::default()
    };
    eframe::run_native(
        crate::branding::DISPLAY_NAME,
        options,
        Box::new(|cc| {
            let state = configure_context(cc);
            Ok(Box::new(App::new(
                state,
                std::sync::Arc::new(crate::process_runner::NativeRunner),
                &cc.egui_ctx,
            )))
        }),
    )
}

/// Browser demo (ADR 0011): the desktop UI over [`demo::DemoRunner`].
pub fn create_web_demo(cc: &eframe::CreationContext<'_>) -> Box<dyn eframe::App> {
    let mut state = configure_context(cc);
    demo::enter_web_demo(&mut state);
    let runner = std::sync::Arc::new(demo::DemoRunner::new(cc.egui_ctx.clone()));
    Box::new(App::new(state, runner, &cc.egui_ctx))
}

#[cfg(test)]
mod tests {
    use crate::i18n::{t, L10nKey, Language};

    #[test]
    fn window_icon_is_valid_png() {
        let icon = super::window_icon();
        assert!(icon.width > 0);
        assert!(icon.height > 0);
        assert_eq!(
            icon.rgba.len(),
            (icon.width as usize) * (icon.height as usize) * 4
        );
    }

    #[test]
    fn default_window_is_larger_than_minimum() {
        assert!(super::WINDOW_WIDTH > super::WINDOW_MIN_WIDTH);
        assert!(super::WINDOW_HEIGHT > super::WINDOW_MIN_HEIGHT);
        assert!(super::WINDOW_WIDTH >= 480.0);
        assert!(super::WINDOW_HEIGHT >= 720.0);
    }

    #[test]
    fn apply_app_text_styles_raises_body_above_egui_default() {
        let ctx = eframe::egui::Context::default();
        super::apply_app_text_styles(&ctx);
        let body = ctx
            .global_style()
            .text_styles
            .get(&eframe::egui::TextStyle::Body)
            .map(|f| f.size);
        let button = ctx
            .global_style()
            .text_styles
            .get(&eframe::egui::TextStyle::Button)
            .map(|f| f.size);
        let heading = ctx
            .global_style()
            .text_styles
            .get(&eframe::egui::TextStyle::Heading)
            .map(|f| f.size);
        assert_eq!(body, Some(14.0));
        assert_eq!(button, Some(14.0));
        assert_eq!(heading, Some(19.0));
    }

    #[test]
    fn test_credits_html_matches_gui_about() {
        let manifest_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let credits_path = manifest_dir.join("assets/Credits.html");
        assert!(
            credits_path.exists(),
            "Credits.html does not exist at {:?}",
            credits_path
        );

        let html = std::fs::read_to_string(&credits_path).expect("Failed to read Credits.html");

        let desc = t(L10nKey::AboutDescription, Language::English);
        let ack_title = t(L10nKey::AboutAcknowledgementsTitle, Language::English);
        let clean_title = ack_title.trim_end_matches(':');
        let mkv_text = t(L10nKey::AboutBackendAckText, Language::English);
        let creator_text = t(L10nKey::AboutCreatorAckText, Language::English);

        assert!(
            html.contains(desc),
            "Credits.html is missing description: {}",
            desc
        );
        assert!(
            !html.contains("Built with"),
            "Credits.html should not describe the tech stack"
        );
        assert!(
            html.contains(clean_title),
            "Credits.html is missing acknowledgements title: {}",
            clean_title
        );

        let home = crate::branding::MAKEMKV_HOME_URL;
        assert!(
            html.contains(&format!("href=\"{home}\"")),
            "Credits.html missing MakeMKV home link ({home})"
        );
        assert!(
            html.contains(mkv_text),
            "Credits.html missing backend ack text: {mkv_text}"
        );
        assert!(
            html.contains("<b>MakeMKV</b>"),
            "Credits.html missing MakeMKV brand markup"
        );

        let marty_html = format!("<b>MartyMcNuts</b> {}", creator_text);
        assert!(
            html.contains(&marty_html),
            "Creator ack mismatch in HTML. Expected to find: {}",
            marty_html
        );

        let link_html = "href=\"https://github.com/thedavidweng/sdf-flash-gui\"";
        assert!(
            html.contains(link_html),
            "GitHub URL link mismatch in HTML. Expected to find: {}",
            link_html
        );
    }

    #[test]
    fn test_validate_tool_path() {
        use super::validation::validate_tool_path;
        use crate::command::Backend;
        use crate::i18n::Language;

        assert!(validate_tool_path("", Backend::SdfTool, Language::English).is_err());
        assert!(validate_tool_path("   ", Backend::SdfTool, Language::English).is_err());

        let temp_dir = std::env::temp_dir();

        let sdftool_file = temp_dir.join("test_sdftool_temp");
        std::fs::write(&sdftool_file, b"").unwrap();
        assert!(validate_tool_path(
            &sdftool_file.to_string_lossy(),
            Backend::SdfTool,
            Language::English
        )
        .is_ok());
        assert!(validate_tool_path(
            &sdftool_file.to_string_lossy(),
            Backend::MakeMkvCon,
            Language::English
        )
        .is_err());
        let _ = std::fs::remove_file(&sdftool_file);

        let makemkv_file = temp_dir.join("test_makemkvcon_temp");
        std::fs::write(&makemkv_file, b"").unwrap();
        assert!(validate_tool_path(
            &makemkv_file.to_string_lossy(),
            Backend::MakeMkvCon,
            Language::English
        )
        .is_ok());
        assert!(validate_tool_path(
            &makemkv_file.to_string_lossy(),
            Backend::SdfTool,
            Language::English
        )
        .is_err());
        let _ = std::fs::remove_file(&makemkv_file);

        let non_existent = temp_dir.join("does-not-exist-sdftool");
        assert!(validate_tool_path(
            &non_existent.to_string_lossy(),
            Backend::SdfTool,
            Language::English
        )
        .is_err());
    }

    #[test]
    fn test_validate_sdf_path() {
        use super::validation::validate_sdf_path;
        use crate::i18n::Language;

        assert!(validate_sdf_path("", Language::English).is_ok());
        assert!(validate_sdf_path("  ", Language::English).is_ok());

        let temp_dir = std::env::temp_dir();

        let bin_file = temp_dir.join("test_sdf_temp.bin");
        std::fs::write(&bin_file, b"").unwrap();
        assert!(validate_sdf_path(&bin_file.to_string_lossy(), Language::English).is_ok());
        let _ = std::fs::remove_file(&bin_file);

        let txt_file = temp_dir.join("test_sdf_temp.txt");
        std::fs::write(&txt_file, b"").unwrap();
        assert!(validate_sdf_path(&txt_file.to_string_lossy(), Language::English).is_err());
        let _ = std::fs::remove_file(&txt_file);

        let non_existent = temp_dir.join("does-not-exist.bin");
        assert!(validate_sdf_path(&non_existent.to_string_lossy(), Language::English).is_err());
    }

    #[test]
    fn test_app_state() {
        use super::state::AppState;
        use crate::drive::Drive;

        let mut state = AppState::with_persisted(None);
        assert_eq!(state.runtime.status_message, "Ready");
        assert_eq!(state.runtime.progress, 0.0);
        assert!(!state.runtime.busy);
        assert!(state.runtime.log_text.is_empty());

        state.log("Hello");
        assert_eq!(state.runtime.log_text, "Hello");
        state.log("World");
        assert_eq!(state.runtime.log_text, "Hello\nWorld");

        state.set_status("Working...", 50.0);
        assert_eq!(state.runtime.status_message, "Working...");
        assert_eq!(state.runtime.progress, 50.0);

        state.set_status("Overworking...", 120.0);
        assert_eq!(state.runtime.progress, 100.0);
        state.set_status("Underworking...", -10.0);
        assert_eq!(state.runtime.progress, 0.0);

        assert!(state.selected_drive().is_none());
        let mock_drive = Drive {
            device: "/dev/mock_device".to_string(),
            vendor: "MockVendor".to_string(),
            product: "MockProduct".to_string(),
            revision: "1.00".to_string(),
            ..Default::default()
        };
        state.drive.drives.push(mock_drive.clone());
        state.drive.selected_drive = Some(0);

        let selected = state.selected_drive().unwrap();
        assert_eq!(selected.device, "/dev/mock_device");
        assert_eq!(selected.vendor, "MockVendor");
        assert_eq!(selected.product, "MockProduct");
        assert_eq!(selected.revision, "1.00");

        state.drive.selected_drive = Some(1);
        assert!(state.selected_drive().is_none());
    }
}
