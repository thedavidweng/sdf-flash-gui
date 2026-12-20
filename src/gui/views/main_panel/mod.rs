use crate::branding::MAKEMKV_DOWNLOAD_URL;
use crate::gui::file_dialog::NativeDialog;
use crate::gui::ops;
use crate::gui::state::{AppState, ThemeChoice};
use crate::gui::workers::{spawn_list_drives, WorkerMsg};
use crate::i18n::{t, L10nKey};
use crate::process;

use eframe::egui;
use egui_phosphor::regular as icon;
use std::sync::mpsc;

use super::super::{button_text_size, icon_rich, GAP_MEDIUM, GAP_SMALL};

mod drive_section;
mod firmware_section;
mod log_panel;
mod widgets;

pub(crate) use widgets::file_picker;
use widgets::{shortcut_hint, tooltip_button};

pub fn show_main_ui(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    state: &mut AppState,
    worker_tx: &mpsc::Sender<WorkerMsg>,
    runner: &std::sync::Arc<dyn process::ProcessRunner>,
) {
    let backend_ok = ops::backend_configured(state);
    let now = ctx.input(|i| i.time);
    let reduced_motion = ctx.global_style().animation_time <= f32::EPSILON;
    let settings_nudge = ops::settings_nudge_active(state.chrome.settings_nudge_until, now);
    let settings_highlight =
        ops::settings_nudge_highlight(state.chrome.settings_nudge_until, now, reduced_motion);
    if settings_nudge {
        if reduced_motion {
            let remaining = state
                .chrome
                .settings_nudge_until
                .map(|until| (until - now).max(0.0))
                .unwrap_or(0.0);
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(remaining));
        } else {
            ctx.request_repaint();
        }
    } else if state.chrome.settings_nudge_until.is_some() {
        state.chrome.settings_nudge_until = None;
    }

    let mut get_makemkv_link_rect = egui::Rect::NOTHING;
    let settings_btn_rect = show_toolbar(
        ui,
        ctx,
        state,
        worker_tx,
        runner,
        backend_ok,
        settings_highlight,
    );

    if !backend_ok {
        ui.add_space(GAP_SMALL);
        ui.horizontal(|ui| {
            ui.colored_label(
                ui.visuals().error_fg_color,
                icon_rich(
                    ui,
                    icon::WARNING,
                    t(L10nKey::BannerNoBackend, state.chrome.resolved_lang),
                    egui::TextStyle::Body,
                ),
            );
            let link_resp = ui.hyperlink_to(
                t(L10nKey::LinkGetMakeMkv, state.chrome.resolved_lang),
                MAKEMKV_DOWNLOAD_URL,
            );
            get_makemkv_link_rect = link_resp.rect;
        });
    }

    let controls_enabled = backend_ok && !state.runtime.busy && !state.runtime.probing;

    ui.add_enabled_ui(controls_enabled, |ui| {
        drive_section::show_drive_section(ui, state);

        ui.add_space(GAP_MEDIUM);

        firmware_section::show_operation_section(ui, state, &NativeDialog);
    });

    ui.add_space(GAP_MEDIUM);

    log_panel::show_status_controls(ui, state, worker_tx, runner);

    ui.add_space(GAP_MEDIUM);
    let log_height = ui.available_height() - 20.0;
    let log_height = log_height.max(40.0);
    log_panel::show_log_panel(ui, state, log_height);

    log_panel::show_drive_count_footer(ui, state);

    if !backend_ok && ctx.input(|i| i.pointer.primary_clicked()) {
        if let Some(pos) = ctx.pointer_interact_pos() {
            let on_settings = settings_btn_rect.contains(pos);
            let on_get_makemkv = get_makemkv_link_rect.contains(pos);
            if ops::click_should_nudge_settings(backend_ok, on_settings || on_get_makemkv) {
                state.chrome.settings_nudge_until = Some(now + ops::SETTINGS_NUDGE_SECONDS);
            }
        }
    }
}

