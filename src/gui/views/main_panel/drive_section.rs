use crate::gui::ops;
use crate::gui::state::AppState;
use crate::i18n::{t, t_with_args, L10nKey, Language};
use crate::warnings::FlashWarning;

use eframe::egui;
use egui_phosphor::regular as icon;

use crate::gui::{button_text_size, combo_label_text, section_heading, GAP_TINY};

pub(super) fn show_drive_section(ui: &mut egui::Ui, state: &mut AppState) {
    section_heading(
        ui,
        icon::HARD_DRIVE,
        t(L10nKey::TitleDriveProperties, state.chrome.resolved_lang),
    );
    ui.add_space(GAP_TINY);
    ui.label(t(L10nKey::LabelDevice, state.chrome.resolved_lang));
    let no_drives_msg = t(L10nKey::StatusNoDrives, state.chrome.resolved_lang);
    let selected_label = state
        .selected_drive()
        .map(ops::drive_label)
        .unwrap_or_else(|| no_drives_msg.to_string());
    let combo_resp = egui::ComboBox::from_id_salt("drive_selector")
        .selected_text(combo_label_text(ui, &selected_label))
        .width(ui.available_width())
        .show_ui(ui, |ui| {
            if state.drive.drives.is_empty() {
                ui.label(combo_label_text(ui, no_drives_msg));
            } else {
                for (i, drive) in state.drive.drives.iter().enumerate() {
                    let label = ops::drive_label(drive);
                    ui.selectable_value(
                        &mut state.drive.selected_drive,
                        Some(i),
                        combo_label_text(ui, &label),
                    );
                }
            }
        });
    if state.drive.drives.is_empty() {
        combo_resp
            .response
            .on_hover_text(t(L10nKey::HelpEmptyDrives, state.chrome.resolved_lang));
    }
    if let Some(d) = state.selected_drive() {
        ui.add_space(GAP_TINY);
        let lang = state.chrome.resolved_lang;
        let na = t(L10nKey::LabelNotAvailable, lang);
        let weak_color = ui.visuals().weak_text_color();
        ui.columns(2, |cols| {
            let prop = |cols: &mut [egui::Ui], label_key: L10nKey, value: &str| {
                cols[0].label(t(label_key, lang));
                if value.is_empty() {
                    cols[1].weak(na);
                } else {
                    cols[1].label(value);
                }
            };

            prop(cols, L10nKey::LabelManufacturer, &d.vendor);
            prop(cols, L10nKey::LabelProduct, &d.product);
            prop(cols, L10nKey::LabelRevision, &d.revision);
            prop(cols, L10nKey::LabelSerial, &d.serial);
            let date = d.firmware_date_display();
            prop(cols, L10nKey::LabelFirmwareDate, &date);

            cols[0].label(t(L10nKey::LabelMt1959Platform, lang));
            status_indicator(
                &mut cols[1],
                lang,
                state.runtime.probing,
                state.drive.drive_probed,
                state.drive.drive_mt1959,
            );

            cols[0].label(t(L10nKey::LabelEncryptedFirmware, lang));
            status_indicator(
                &mut cols[1],
                lang,
                state.runtime.probing,
                state.drive.drive_probed,
                state.drive.drive_encrypted_firmware,
            );

            cols[0].label(t(L10nKey::LabelLibreDrive, lang));
            if state.runtime.probing {
                cols[1].add(egui::Spinner::new());
            } else if !state.drive.drive_probed {
                cols[1].weak("…");
            } else {
                let (text_key, color_ok) = match state.drive.drive_libredrive {
                    crate::drive::LibreDriveStatus::Enabled => (L10nKey::LibreDriveEnabled, true),
                    crate::drive::LibreDriveStatus::PossibleNotEnabled => {
                        (L10nKey::LibreDrivePossible, true)
                    }
                    crate::drive::LibreDriveStatus::NotAvailable => {
                        (L10nKey::LibreDriveNotAvailable, false)
                    }
                    crate::drive::LibreDriveStatus::Unknown => (L10nKey::LibreDriveUnknown, false),
                };
                let color = if color_ok {
                    cols[1].visuals().hyperlink_color
                } else {
                    weak_color
                };
                cols[1].colored_label(color, t(text_key, lang));
            }

            cols[0].label(t(L10nKey::LabelSdfVersion, lang));
            if state.runtime.probing {
                cols[1].add(egui::Spinner::new());
            } else if !state.drive.drive_probed {
                cols[1].weak("…");
            } else if let Some(v) = &state.drive.drive_sdf_version {
                cols[1].label(v);
            } else {
                cols[1].weak("—");
            }
        });
    }
}

