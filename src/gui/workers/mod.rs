use crate::drive::Drive;
use crate::i18n::{t, t_with_args, L10nKey};

use super::state::AppState;

mod poll;
mod spawn;
#[cfg(test)]
mod tests;

pub use poll::poll_worker;
pub use spawn::{spawn_list_drives, spawn_probe, spawn_streaming_command};

#[derive(Debug)]
pub enum WorkerMsg {
    Stream(StreamEvent),
    Done(WorkerResult),
}

/// Incremental events streamed during an operation (log lines, progress, status).
/// These never produce user-attention notifications — only terminal results do.
#[derive(Debug)]
pub enum StreamEvent {
    Log(String),
    Progress(f32),
    Status { message: String, progress: f32 },
}

/// Terminal result of a worker operation. Exactly one per spawned task.
/// These are the only messages that can produce user-attention notifications.
#[derive(Debug)]
pub enum WorkerResult {
    ProbeComplete {
        drive_idx: usize,
        mt1959: bool,
        mt1939: bool,
        encrypted_firmware: bool,
        libredrive: crate::drive::LibreDriveStatus,
        sdf_version: Option<String>,
        error: Option<String>,
    },
    OperationComplete {
        success: bool,
        status: String,
        progress: f32,
    },
    DrivesListed {
        drives: Vec<Drive>,
        verbose: bool,
    },
    StopNeedsForceKill,
}

/// Whether the user should be notified after processing messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Attention {
    Informational,
    Critical,
}

/// Process a single worker message against app state.
/// Returns an optional attention request (for viewport notification).
fn handle_worker_msg(msg: WorkerMsg, state: &mut AppState) -> Option<Attention> {
    match msg {
        WorkerMsg::Stream(event) => {
            handle_stream(event, state);
            None
        }
        WorkerMsg::Done(result) => handle_result(result, state),
    }
}

fn handle_stream(event: StreamEvent, state: &mut AppState) {
    match event {
        StreamEvent::Log(line) => state.log(&line),
        StreamEvent::Progress(p) => {
            state.runtime.progress_indeterminate = false;
            state.runtime.progress = p;
        }
        StreamEvent::Status { message, progress } => {
            state.runtime.status_message = message;
            state.runtime.progress = progress.clamp(0.0, 100.0);
        }
    }
}

fn handle_result(result: WorkerResult, state: &mut AppState) -> Option<Attention> {
    match result {
        WorkerResult::ProbeComplete {
            drive_idx,
            mt1959,
            mt1939,
            encrypted_firmware,
            libredrive,
            sdf_version,
            error,
        } => {
            let success = error.is_none();
            if state.drive.selected_drive == Some(drive_idx) {
                state.drive.drive_mt1959 = mt1959;
                state.drive.drive_mt1939 = mt1939;
                state.drive.drive_encrypted_firmware = encrypted_firmware;
                state.drive.drive_libredrive = libredrive;
                state.drive.drive_sdf_version = sdf_version;
                if success {
                    state.recompute_encrypted_write();
                }
            }
            state.record_probe_outcome(drive_idx, success);
            state.finish_probe();
            if let Some(err) = error {
                state.log(&err);
                state.set_status_key(L10nKey::StatusProbeFailed, 0.0);
            } else {
                state.log(&t_with_args(
                    L10nKey::LogProbeResult,
                    state.chrome.resolved_lang,
                    &[
                        ("mt1959", &mt1959.to_string()),
                        ("encrypted", &encrypted_firmware.to_string()),
                    ],
                ));
                state.set_status_key(L10nKey::StatusReady, 0.0);
            }
            None
        }
        WorkerResult::OperationComplete {
            success,
            status,
            progress,
        } => {
            let risky_op = matches!(
                state.operation_mode,
                super::OperationMode::Write | super::OperationMode::Recover
            );
            let is_success = success && progress >= 100.0;
            if !is_success && risky_op {
                state.chrome.show_flash_failure_dialog = true;
            }
            state.finish_operation();
            state.set_status(status, progress);
            if is_success {
                state.log(t(L10nKey::StatusOpSuccess, state.chrome.resolved_lang));
            }
            Some(if is_success {
                Attention::Informational
            } else {
                Attention::Critical
            })
        }
        WorkerResult::DrivesListed { drives, verbose } => {
            let count = drives.len();
            state.apply_drive_list(drives);
            state.finish_operation();
            if verbose {
                let lang = state.chrome.resolved_lang;
                state.log(&t_with_args(
                    L10nKey::StatusDrivesFound,
                    lang,
                    &[("count", &count.to_string())],
                ));
            }
            None
        }
        WorkerResult::StopNeedsForceKill => {
            state.runtime.stop_dialog = super::state::StopDialog::ConfirmForceKill;
            None
        }
    }
}

fn flush_pending_log(state: &mut AppState, pending_log: &mut Option<String>) {
    if let Some(log) = pending_log.take() {
        state.log(&log);
    }
}

/// Drain the worker channel and apply each message to app state.
/// Returns (needs_repaint, attention_request).
pub fn drain_worker_messages(
    state: &mut AppState,
    worker_rx: &std::sync::mpsc::Receiver<WorkerMsg>,
) -> (bool, Option<Attention>) {
    let mut repaint = false;
    let mut attention = None;
    let mut pending_progress = None;
    let mut pending_log: Option<String> = None;
    let mut drop_leading_empty_logs = state.runtime.log_text.is_empty();
    while let Ok(msg) = worker_rx.try_recv() {
        repaint = true;
        match msg {
            WorkerMsg::Stream(StreamEvent::Progress(progress)) => {
                pending_progress = Some(progress);
            }
            WorkerMsg::Stream(StreamEvent::Log(line)) => {
                if drop_leading_empty_logs && pending_log.is_none() && line.is_empty() {
                    continue;
                }
                if !line.is_empty() {
                    drop_leading_empty_logs = false;
                }
                if let Some(log) = pending_log.as_mut() {
                    log.push('\n');
                    log.push_str(&line);
                } else {
                    pending_log = Some(line);
                }
            }
            WorkerMsg::Stream(StreamEvent::Status { message, progress }) => {
                flush_pending_log(state, &mut pending_log);
                if let Some(latest) = pending_progress.take() {
                    handle_stream(StreamEvent::Progress(latest), state);
                }
                handle_stream(StreamEvent::Status { message, progress }, state);
            }
            WorkerMsg::Done(result) => {
                flush_pending_log(state, &mut pending_log);
                if let Some(latest) = pending_progress.take() {
                    handle_stream(StreamEvent::Progress(latest), state);
                }
                if let Some(at) = handle_worker_msg(WorkerMsg::Done(result), state) {
                    attention = Some(at);
                }
            }
        }
    }
    flush_pending_log(state, &mut pending_log);
    if let Some(latest) = pending_progress {
        handle_stream(StreamEvent::Progress(latest), state);
    }
    (repaint, attention)
}
