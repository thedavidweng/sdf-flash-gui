use crate::gui::file_dialog::NativeDialog;
use crate::gui::ops;
use crate::gui::state::AppState;
use crate::gui::workers::WorkerMsg;
use crate::i18n::{t, t_with_args, L10nKey};
use crate::process;

use eframe::egui;
use egui_phosphor::regular as icon;
use std::sync::mpsc;

use super::widgets::shortcut_hint;
use crate::gui::{icon_button, icon_rich, section_heading, OperationMode, GAP_SMALL, GAP_TINY};

pub(super) fn show_status_controls(
    ui: &mut egui::Ui,
    state: &mut AppState,
    worker_tx: &mpsc::Sender<WorkerMsg>,
    runner: &std::sync::Arc<dyn process::ProcessRunner>,
) {
    section_heading(ui, t(L10nKey::SectionStatus, state.chrome.resolved_lang));
    ui.add_space(GAP_TINY);
    if state.runtime.busy {
        if matches!(
            state.operation_mode,
            OperationMode::Write | OperationMode::Recover
        ) {
            ui.label(
                egui::RichText::new(t(L10nKey::HintFlashNoCancel, state.chrome.resolved_lang))
                    .small()
                    .color(ui.visuals().warn_fg_color),
            );
            ui.add_space(GAP_TINY);
        }
        let status = state.runtime.status_widget_text();
        if state.runtime.progress_indeterminate && state.runtime.progress <= 0.0 {
            ui.add(egui::ProgressBar::new(0.0).animate(true).text(status));
        } else {
            ui.add(
                egui::ProgressBar::new(state.runtime.progress / 100.0)
                    .show_percentage()
                    .text(status),
            );
        }
    } else {
        let _ = ui.allocate_space(egui::vec2(
            ui.available_width(),
            ui.spacing().interact_size.y,
        ));
    }

    ui.add_space(GAP_SMALL);
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if state.runtime.busy && state.runtime.active_operation.is_some() {
                let stop_label = t(L10nKey::BtnStop, state.chrome.resolved_lang);
                let stop_text = t(L10nKey::TooltipStop, state.chrome.resolved_lang);
                let resp = ui
                    .add(icon_button(ui, icon::STOP, stop_label))
                    .on_hover_text(stop_text);
                resp.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Button, true, stop_label)
                });
                if resp.clicked() {
                    ops::request_stop(state);
                }
            } else {
                let start_disabled_reason = ops::start_disabled_reason(state);
                let start_enabled = start_disabled_reason.is_empty();
                let start_label = t(L10nKey::BtnStart, state.chrome.resolved_lang);
                let start_text = t(L10nKey::TooltipStartEnabled, state.chrome.resolved_lang);
                let start_hint = shortcut_hint(
                    state,
                    start_text,
                    "Enter / ⌘Enter",
                    "Enter / Ctrl+Enter",
                    None,
                );
                let hover = if start_enabled {
                    start_hint
                } else {
                    egui::WidgetText::from(start_disabled_reason)
                };

                ui.add_enabled_ui(start_enabled, |ui| {
                    let resp = ui.add(icon_button(ui, icon::PLAY, start_label));
                    let resp = if start_enabled {
                        resp.on_hover_text(hover.clone())
                    } else {
                        resp.on_disabled_hover_text(hover)
                    };
                    resp.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::WidgetType::Button,
                            start_enabled,
                            start_label,
                        )
                    });
                    if resp.clicked() {
                        ops::execute_start(state, worker_tx, &NativeDialog, runner);
                    }
                });
            }
        });
    });
}

pub(super) fn show_drive_count_footer(ui: &mut egui::Ui, state: &AppState) {
    let drive_count = state.drive.drives.len();
    if drive_count > 0 {
        let status_text = if drive_count == 1 {
            t(L10nKey::StatusOneDriveFound, state.chrome.resolved_lang).to_string()
        } else {
            t_with_args(
                L10nKey::StatusDrivesFound,
                state.chrome.resolved_lang,
                &[("count", &drive_count.to_string())],
            )
        };
        ui.label(
            icon_rich(ui, icon::HARD_DRIVES, &status_text, egui::TextStyle::Body)
                .small()
                .weak(),
        );
    }
}

pub(super) fn show_log_panel(ui: &mut egui::Ui, state: &AppState, log_height: f32) {
    let mono_size = ui
        .style()
        .text_styles
        .get(&egui::TextStyle::Monospace)
        .map(|f| f.size)
        .unwrap_or(12.0);
    let row_height = mono_size + 2.0;
    let frame_pad = 6.0_f32;
    let inner_height = (log_height - frame_pad * 2.0).max(row_height);

    let fill = ui.visuals().widgets.inactive.weak_bg_fill;
    let frame = egui::Frame::new()
        .fill(fill)
        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
        .corner_radius(ui.visuals().widgets.noninteractive.corner_radius)
        .inner_margin(egui::Margin::same(frame_pad as i8));

    frame.show(ui, |ui| {
        let text_color = ui.visuals().widgets.inactive.text_color();
        if state.runtime.log_text.is_empty() {
            egui::ScrollArea::vertical()
                .stick_to_bottom(true)
                .max_height(inner_height)
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.set_min_height(inner_height);
                    ui.label(
                        egui::RichText::new(t(L10nKey::LogReady, state.chrome.resolved_lang))
                            .monospace()
                            .size(mono_size)
                            .color(text_color),
                    );
                });
            return;
        }

        let num_rows = state.runtime.log_line_count();
        egui::ScrollArea::vertical()
            .stick_to_bottom(true)
            .max_height(inner_height)
            .show_rows(ui, row_height, num_rows, |ui, row_range| {
                ui.set_min_width(ui.available_width());
                for row in row_range {
                    ui.label(
                        egui::RichText::new(state.runtime.log_line(row).unwrap_or_default())
                            .monospace()
                            .size(mono_size)
                            .color(text_color),
                    );
                }
            });
    });
}
