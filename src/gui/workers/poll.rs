use crate::i18n::{t, L10nKey};

use super::super::state::AppState;
use super::{drain_worker_messages, Attention, WorkerMsg};

use eframe::egui;

/// Drain the worker channel, apply messages, and optionally trigger egui side effects.
pub fn poll_waiting_backend_stop(state: &mut AppState) -> bool {
    if !state.runtime.waiting_for_backend_stop {
        return false;
    }
    let still_running = state
        .runtime
        .active_operation
        .as_ref()
        .is_some_and(|control| control.is_child_running());
    if still_running {
        return false;
    }
    state.log(t(L10nKey::LogOpCancelled, state.chrome.resolved_lang));
    state.finish_operation();
    state.set_status_key(L10nKey::StatusOpCancelled, 0.0);
    true
}

pub fn poll_probe_backend_stop(state: &mut AppState) -> bool {
    if state.runtime.busy || state.runtime.probe_control.is_none() {
        return false;
    }
    let still_running = state
        .runtime
        .probe_control
        .as_ref()
        .is_some_and(|control| control.is_child_running());
    if still_running {
        return false;
    }
    state.finish_probe_failure();
    true
}

pub fn poll_worker(
    state: &mut AppState,
    worker_rx: &std::sync::mpsc::Receiver<WorkerMsg>,
    ctx: Option<&egui::Context>,
) {
    let waiting_repaint = poll_waiting_backend_stop(state) || poll_probe_backend_stop(state);
    let (repaint, attention) = drain_worker_messages(state, worker_rx);
    let repaint = repaint || waiting_repaint;
    let Some(ctx) = ctx else {
        return;
    };
    if let Some(at) = attention {
        let egui_at = match at {
            Attention::Informational => egui::UserAttentionType::Informational,
            Attention::Critical => egui::UserAttentionType::Critical,
        };
        ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(egui_at));
    }
    if !repaint {
        return;
    }
    ctx.request_repaint();
}
