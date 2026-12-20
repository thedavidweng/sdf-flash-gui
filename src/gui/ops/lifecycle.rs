//! Quit / stop / force-kill AppState transitions.
use crate::gui::state::{AppState, StopDialog};
use crate::i18n::{t, L10nKey};

pub(crate) fn begin_app_shutdown(state: &mut AppState) {
    state.chrome.exiting = true;
    state.chrome.show_settings = false;
    state.chrome.show_about = false;
    state.chrome.show_quit_confirmation = false;
    state.runtime.stop_dialog = StopDialog::None;
    if let Some(control) = state.runtime.probe_control.take() {
        control.request_force_kill();
        control.reap_registered_child();
    }
    state.runtime.probing = false;
}

pub(crate) fn close_child_viewports(ctx: &eframe::egui::Context) {
    use eframe::egui::{ViewportCommand, ViewportId};
    ctx.send_viewport_cmd_to(
        ViewportId::from_hash_of("settings_viewport"),
        ViewportCommand::Close,
    );
    ctx.send_viewport_cmd_to(
        ViewportId::from_hash_of("about_viewport"),
        ViewportCommand::Close,
    );
}

pub(crate) fn prepare_app_exit(ctx: &eframe::egui::Context, state: &mut AppState) {
    if state.chrome.exiting {
        return;
    }
    begin_app_shutdown(state);
    close_child_viewports(ctx);
    ctx.request_repaint();
}

pub fn request_app_quit(ctx: &eframe::egui::Context, state: &mut AppState) {
    if state.runtime.busy {
        state.chrome.show_quit_confirmation = true;
    } else {
        prepare_app_exit(ctx, state);
        ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Close);
    }
}

pub fn on_viewport_close_requested(ctx: &eframe::egui::Context, state: &mut AppState) {
    if state.runtime.busy {
        ctx.send_viewport_cmd(eframe::egui::ViewportCommand::CancelClose);
        state.chrome.show_quit_confirmation = true;
    } else {
        prepare_app_exit(ctx, state);
    }
}

fn force_kill_active_controls(state: &AppState) {
    for control in state
        .runtime
        .probe_control
        .iter()
        .chain(&state.runtime.active_operation)
    {
        control.request_force_kill();
    }
}

/// Force-kill any running backend and close immediately.
///
/// Clears `busy` before requesting close so `on_viewport_close_requested` does not
/// re-issue `CancelClose` while the worker is still winding down.
pub fn confirm_force_quit_exit(ctx: &eframe::egui::Context, state: &mut AppState) {
    force_kill_active_controls(state);
    state.finish_probe();
    state.finish_operation();
    prepare_app_exit(ctx, state);
    ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Close);
}

pub fn request_stop(state: &mut AppState) {
    if !state.runtime.busy {
        return;
    }
    state.runtime.stop_dialog = if state.runtime.waiting_for_backend_stop {
        StopDialog::ConfirmForceKill
    } else {
        StopDialog::ConfirmStop
    };
}

pub fn confirm_graceful_stop(state: &mut AppState) {
    if let Some(control) = &state.runtime.active_operation {
        control.request_graceful_cancel();
        state.set_status_key(L10nKey::StatusCancelling, state.runtime.progress);
    }
    state.runtime.stop_dialog = StopDialog::None;
}

pub fn confirm_force_kill(state: &mut AppState) {
    force_kill_active_controls(state);
    state.log(t(L10nKey::LogOpCancelled, state.chrome.resolved_lang));
    if state.runtime.probe_control.is_some() {
        state.finish_probe_failure();
    }
    if state.runtime.busy {
        state.finish_operation();
        state.set_status_key(L10nKey::StatusOpCancelled, 0.0);
    } else {
        state.runtime.stop_dialog = StopDialog::None;
    }
}

