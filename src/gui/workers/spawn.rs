use crate::command::{self, Command};
use crate::i18n::{log_error, t, t_with_args, L10nKey, Language};
use crate::orchestration::BackendOpError;
use crate::process::{OperationControl, ProcessRunner};

use super::super::state::AppState;
use super::{StreamEvent, WorkerMsg, WorkerResult};

use std::sync::Arc;

use std::sync::mpsc::Sender;
#[cfg(not(target_arch = "wasm32"))]
use std::thread;

pub fn probe_failed(drive_idx: usize, error: String) -> WorkerMsg {
    WorkerMsg::Done(WorkerResult::ProbeComplete {
        drive_idx,
        mt1959: false,
        mt1939: false,
        encrypted_firmware: false,
        libredrive: crate::drive::LibreDriveStatus::Unknown,
        sdf_version: None,
        error: Some(error),
    })
}

pub fn op_failed(status: String) -> WorkerMsg {
    WorkerMsg::Done(WorkerResult::OperationComplete {
        success: false,
        status,
        progress: 0.0,
    })
}

pub fn send_cancelled(tx: &Sender<WorkerMsg>, lang: Language) {
    let _ = tx.send(WorkerMsg::Stream(StreamEvent::Log(
        t(L10nKey::LogOpCancelled, lang).into(),
    )));
    let _ = tx.send(op_failed(t(L10nKey::StatusOpCancelled, lang).into()));
}

/// Map a [`BackendOpError`] to worker messages: force-kill prompt, cancel
/// notice, or an error log plus a failed terminal result.
pub fn send_backend_error(
    tx: &Sender<WorkerMsg>,
    lang: Language,
    err: BackendOpError,
    on_cancelled: impl FnOnce(&Sender<WorkerMsg>, Language),
    on_failed: impl FnOnce(&Sender<WorkerMsg>, Language, String),
) {
    match err {
        BackendOpError::NeedsForceKill => {
            let _ = tx.send(WorkerMsg::Done(WorkerResult::StopNeedsForceKill));
        }
        BackendOpError::Cancelled => on_cancelled(tx, lang),
        BackendOpError::Failed(e) => on_failed(tx, lang, e),
    }
}

/// Operation-style failure mapping for [`send_backend_error`]: localized error
/// log plus a failed [`WorkerResult::OperationComplete`].
pub fn send_op_failure(tx: &Sender<WorkerMsg>, lang: Language, e: String, failed_status: L10nKey) {
    let _ = tx.send(WorkerMsg::Stream(StreamEvent::Log(log_error(lang, &e))));
    let _ = tx.send(op_failed(t(failed_status, lang).into()));
}

fn send_operation_backend_error(
    tx: &Sender<WorkerMsg>,
    lang: Language,
    err: BackendOpError,
    failed_status: L10nKey,
) {
    send_backend_error(tx, lang, err, send_cancelled, |tx, lang, e| {
        send_op_failure(tx, lang, e, failed_status)
    });
}

/// Runs a worker job off the UI thread; wasm32 has no threads, so jobs run inline (ADR 0011).
pub fn run_job(job: impl FnOnce() + Send + 'static) {
    #[cfg(not(target_arch = "wasm32"))]
    thread::spawn(job);
    #[cfg(target_arch = "wasm32")]
    job();
}

pub fn spawn_probe(
    tx: &Sender<WorkerMsg>,
    state: &mut AppState,
    drive_idx: usize,
    runner: &std::sync::Arc<dyn ProcessRunner>,
) {
    let Some(drive) = state.drive.drives.get(drive_idx) else {
        return;
    };
    if state.config.tool_path.is_empty() {
        let _ = tx.send(probe_failed(
            drive_idx,
            t(L10nKey::ReasonNoBackend, state.chrome.resolved_lang).into(),
        ));
        return;
    }

    let tx = tx.clone();
    let tool_path = state.config.tool_path.clone();
    let backend = state.config.backend;
    let device = drive.device.clone();
    let runner = runner.clone();
    let lang = state.chrome.resolved_lang;

    let _ = tx.send(WorkerMsg::Stream(StreamEvent::Status {
        message: t(L10nKey::StatusProbing, lang).into(),
        progress: 0.0,
    }));

    let control = Arc::new(OperationControl::new());
    state.runtime.probe_control = Some(control.clone());
    state.runtime.probing_drive = Some(drive_idx);
    state.runtime.probing = true;

    run_job(move || {
        let cmd = command::plan_drive_info(backend, &tool_path, &device);
        let _ = tx.send(WorkerMsg::Stream(StreamEvent::Log(format!(
            "> {}",
            command::format_command(&cmd)
        ))));
        match crate::orchestration::probe_drive_with(
            backend,
            &tool_path,
            &device,
            runner.as_ref(),
            Some(control.as_ref()),
        ) {
            Ok(probe) => {
                if !probe.output.is_empty() {
                    let _ = tx.send(WorkerMsg::Stream(StreamEvent::Log(probe.output.clone())));
                }
                let _ = tx.send(WorkerMsg::Done(WorkerResult::ProbeComplete {
                    drive_idx,
                    mt1959: probe.safety.mt1959,
                    mt1939: probe.safety.mt1939,
                    encrypted_firmware: probe.safety.encrypted_firmware,
                    libredrive: probe.safety.libredrive,
                    sdf_version: probe.safety.sdf_version.clone(),
                    error: None,
                }));
            }
            Err(err) => send_backend_error(
                &tx,
                lang,
                err,
                |tx, lang| {
                    let _ = tx.send(probe_failed(
                        drive_idx,
                        t(L10nKey::StatusProbeFailed, lang).into(),
                    ));
                },
                |tx, _lang, e| {
                    let _ = tx.send(WorkerMsg::Stream(StreamEvent::Log(e.clone())));
                    let _ = tx.send(probe_failed(drive_idx, e));
                },
            ),
        }
    });
}