fn show_toolbar(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    state: &mut AppState,
    worker_tx: &mpsc::Sender<WorkerMsg>,
    runner: &std::sync::Arc<dyn process::ProcessRunner>,
    backend_ok: bool,
    settings_highlight: f32,
) -> egui::Rect {
    let mut settings_btn_rect = egui::Rect::NOTHING;

    let lang = state.chrome.resolved_lang;
    let refresh_text = t(L10nKey::TooltipRefresh, lang);
    let refresh_extra = state
        .drive
        .drives
        .is_empty()
        .then(|| t(L10nKey::HelpEmptyDrives, lang));
    let refresh_hint = shortcut_hint(state, refresh_text, "⌘R", "Ctrl+R", refresh_extra);
    let settings_text = t(L10nKey::TooltipSettings, lang);
    let settings_hint = shortcut_hint(state, settings_text, "⌘,", "Ctrl+,", None);
    let about_text = t(L10nKey::TooltipAbout, lang);
    let about_hint = shortcut_hint(state, about_text, "⌘I", "Ctrl+I", None);
    let quit_text = t(L10nKey::MenuQuit, lang);
    let quit_hint = shortcut_hint(state, quit_text, "⌘Q", "Alt+F4", None);

    ui.horizontal(|ui| {
        let refresh_resp = tooltip_button(
            ui,
            super::super::toolbar_icon_button(ui, icon::ARROW_CLOCKWISE),
            backend_ok && !state.runtime.busy && !state.runtime.probing,
            refresh_text,
            refresh_hint,
        );
        if refresh_resp.clicked() {
            spawn_list_drives(worker_tx, state, runner, true);
        }
        let mut settings_btn = super::super::toolbar_icon_button(ui, icon::GEAR);
        if settings_highlight > 0.0 {
            let accent = ui.visuals().selection.bg_fill;
            let alpha = (settings_highlight * 180.0).clamp(0.0, 180.0) as u8;
            settings_btn = settings_btn.fill(egui::Color32::from_rgba_unmultiplied(
                accent.r(),
                accent.g(),
                accent.b(),
                alpha,
            ));
        }
        let settings_resp = tooltip_button(ui, settings_btn, true, settings_text, settings_hint);
        settings_btn_rect = settings_resp.rect;
        if settings_highlight > 0.05 {
            let accent = ui.visuals().selection.bg_fill;
            let glow_alpha = (settings_highlight * 220.0).clamp(0.0, 220.0) as u8;
            ui.painter().rect_stroke(
                settings_resp.rect,
                ui.visuals().widgets.inactive.corner_radius,
                egui::Stroke::new(
                    1.5_f32,
                    egui::Color32::from_rgba_unmultiplied(
                        accent.r(),
                        accent.g(),
                        accent.b(),
                        glow_alpha,
                    ),
                ),
                egui::StrokeKind::Outside,
            );
        }
        if settings_resp.clicked() {
            state.chrome.show_settings = true;
            state.chrome.settings_nudge_until = None;
        }
        let about_resp = tooltip_button(
            ui,
            super::super::toolbar_icon_button(ui, icon::INFO),
            true,
            about_text,
            about_hint,
        );
        if about_resp.clicked() {
            state.chrome.show_about = true;
        }
        let quit_resp = tooltip_button(
            ui,
            super::super::toolbar_icon_button(ui, icon::X),
            ops::system_access(state),
            quit_text,
            quit_hint,
        );
        if quit_resp.clicked() {
            ops::request_app_quit(ctx, state);
        }
        if state.runtime.busy || state.runtime.probing {
            ui.spinner();
        }
        show_theme_picker(ui, ctx, state);
    });

    settings_btn_rect
}

fn show_theme_picker(ui: &mut egui::Ui, ctx: &egui::Context, state: &mut AppState) {
    let theme_width = ui.available_width();
    ui.allocate_ui_with_layout(
        egui::vec2(theme_width, ui.available_height()),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            let lang = state.chrome.resolved_lang;
            let current = state.chrome.theme;
            for (choice, glyph, key, pref) in [
                (
                    ThemeChoice::Light,
                    icon::SUN,
                    L10nKey::ThemeLight,
                    egui::ThemePreference::Light,
                ),
                (
                    ThemeChoice::Dark,
                    icon::MOON,
                    L10nKey::ThemeDark,
                    egui::ThemePreference::Dark,
                ),
                (
                    ThemeChoice::System,
                    icon::DESKTOP,
                    L10nKey::ThemeSystem,
                    egui::ThemePreference::System,
                ),
            ] {
                let label = t(key, lang);
                let resp = ui
                    .selectable_label(
                        current == choice,
                        egui::RichText::new(glyph).size(button_text_size(ui)),
                    )
                    .on_hover_text(label);
                resp.widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::WidgetType::SelectableLabel,
                        true,
                        current == choice,
                        label,
                    )
                });
                if resp.clicked() {
                    state.chrome.theme = choice;
                    ctx.set_theme(pref);
                }
            }
        },
    );
}