pub(super) fn status_indicator(
    ui: &mut egui::Ui,
    lang: Language,
    probing: bool,
    probed: bool,
    ok: bool,
) {
    let size = button_text_size(ui);
    if probing {
        ui.add(egui::Spinner::new());
    } else if !probed {
        ui.weak("…");
    } else if ok {
        let label = t(L10nKey::StatusYes, lang);
        ui.colored_label(
            ui.visuals().hyperlink_color,
            egui::RichText::new(format!("{} {label}", icon::CHECK_CIRCLE)).size(size),
        );
    } else {
        let label = t(L10nKey::StatusNo, lang);
        ui.colored_label(
            ui.visuals().error_fg_color,
            egui::RichText::new(format!("{} {label}", icon::X_CIRCLE)).size(size),
        );
    }
}

pub(super) fn show_confirmation_summary(
    ui: &mut egui::Ui,
    state: &AppState,
    drive: &crate::drive::Drive,
) {
    let lang = state.chrome.resolved_lang;
    ui.label(
        egui::RichText::new(t(L10nKey::LabelFlashSummaryTitle, lang))
            .strong()
            .color(ui.visuals().warn_fg_color),
    );
    ui.add_space(GAP_TINY);
    let label = ops::drive_label(drive);
    ui.label(t_with_args(
        L10nKey::LabelFlashSummaryDrive,
        lang,
        &[("label", &label), ("device", &drive.device)],
    ));
    ui.label(t_with_args(
        L10nKey::LabelFlashSummaryFirmware,
        lang,
        &[
            ("file", &ops::firmware_basename(state)),
            ("hash", &ops::firmware_sha_prefix(state)),
        ],
    ));
    ui.label(t_with_args(
        L10nKey::LabelFlashSummaryMode,
        lang,
        &[("mode", &ops::flash_mode_label(state))],
    ));
}

pub(super) fn show_safety_warnings(
    ui: &mut egui::Ui,
    state: &mut AppState,
    drive: &crate::drive::Drive,
) {
    let lang = state.chrome.resolved_lang;

    for warning in crate::warnings::flash_warnings(
        drive,
        state.flash.firmware_form_factor,
        state.flash.firmware_resolved.as_ref(),
    ) {
        ui.add_space(GAP_TINY);
        match warning {
            FlashWarning::CrossFlash {
                firmware,
                drive: drive_ff,
            } => {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    t_with_args(
                        L10nKey::WarnPlatformMismatch,
                        lang,
                        &[("firmware", firmware.label()), ("drive", drive_ff.label())],
                    ),
                );
                ui.checkbox(
                    &mut state.flash.cross_flash_confirmed,
                    t(L10nKey::WarnCrossFlashConfirm, lang),
                );
            }
            FlashWarning::TwoStepFlash => {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    t(L10nKey::InfoTwoStepFlash, lang),
                );
            }
            FlashWarning::Downgrade { current, target } => {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    t_with_args(
                        L10nKey::WarnFirmwareDowngrade,
                        lang,
                        &[("current", &current), ("target", &target)],
                    ),
                );
            }
            FlashWarning::ModelMismatch {
                firmware,
                drive: drive_model,
            } => {
                ui.colored_label(
                    ui.visuals().weak_text_color(),
                    t_with_args(
                        L10nKey::InfoFirmwareModelMismatch,
                        lang,
                        &[("firmware", &firmware), ("drive", &drive_model)],
                    ),
                );
            }
        }
    }
}