pub fn spawn_streaming_command(
    tx: &Sender<WorkerMsg>,
    cmd: Command,
    initial_status: &str,
    runner: &std::sync::Arc<dyn ProcessRunner>,
    lang: Language,
    control: Arc<OperationControl>,
) {
    let tx = tx.clone();
    let cmd_display = command::format_command(&cmd);
    let program = cmd.program;
    let args = cmd.args;
    let initial_status = initial_status.to_string();
    let runner = runner.clone();

    let _ = tx.send(WorkerMsg::Stream(StreamEvent::Status {
        message: initial_status,
        progress: 0.0,
    }));
    let _ = tx.send(WorkerMsg::Stream(StreamEvent::Log(format!(
        "> {cmd_display}"
    ))));

    run_job(move || {
        let cmd = Command { program, args };
        let result = crate::orchestration::run_streaming_with(
            &cmd,
            runner.as_ref(),
            &|line| {
                let _ = tx.send(WorkerMsg::Stream(StreamEvent::Log(line.to_string())));
                if let Some(p) = crate::orchestration::parse_progress_percent(line) {
                    let _ = tx.send(WorkerMsg::Stream(StreamEvent::Progress(p)));
                }
            },
            Some(control.as_ref()),
        );

        match result {
            Ok(out) => {
                let success = out.success();
                let _ = tx.send(WorkerMsg::Done(WorkerResult::OperationComplete {
                    success,
                    status: if success {
                        t(L10nKey::StatusOpFinished, lang).into()
                    } else {
                        t(L10nKey::StatusOpFailed, lang).into()
                    },
                    progress: if success { 100.0 } else { 0.0 },
                }));
            }
            Err(err) => send_operation_backend_error(&tx, lang, err, L10nKey::StatusOpFailed),
        }
    });
}

pub fn spawn_list_drives(
    tx: &Sender<WorkerMsg>,
    state: &mut AppState,
    runner: &std::sync::Arc<dyn ProcessRunner>,
    verbose: bool,
) {
    let cmd = command::plan_drive_list(state.config.backend, &state.config.tool_path);
    let lang = state.chrome.resolved_lang;
    let control = state.begin_operation(t(L10nKey::StatusListingDrives, lang));
    let cmd_display = command::format_command(&cmd);
    if verbose {
        state.log(&format!("> {cmd_display}"));
    }

    let tx = tx.clone();
    let backend = state.config.backend;
    let tool_path = state.config.tool_path.clone();
    let runner = runner.clone();
    run_job(move || {
        match crate::orchestration::run_list_backend_with(
            backend,
            &tool_path,
            runner.as_ref(),
            Some(control.as_ref()),
        ) {
            Ok(out) => {
                let drives = crate::drive::parse_drive_list(&out.stdout);
                if verbose {
                    let combined = out.combined();
                    if !combined.is_empty() {
                        let _ = tx.send(WorkerMsg::Stream(StreamEvent::Log(combined)));
                    }
                    let log_key = if drives.len() == 1 {
                        L10nKey::LogParsedOneDriveFromOutput
                    } else {
                        L10nKey::LogParsedDrivesFromOutput
                    };
                    let _ = tx.send(WorkerMsg::Stream(StreamEvent::Log(t_with_args(
                        log_key,
                        lang,
                        &[("count", &drives.len().to_string())],
                    ))));
                }
                let _ = tx.send(WorkerMsg::Done(WorkerResult::DrivesListed {
                    drives,
                    verbose,
                }));
            }
            Err(err) => {
                if !verbose && matches!(err, BackendOpError::Failed(_)) {
                    let _ = tx.send(WorkerMsg::Stream(StreamEvent::Log(format!(
                        "> {cmd_display}"
                    ))));
                }
                send_operation_backend_error(&tx, lang, err, L10nKey::StatusDriveListFailed);
            }
        }
    });
}
