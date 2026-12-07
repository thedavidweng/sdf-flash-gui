use crate::command;
use crate::gui::file_dialog::FileDialog;
use crate::gui::ops;
use crate::gui::state::AppState;
use crate::i18n::{t, t_with_args, L10nKey};

use eframe::egui;
use egui_phosphor::regular as icon;

use super::drive_section::{show_confirmation_summary, show_safety_warnings};
use super::widgets::{file_picker, show_confirmation_input};
use crate::gui::{icon_button, icon_rich, section_heading, OperationMode, GAP_SMALL, GAP_TINY};

pub(super) fn show_operation_section(
    ui: &mut egui::Ui,
    state: &mut AppState,
    dialog: &impl FileDialog,
) {
    section_heading(
        ui,
        icon::DISC,
        t(L10nKey::SectionOperation, state.chrome.resolved_lang),
    );
    let prev = state.operation_mode;
    let lang = state.chrome.resolved_lang;
    let mode_label = |ui: &egui::Ui, mode: OperationMode| {
        let (glyph, key) = match mode {
            OperationMode::Read => (icon::DOWNLOAD_SIMPLE, L10nKey::TabRead),
            OperationMode::Write => (icon::UPLOAD_SIMPLE, L10nKey::TabWrite),
            OperationMode::Recover => (icon::FIRST_AID, L10nKey::TabRecover),
        };
        let rich = icon_rich(ui, glyph, t(key, lang), egui::TextStyle::Body);
        if mode == OperationMode::Recover {
            rich.color(ui.visuals().error_fg_color)
        } else {
            rich
        }
    };
    egui::ComboBox::from_id_salt("operation_mode")
        .selected_text(mode_label(ui, state.operation_mode))
        .width(ui.available_width())
        .show_ui(ui, |ui| {
            for mode in [
                OperationMode::Read,
                OperationMode::Write,
                OperationMode::Recover,
            ] {
                ui.selectable_value(&mut state.operation_mode, mode, mode_label(ui, mode));
            }
        });

    if state.operation_mode != prev {
        ops::on_operation_mode_changed(state, state.operation_mode);
    }

    let write_mode = state.operation_mode == OperationMode::Write;
    if write_mode {
        ui.add_space(GAP_TINY);
        ui.checkbox(
            &mut state.flash.include_boot_loader,
            t(L10nKey::OptionBootloader, state.chrome.resolved_lang),
        );
        ui.checkbox(
            &mut state.flash.encrypted_write,
            t(L10nKey::OptionEncrypted, state.chrome.resolved_lang),
        );
        if crate::command::write_modes_conflict(
            state.flash.encrypted_write,
            state.flash.include_boot_loader,
        ) {
            ui.colored_label(
                ui.visuals().error_fg_color,
                t(L10nKey::WarnCannotCombine, state.chrome.resolved_lang),
            );
        }
        ui.add_space(GAP_TINY);
        ui.checkbox(
            &mut state.flash.dry_run_only,
            t(L10nKey::OptionDryRunOnly, state.chrome.resolved_lang),
        );
    }

    if state.operation_mode != OperationMode::Read {
        ui.add_space(GAP_SMALL);
        show_firmware_selector(ui, state, dialog);
    }

    show_mode_specific_options(ui, state, dialog);
}

