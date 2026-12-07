use crate::gui::file_dialog::FileDialog;
use crate::gui::state::AppState;
use crate::i18n::{t, t_with_args, L10nKey, Language};

use eframe::egui;
use egui_phosphor::regular as icon;

use crate::gui::icon_button;

/// Renders a TextEdit + Browse button row. Returns `true` if the path changed.
pub(crate) fn file_picker(
    ui: &mut egui::Ui,
    path: &mut String,
    filter_name: &str,
    extensions: &[&str],
    lang: Language,
    dialog: &impl FileDialog,
    enabled: bool,
) -> bool {
    let initial_dir = std::path::Path::new(path)
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(|p| p.to_path_buf());
    let mut changed = false;
    ui.add_enabled_ui(enabled, |ui| {
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(icon_button(
                        ui,
                        icon::FOLDER_OPEN,
                        t(L10nKey::BtnBrowse, lang),
                    ))
                    .clicked()
                {
                    if let Some(file) = dialog.pick_file_with_title(
                        filter_name,
                        filter_name,
                        extensions,
                        initial_dir.as_deref(),
                    ) {
                        *path = file.to_string_lossy().to_string();
                        changed = true;
                    }
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    let hint = path.clone();
                    let edit = egui::TextEdit::singleline(path).desired_width(ui.available_width());
                    let resp = ui.add(edit);
                    changed |= resp.changed();
                    if !hint.is_empty() {
                        resp.on_hover_text(hint);
                    }
                });
            });
        })
    });
    changed
}

pub(super) fn show_confirmation_input(ui: &mut egui::Ui, state: &mut AppState, required: &str) {
    ui.label(t_with_args(
        L10nKey::LabelTypeToConfirm,
        state.chrome.resolved_lang,
        &[("required", required)],
    ));
    ui.add(
        egui::TextEdit::singleline(&mut state.flash.confirmation)
            .desired_width(ui.available_width()),
    );
}

pub(super) fn shortcut_hint(base: &str, mac: &str, other: &str) -> String {
    let combo = if cfg!(target_os = "macos") {
        mac
    } else {
        other
    };
    format!("{base} ({combo})")
}