pub fn decline_force_kill(state: &mut AppState) {
    if state.runtime.active_operation.is_some() {
        state.runtime.waiting_for_backend_stop = true;
        state.set_status_key(L10nKey::StatusCancelling, state.runtime.progress);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui::ops::testkit::*;

    #[test]
    fn idle_viewport_close_prepares_exit_without_blocking() {
        let mut state = AppState::new_no_backend();
        state.chrome.show_settings = true;
        state.chrome.show_about = true;

        begin_app_shutdown(&mut state);

        assert!(state.chrome.exiting);
        assert!(!state.chrome.show_settings);
        assert!(!state.chrome.show_about);
        assert!(!state.chrome.show_quit_confirmation);
        assert_eq!(state.runtime.stop_dialog, StopDialog::None);
    }

    #[test]
    fn begin_app_shutdown_force_kills_active_probe() {
        let mut state = AppState::new_no_backend();
        let control = std::sync::Arc::new(crate::process::OperationControl::new());
        state.runtime.probe_control = Some(control.clone());
        begin_app_shutdown(&mut state);
        assert!(control.is_force_kill_requested());
        assert!(state.runtime.probe_control.is_none());
    }

    #[test]
    fn request_app_quit_when_idle_exits() {
        let ctx = eframe::egui::Context::default();
        let mut state = AppState::new_no_backend();
        super::request_app_quit(&ctx, &mut state);
        assert!(state.chrome.exiting);
    }

    #[test]
    fn request_app_quit_when_already_exiting_is_idempotent() {
        let ctx = eframe::egui::Context::default();
        let mut state = AppState::new_no_backend();
        state.chrome.exiting = true;
        super::request_app_quit(&ctx, &mut state);
        assert!(state.chrome.exiting);
        assert!(!state.chrome.show_quit_confirmation);
    }

    #[test]
    fn request_app_quit_when_busy_shows_confirmation() {
        let ctx = eframe::egui::Context::default();
        let mut state = AppState::new_no_backend();
        let _ = state.begin_operation("busy");
        super::request_app_quit(&ctx, &mut state);
        assert!(state.chrome.show_quit_confirmation);
        assert!(!state.chrome.exiting);
    }

    #[test]
    fn on_viewport_close_when_busy_blocks_exit() {
        let ctx = eframe::egui::Context::default();
        let mut state = AppState::new_no_backend();
        let _ = state.begin_operation("busy");
        super::on_viewport_close_requested(&ctx, &mut state);
        assert!(state.chrome.show_quit_confirmation);
        assert!(!state.chrome.exiting);
    }

    #[test]
    fn on_viewport_close_when_idle_exits() {
        let ctx = eframe::egui::Context::default();
        let mut state = AppState::new_no_backend();
        super::on_viewport_close_requested(&ctx, &mut state);
        assert!(state.chrome.exiting);
    }

    #[test]
    fn request_stop_noop_when_idle() {
        let mut state = AppState::new_no_backend();
        super::request_stop(&mut state);
        assert_eq!(state.runtime.stop_dialog, StopDialog::None);
    }

    #[test]
    fn request_stop_sets_confirm_dialog_when_busy() {
        let mut state = AppState::new_no_backend();
        let _ = state.begin_operation("running");
        super::request_stop(&mut state);
        assert_eq!(state.runtime.stop_dialog, StopDialog::ConfirmStop);
    }

    #[test]
    fn request_stop_reopens_force_kill_while_waiting_for_backend() {
        let mut state = AppState::new_no_backend();
        let _ = state.begin_operation("running");
        state.runtime.waiting_for_backend_stop = true;
        state.runtime.stop_dialog = StopDialog::None;
        super::request_stop(&mut state);
        assert_eq!(state.runtime.stop_dialog, StopDialog::ConfirmForceKill);
    }

    #[test]
    fn confirm_graceful_stop_clears_dialog() {
        let mut state = AppState::new_no_backend();
        let _ = state.begin_operation("running");
        state.runtime.stop_dialog = StopDialog::ConfirmStop;
        super::confirm_graceful_stop(&mut state);
        assert_eq!(state.runtime.stop_dialog, StopDialog::None);
    }

    #[test]
    fn confirm_force_kill_clears_busy_state() {
        let mut state = AppState::new_no_backend();
        let _ = state.begin_operation("running");
        state.runtime.stop_dialog = StopDialog::ConfirmForceKill;
        super::confirm_force_kill(&mut state);
        assert_eq!(state.runtime.stop_dialog, StopDialog::None);
        assert!(!state.runtime.busy);
        assert!(state.runtime.active_operation.is_none());
        assert_eq!(state.runtime.progress, 0.0);
    }

    #[test]
    fn confirm_force_kill_reaps_probe_control() {
        let mut state = AppState::new_no_backend();
        let control = std::sync::Arc::new(crate::process::OperationControl::new());
        state.runtime.probe_control = Some(control.clone());
        state.runtime.probing = true;
        state.runtime.stop_dialog = StopDialog::ConfirmForceKill;
        super::confirm_force_kill(&mut state);
        assert_eq!(state.runtime.stop_dialog, StopDialog::None);
        assert!(state.runtime.probe_control.is_none());
        assert!(!state.runtime.probing);
        assert!(control.is_force_kill_requested());
    }

    #[test]
    fn confirm_force_kill_marks_probe_handled_to_block_auto_reprobe() {
        let mut state = AppState::new_no_backend();
        state.drive.drives.push(test_drive());
        state.drive.selected_drive = Some(0);
        state.runtime.probing_drive = Some(0);
        state.runtime.probe_control =
            Some(std::sync::Arc::new(crate::process::OperationControl::new()));
        state.runtime.probing = true;
        state.runtime.stop_dialog = StopDialog::ConfirmForceKill;

        super::confirm_force_kill(&mut state);

        assert_eq!(state.drive.last_probed_drive, Some(0));
        assert!(!state.drive.drive_probed);
        assert!(!state.runtime.probing);
        assert!(state.runtime.probing_drive.is_none());
        assert_eq!(
            state.runtime.status_message,
            t(L10nKey::StatusProbeFailed, state.chrome.resolved_lang)
        );
    }

    #[test]
    fn decline_force_kill_keeps_operation_locked_and_dialog() {
        let mut state = AppState::new_no_backend();
        let control = state.begin_operation("running");
        state.runtime.stop_dialog = StopDialog::ConfirmForceKill;
        super::decline_force_kill(&mut state);
        assert_eq!(state.runtime.stop_dialog, StopDialog::ConfirmForceKill);
        assert!(state.runtime.busy);
        assert!(state.runtime.waiting_for_backend_stop);
        assert_eq!(
            state
                .runtime
                .active_operation
                .as_ref()
                .map(std::sync::Arc::as_ptr),
            Some(std::sync::Arc::as_ptr(&control))
        );
        assert_eq!(
            state.runtime.status_message,
            t(L10nKey::StatusCancelling, state.chrome.resolved_lang)
        );
    }

    #[test]
    fn confirm_force_quit_exit_clears_busy() {
        let mut state = AppState::new_no_backend();
        let _ = state.begin_operation("running");
        let ctx = eframe::egui::Context::default();
        super::confirm_force_quit_exit(&ctx, &mut state);
        assert!(!state.runtime.busy);
        assert!(state.runtime.active_operation.is_none());
        assert!(state.chrome.exiting);
    }

    #[test]
    fn confirm_force_quit_exit_force_kills_active_probe() {
        let ctx = eframe::egui::Context::default();
        let mut state = AppState::new_no_backend();
        let control = std::sync::Arc::new(crate::process::OperationControl::new());
        state.runtime.probe_control = Some(control.clone());
        state.runtime.probing = true;
        super::confirm_force_quit_exit(&ctx, &mut state);
        assert!(control.is_force_kill_requested());
        assert!(state.runtime.probe_control.is_none());
        assert!(!state.runtime.probing);
        assert!(state.chrome.exiting);
    }

    #[test]
    fn confirm_graceful_stop_without_active_operation() {
        let mut state = AppState::new_no_backend();
        state.runtime.stop_dialog = StopDialog::ConfirmStop;
        confirm_graceful_stop(&mut state);
        assert_eq!(state.runtime.stop_dialog, StopDialog::None);
    }

    #[test]
    fn decline_force_kill_without_active_operation() {
        let mut state = AppState::new_no_backend();
        state.runtime.waiting_for_backend_stop = false;
        decline_force_kill(&mut state);
        assert!(!state.runtime.waiting_for_backend_stop);
    }
}