fn show_firmware_selector(ui: &mut egui::Ui, state: &mut AppState, dialog: &impl FileDialog) {
    let firmware_img_text = t(L10nKey::SectionFirmwareImage, state.chrome.resolved_lang);

    ui.label(icon_rich(
        ui,
        icon::FLOPPY_DISK,
        &format!("{firmware_img_text}:"),
        egui::TextStyle::Body,
    ));
    let path_before = state.flash.firmware_path.clone();
    let filter = t(L10nKey::DialogFilterFirmware, state.chrome.resolved_lang);
    let files_enabled = ops::system_access(state);
    let _ = file_picker(
        ui,
        &mut state.flash.firmware_path,
        filter,
        &["bin"],
        state.chrome.resolved_lang,
        dialog,
        files_enabled,
    );
    if state.flash.firmware_path != path_before {
        if state.flash.firmware_path.is_empty() {
            state.flash.firmware_data = None;
            state.flash.firmware_picker_items.clear();
        } else {
            let path = state.flash.firmware_path.clone();
            ops::load_firmware(state, &path);
        }
    }

    if state.flash.firmware_picker_items.len() > 1 {
        ui.add_space(GAP_TINY);
        let current_name = std::path::Path::new(&state.flash.firmware_path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        let mut picked: Option<String> = None;
        egui::ComboBox::from_id_salt("firmware_picker")
            .selected_text(&current_name)
            .width(ui.available_width())
            .show_ui(ui, |ui| {
                for (name, path) in &state.flash.firmware_picker_items {
                    if ui
                        .selectable_label(state.flash.firmware_path == *path, name)
                        .clicked()
                    {
                        picked = Some(path.clone());
                    }
                }
            });
        if let Some(path) = picked {
            state.flash.firmware_path = path.clone();
            ops::load_firmware(state, &path);
        }
    }

    if !state.flash.firmware_path.is_empty() && state.flash.firmware_data.is_none() {
        ui.add_space(GAP_TINY);
        ui.colored_label(
            ui.visuals().error_fg_color,
            t(L10nKey::WarnFirmwareLoadFailed, state.chrome.resolved_lang),
        );
    }
}

fn show_mode_specific_options(ui: &mut egui::Ui, state: &mut AppState, dialog: &impl FileDialog) {
    match state.operation_mode {
        OperationMode::Read => {}
        OperationMode::Write => {
            if let Some(drive) = state.selected_drive().cloned() {
                let required = command::required_flash_confirmation(&drive.device);
                ui.add_space(GAP_SMALL);
                show_confirmation_summary(ui, state, &drive);
                show_safety_warnings(ui, state, &drive);
                show_confirmation_input(ui, state, &required);
            }
        }
        OperationMode::Recover => {
            ui.add_space(GAP_SMALL);
            ui.horizontal(|ui| {
                ui.label(icon_rich(
                    ui,
                    icon::KEY,
                    t(L10nKey::LabelToken, state.chrome.resolved_lang),
                    egui::TextStyle::Body,
                ));
                let available_width = ui.available_width() - 40.0;
                ui.add(
                    egui::TextEdit::singleline(&mut state.flash.recovery_token)
                        .font(egui::TextStyle::Monospace)
                        .desired_width(available_width),
                );
                let token_color = if state.flash.recovery_token.len() == 16 {
                    ui.visuals().hyperlink_color
                } else {
                    ui.visuals().weak_text_color()
                };
                ui.label(
                    egui::RichText::new(t_with_args(
                        L10nKey::LabelTokenLength,
                        state.chrome.resolved_lang,
                        &[("current", &state.flash.recovery_token.len().to_string())],
                    ))
                    .small()
                    .monospace()
                    .color(token_color),
                );
            });

            ui.add_space(GAP_TINY);
            ui.label(t(L10nKey::LabelWrongFw, state.chrome.resolved_lang));
            let filter = t(L10nKey::DialogFilterFirmware, state.chrome.resolved_lang);
            let files_enabled = ops::system_access(state);
            if file_picker(
                ui,
                &mut state.flash.wrong_firmware_path,
                filter,
                &["bin"],
                state.chrome.resolved_lang,
                dialog,
                files_enabled,
            ) && !state.flash.wrong_firmware_path.is_empty()
            {
                ops::extract_recovery_token_from_wrong_firmware(state);
            }
            ui.add_space(GAP_SMALL);
            if ui
                .add_enabled(
                    files_enabled,
                    icon_button(
                        ui,
                        icon::EXPORT,
                        t(L10nKey::BtnExtract, state.chrome.resolved_lang),
                    ),
                )
                .clicked()
            {
                ops::extract_recovery_token_from_wrong_firmware(state);
            }

            if let Some(drive) = state.selected_drive().cloned() {
                let required = command::required_flash_confirmation(&drive.device);
                ui.add_space(GAP_SMALL);
                show_confirmation_summary(ui, state, &drive);
                show_safety_warnings(ui, state, &drive);
                show_confirmation_input(ui, state, &required);
            }
        }
    }
}
