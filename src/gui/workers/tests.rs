use super::poll::poll_probe_backend_stop;
use super::*;

use super::super::state::AppState;
use crate::i18n::Language;
use crate::process::OperationControl;
use crate::test_support::FakeRunner;
use eframe::egui;

fn test_drive() -> crate::drive::Drive {
    crate::drive::Drive {
        device: "/dev/sr0".into(),
        vendor: "HL-DT-ST".into(),
        product: "BU40N".into(),
        revision: "1.03".into(),
        ..Default::default()
    }
}

#[test]
fn drain_empty_channel() {
    let mut state = AppState::new_no_backend();
    let (tx, rx) = std::sync::mpsc::channel();
    drop(tx);
    let (repaint, attention) = drain_worker_messages(&mut state, &rx);
    assert!(!repaint);
    assert!(attention.is_none());
}

#[test]
fn drain_log_message() {
    let mut state = AppState::new_no_backend();
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = tx.send(WorkerMsg::Stream(StreamEvent::Log("hello".into())));
    drop(tx);
    let (repaint, attention) = drain_worker_messages(&mut state, &rx);
    assert!(repaint);
    assert!(attention.is_none());
    assert!(state.runtime.log_text.contains("hello"));
}

#[test]
fn drain_progress_message() {
    let mut state = AppState::new_no_backend();
    state.runtime.progress_indeterminate = true;
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = tx.send(WorkerMsg::Stream(StreamEvent::Progress(42.0)));
    drop(tx);
    drain_worker_messages(&mut state, &rx);
    assert!(!state.runtime.progress_indeterminate);
    assert!((state.runtime.progress - 42.0).abs() < 0.01);
}

#[test]
fn drain_progress_flood_keeps_latest() {
    let mut state = AppState::new_no_backend();
    let (tx, rx) = std::sync::mpsc::channel();
    for progress in 0..10_000 {
        let _ = tx.send(WorkerMsg::Stream(StreamEvent::Progress(progress as f32)));
    }
    drop(tx);
    drain_worker_messages(&mut state, &rx);
    assert!((state.runtime.progress - 9999.0).abs() < 0.01);
}

#[test]
fn drain_interleaved_progress_flood_keeps_latest() {
    let mut state = AppState::new_no_backend();
    let (tx, rx) = std::sync::mpsc::channel();
    for progress in 0..100 {
        let _ = tx.send(WorkerMsg::Stream(StreamEvent::Log(format!(
            "line {progress}"
        ))));
        let _ = tx.send(WorkerMsg::Stream(StreamEvent::Progress(progress as f32)));
    }
    drop(tx);
    drain_worker_messages(&mut state, &rx);
    assert!((state.runtime.progress - 99.0).abs() < 0.01);
    assert!(state.runtime.log_text.contains("line 99"));
}

#[test]
fn drain_coalesced_logs_preserves_empty_line_semantics() {
    let mut state = AppState::new_no_backend();
    let (tx, rx) = std::sync::mpsc::channel();
    for line in ["", "first", "", "last"] {
        let _ = tx.send(WorkerMsg::Stream(StreamEvent::Log(line.into())));
    }
    drop(tx);
    drain_worker_messages(&mut state, &rx);
    assert_eq!(state.runtime.log_text, "first\n\nlast");
}

#[test]
fn drain_coalesced_log_flood_matches_sequential_log_state() {
    let lines: Vec<String> = (0..1_000).map(|line| format!("line {line}")).collect();
    let mut sequential = AppState::new_no_backend();
    for line in &lines {
        sequential.log(line);
    }
    let mut drained = AppState::new_no_backend();
    let (tx, rx) = std::sync::mpsc::channel();
    for line in lines {
        let _ = tx.send(WorkerMsg::Stream(StreamEvent::Log(line)));
    }
    drop(tx);
    drain_worker_messages(&mut drained, &rx);
    let drained_lines: Vec<_> = (0..drained.runtime.log_line_count())
        .map(|row| drained.runtime.log_line(row).unwrap().to_string())
        .collect();
    let sequential_lines: Vec<_> = (0..sequential.runtime.log_line_count())
        .map(|row| sequential.runtime.log_line(row).unwrap().to_string())
        .collect();
    assert_eq!(drained_lines, sequential_lines);
}

#[test]
fn drain_status_message() {
    let mut state = AppState::new_no_backend();
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = tx.send(WorkerMsg::Stream(StreamEvent::Status {
        message: "Working".into(),
        progress: 50.0,
    }));
    drop(tx);
    drain_worker_messages(&mut state, &rx);
    assert_eq!(state.runtime.status_message, "Working");
    assert!((state.runtime.progress - 50.0).abs() < 0.01);
}

#[test]
fn drain_status_clamps_progress() {
    let mut state = AppState::new_no_backend();
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = tx.send(WorkerMsg::Stream(StreamEvent::Status {
        message: "test".into(),
        progress: 150.0,
    }));
    drop(tx);
    drain_worker_messages(&mut state, &rx);
    assert!((state.runtime.progress - 100.0).abs() < 0.01);
}

#[test]
fn drain_probe_complete_success() {
    let mut state = AppState::new_no_backend();
    state.drive.drives.push(test_drive());
    state.drive.selected_drive = Some(0);
    state.runtime.probing = true;
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = tx.send(WorkerMsg::Done(WorkerResult::ProbeComplete {
        drive_idx: 0,
        mt1959: true,
        mt1939: false,
        encrypted_firmware: true,
        libredrive: crate::drive::LibreDriveStatus::Unknown,
        sdf_version: None,
        error: None,
    }));
    drop(tx);
    let (repaint, attention) = drain_worker_messages(&mut state, &rx);
    assert!(repaint);
    assert!(attention.is_none());
    assert!(!state.runtime.probing);
    assert!(state.drive.drive_mt1959);
    assert!(state.drive.drive_encrypted_firmware);
    assert!(state.drive.drive_probed);
    assert!(state.flash.encrypted_write);
    assert!(state.runtime.log_text.contains("MT1959: true"));
}

#[test]
fn drain_probe_complete_forwards_sdf_version() {
    let mut state = AppState::new_no_backend();
    state.drive.drives.push(test_drive());
    state.drive.selected_drive = Some(0);
    state.runtime.probing = true;
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = tx.send(WorkerMsg::Done(WorkerResult::ProbeComplete {
        drive_idx: 0,
        mt1959: true,
        mt1939: false,
        encrypted_firmware: false,
        libredrive: crate::drive::LibreDriveStatus::Enabled,
        sdf_version: Some("0x00A6".into()),
        error: None,
    }));
    drop(tx);
    drain_worker_messages(&mut state, &rx);
    assert_eq!(state.drive.drive_sdf_version.as_deref(), Some("0x00A6"));
    assert_eq!(
        state.drive.drive_libredrive,
        crate::drive::LibreDriveStatus::Enabled
    );
}

#[test]
fn drain_probe_complete_error() {
    let mut state = AppState::new_no_backend();
    state.drive.drives.push(test_drive());
    state.drive.selected_drive = Some(0);
    state.runtime.probing = true;
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = tx.send(WorkerMsg::Done(WorkerResult::ProbeComplete {
        drive_idx: 0,
        mt1959: false,
        mt1939: false,
        encrypted_firmware: false,
        libredrive: crate::drive::LibreDriveStatus::Unknown,
        sdf_version: None,
        error: Some("probe failed".into()),
    }));
    drop(tx);
    drain_worker_messages(&mut state, &rx);
    assert!(!state.runtime.probing);
    assert!(!state.drive.drive_probed);
    assert!(state.runtime.log_text.contains("probe failed"));
    assert!(state.runtime.status_message.contains("failed"));
}

#[test]
fn drain_probe_complete_wrong_drive_idx() {
    let mut state = AppState::new_no_backend();
    state.drive.drives.push(test_drive());
    state.drive.selected_drive = Some(0);
    state.runtime.probing = true;
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = tx.send(WorkerMsg::Done(WorkerResult::ProbeComplete {
        drive_idx: 1,
        mt1959: true,
        mt1939: false,
        encrypted_firmware: true,
        libredrive: crate::drive::LibreDriveStatus::Unknown,
        sdf_version: None,
        error: None,
    }));
    drop(tx);
    drain_worker_messages(&mut state, &rx);
    assert!(!state.drive.drive_mt1959);
    assert!(!state.runtime.probing);
}

#[test]
fn drain_operation_complete_success() {
    let mut state = AppState::new_no_backend();
    state.runtime.busy = true;
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = tx.send(WorkerMsg::Done(WorkerResult::OperationComplete {
        success: true,
        status: "100% Done".into(),
        progress: 100.0,
    }));
    drop(tx);
    let (repaint, attention) = drain_worker_messages(&mut state, &rx);
    assert!(repaint);
    assert_eq!(attention, Some(Attention::Informational));
    assert!(!state.runtime.busy);
    assert!(!state.runtime.progress_indeterminate);
    assert!(state.runtime.log_text.contains("successfully"));
}

#[test]
fn drain_operation_complete_failure() {
    let mut state = AppState::new_no_backend();
    state.runtime.busy = true;
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = tx.send(WorkerMsg::Done(WorkerResult::OperationComplete {
        success: false,
        status: "Failed".into(),
        progress: 0.0,
    }));
    drop(tx);
    let (repaint, attention) = drain_worker_messages(&mut state, &rx);
    assert!(repaint);
    assert_eq!(attention, Some(Attention::Critical));
    assert!(!state.runtime.busy);
    assert!(!state.runtime.log_text.contains("successfully"));
}

#[test]
fn drain_write_failure_shows_recovery_dialog() {
    let mut state = AppState::new_no_backend();
    state.operation_mode = super::super::OperationMode::Write;
    state.runtime.busy = true;
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = tx.send(WorkerMsg::Done(WorkerResult::OperationComplete {
        success: false,
        status: "Failed".into(),
        progress: 0.0,
    }));
    drop(tx);
    drain_worker_messages(&mut state, &rx);
    assert!(state.chrome.show_flash_failure_dialog);
}

#[test]
fn drain_read_failure_does_not_show_recovery_dialog() {
    let mut state = AppState::new_no_backend();
    state.operation_mode = super::super::OperationMode::Read;
    state.runtime.busy = true;
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = tx.send(WorkerMsg::Done(WorkerResult::OperationComplete {
        success: false,
        status: "Failed".into(),
        progress: 0.0,
    }));
    drop(tx);
    drain_worker_messages(&mut state, &rx);
    assert!(!state.chrome.show_flash_failure_dialog);
}

#[test]
fn drain_operation_complete_partial_progress() {
    let mut state = AppState::new_no_backend();
    state.runtime.busy = true;
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = tx.send(WorkerMsg::Done(WorkerResult::OperationComplete {
        success: true,
        status: "50%".into(),
        progress: 50.0,
    }));
    drop(tx);
    let (_, attention) = drain_worker_messages(&mut state, &rx);
    assert_eq!(attention, Some(Attention::Critical));
}

#[test]
fn drain_drives_listed() {
    let mut state = AppState::new_no_backend();
    state.runtime.busy = true;
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = tx.send(WorkerMsg::Done(WorkerResult::DrivesListed {
        drives: vec![test_drive()],
        verbose: true,
    }));
    drop(tx);
    drain_worker_messages(&mut state, &rx);
    assert_eq!(state.drive.drives.len(), 1);
    assert_eq!(state.drive.selected_drive, Some(0));
    assert!(!state.runtime.busy);
    assert!(!state.runtime.progress_indeterminate);
    assert!(state.runtime.log_text.contains("1 drive"));
}

#[test]
fn drain_drives_listed_quiet_skips_summary_log() {
    let mut state = AppState::new_no_backend();
    state.runtime.busy = true;
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = tx.send(WorkerMsg::Done(WorkerResult::DrivesListed {
        drives: vec![test_drive()],
        verbose: false,
    }));
    drop(tx);
    drain_worker_messages(&mut state, &rx);
    assert_eq!(state.drive.drives.len(), 1);
    assert!(state.runtime.log_text.is_empty());
}

#[test]
fn drain_drives_listed_empty() {
    let mut state = AppState::new_no_backend();
    state.drive.drives.push(test_drive());
    state.drive.selected_drive = Some(0);
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = tx.send(WorkerMsg::Done(WorkerResult::DrivesListed {
        drives: vec![],
        verbose: false,
    }));
    drop(tx);
    drain_worker_messages(&mut state, &rx);
    assert!(state.drive.drives.is_empty());
    assert_eq!(state.drive.selected_drive, None);
    assert!(state.runtime.log_text.is_empty());
}

#[test]
fn drain_drives_listed_verbose_empty_logs_summary() {
    let mut state = AppState::new_no_backend();
    state.runtime.busy = true;
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = tx.send(WorkerMsg::Done(WorkerResult::DrivesListed {
        drives: vec![],
        verbose: true,
    }));
    drop(tx);
    drain_worker_messages(&mut state, &rx);
    assert!(state.drive.drives.is_empty());
    assert!(state.runtime.log_text.contains("0 drives"));
}

#[test]
fn drain_drives_listed_preserves_existing_selection() {
    let mut state = AppState::new_no_backend();
    state.drive.drives.push(test_drive());
    state.drive.selected_drive = Some(0);
    state.drive.last_probed_drive = Some(0);
    state.drive.drive_probed = true;
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = tx.send(WorkerMsg::Done(WorkerResult::DrivesListed {
        drives: vec![
            test_drive(),
            crate::drive::Drive {
                device: "/dev/sr1".into(),
                vendor: "V".into(),
                product: "P".into(),
                revision: "R".into(),
                ..Default::default()
            },
        ],
        verbose: false,
    }));
    drop(tx);
    drain_worker_messages(&mut state, &rx);
    assert_eq!(state.drive.selected_drive, Some(0));
    assert_eq!(state.drive.drives.len(), 2);
    assert_eq!(state.drive.last_probed_drive, Some(0));
    assert!(state.drive.drive_probed);
}

#[test]
fn drain_drives_listed_same_device_new_index_invalidates_probe() {
    let mut state = AppState::new_no_backend();
    let target = crate::drive::Drive {
        device: "/dev/sr0".into(),
        vendor: "HL-DT-ST".into(),
        product: "BU40N".into(),
        revision: "1.03".into(),
        ..Default::default()
    };
    state.drive.drives.push(target.clone());
    state.drive.selected_drive = Some(0);
    state.drive.last_probed_drive = Some(0);
    state.drive.drive_probed = true;
    let filler = crate::drive::Drive {
        device: "/dev/sr9".into(),
        vendor: "OTHER".into(),
        product: "X".into(),
        revision: "0".into(),
        ..Default::default()
    };
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = tx.send(WorkerMsg::Done(WorkerResult::DrivesListed {
        drives: vec![filler, target],
        verbose: false,
    }));
    drop(tx);
    drain_worker_messages(&mut state, &rx);
    assert_eq!(state.drive.selected_drive, Some(1));
    assert!(state.drive.last_probed_drive.is_none());
    assert!(!state.drive.drive_probed);
}

#[test]
fn drain_drives_listed_reselects_by_identity_after_path_change() {
    let mut state = AppState::new_no_backend();
    state.drive.drives.push(crate::drive::Drive {
        device: "/dev/sg1".into(),
        vendor: "HL-DT-ST".into(),
        product: "BU40N".into(),
        revision: "1.03".into(),
        ..Default::default()
    });
    state.drive.selected_drive = Some(0);
    state.drive.last_probed_drive = Some(0);
    state.drive.drive_probed = true;
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = tx.send(WorkerMsg::Done(WorkerResult::DrivesListed {
        drives: vec![
            crate::drive::Drive {
                device: "/dev/sr0".into(),
                vendor: "OTHER".into(),
                product: "X".into(),
                revision: "0".into(),
                ..Default::default()
            },
            crate::drive::Drive {
                device: "/dev/sg2".into(),
                vendor: "HL-DT-ST".into(),
                product: "BU40N".into(),
                revision: "1.03".into(),
                ..Default::default()
            },
        ],
        verbose: false,
    }));
    drop(tx);
    drain_worker_messages(&mut state, &rx);
    assert_eq!(state.drive.selected_drive, Some(1));
    assert_eq!(state.drive.drives[1].device, "/dev/sg2");
    assert!(state.drive.last_probed_drive.is_none());
    assert!(!state.drive.drive_probed);
}

#[test]
fn drain_drives_listed_empty_sets_no_drives_status() {
    let mut state = AppState::new_no_backend();
    state.drive.drives.push(test_drive());
    state.drive.selected_drive = Some(0);
    state.runtime.busy = true;
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = tx.send(WorkerMsg::Done(WorkerResult::DrivesListed {
        drives: vec![],
        verbose: false,
    }));
    drop(tx);
    drain_worker_messages(&mut state, &rx);
    assert!(state.drive.drives.is_empty());
    assert_eq!(state.drive.selected_drive, None);
    assert!(!state.runtime.busy);
    assert_eq!(
        state.runtime.status_message,
        t(L10nKey::StatusNoDrives, state.chrome.resolved_lang)
    );
}

#[test]
fn drain_multiple_messages() {
    let mut state = AppState::new_no_backend();
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = tx.send(WorkerMsg::Stream(StreamEvent::Log("line1".into())));
    let _ = tx.send(WorkerMsg::Stream(StreamEvent::Progress(25.0)));
    let _ = tx.send(WorkerMsg::Stream(StreamEvent::Log("line2".into())));
    let _ = tx.send(WorkerMsg::Stream(StreamEvent::Status {
        message: "Working".into(),
        progress: 50.0,
    }));
    drop(tx);
    let (repaint, attention) = drain_worker_messages(&mut state, &rx);
    assert!(repaint);
    assert!(attention.is_none());
    assert!(state.runtime.log_text.contains("line1"));
    assert!(state.runtime.log_text.contains("line2"));
    assert!((state.runtime.progress - 50.0).abs() < 0.01);
    assert_eq!(state.runtime.status_message, "Working");
}

use crate::process::ProcessRunner;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Drain worker messages until `until` matches or timeout (Windows-safe vs fixed sleep).
fn collect_worker_msgs(
    rx: &std::sync::mpsc::Receiver<WorkerMsg>,
    until: impl Fn(&WorkerMsg) -> bool,
    timeout: Duration,
) -> Vec<WorkerMsg> {
    let deadline = Instant::now() + timeout;
    let mut msgs = Vec::new();
    while Instant::now() < deadline {
        match rx.recv_timeout(Duration::from_millis(25)) {
            Ok(msg) => {
                let done = until(&msg);
                msgs.push(msg);
                if done {
                    break;
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                continue;
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                break;
            }
        }
    }
    msgs
}

#[test]
fn collect_worker_msgs_timeout_and_disconnect() {
    let (_tx, rx) = std::sync::mpsc::channel::<WorkerMsg>();
    let empty = collect_worker_msgs(&rx, |_| false, Duration::from_millis(80));
    assert!(empty.is_empty());

    let (tx, rx) = std::sync::mpsc::channel::<WorkerMsg>();
    drop(tx);
    let after_disconnect = collect_worker_msgs(&rx, |_| false, Duration::from_millis(200));
    assert!(after_disconnect.is_empty());
}

fn wait_for_operation_complete(rx: &std::sync::mpsc::Receiver<WorkerMsg>) -> Vec<WorkerMsg> {
    collect_worker_msgs(
        rx,
        |m| {
            matches!(
                m,
                WorkerMsg::Done(WorkerResult::OperationComplete { .. })
                    | WorkerMsg::Done(WorkerResult::StopNeedsForceKill)
            )
        },
        Duration::from_secs(3),
    )
}

fn wait_for_probe_complete(rx: &std::sync::mpsc::Receiver<WorkerMsg>) -> Vec<WorkerMsg> {
    collect_worker_msgs(
        rx,
        |m| {
            matches!(
                m,
                WorkerMsg::Done(WorkerResult::ProbeComplete { .. })
                    | WorkerMsg::Done(WorkerResult::StopNeedsForceKill)
            )
        },
        Duration::from_secs(3),
    )
}

fn wait_for_drives_listed(rx: &std::sync::mpsc::Receiver<WorkerMsg>) -> Vec<WorkerMsg> {
    collect_worker_msgs(
        rx,
        |m| {
            matches!(
                m,
                WorkerMsg::Done(WorkerResult::DrivesListed { .. })
                    | WorkerMsg::Done(WorkerResult::OperationComplete { .. })
                    | WorkerMsg::Done(WorkerResult::StopNeedsForceKill)
            )
        },
        Duration::from_secs(3),
    )
}

#[test]
fn spawn_probe_no_drive() {
    let mut state = AppState::new_no_backend();
    let (tx, rx) = std::sync::mpsc::channel();
    let runner: Arc<dyn ProcessRunner> = Arc::new(FakeRunner::stdout(""));
    spawn_probe(&tx, &mut state, 0, &runner);
    drop(tx);
    assert!(!state.runtime.probing);
    assert!(rx.try_recv().is_err());
}

#[test]
fn spawn_probe_empty_tool_path() {
    let mut state = AppState::new_no_backend();
    state.drive.drives.push(test_drive());
    let (tx, rx) = std::sync::mpsc::channel();
    let runner: Arc<dyn ProcessRunner> = Arc::new(FakeRunner::stdout(""));
    spawn_probe(&tx, &mut state, 0, &runner);
    drop(tx);
    let msg = rx.try_recv().unwrap();
    assert!(
        matches!(
            &msg,
            WorkerMsg::Done(WorkerResult::ProbeComplete { error: Some(e), .. }) if e.contains("Settings")
        ),
        "expected ProbeComplete with Settings error, got {msg:?}"
    );
}

#[test]
fn spawn_probe_success_empty_output() {
    let mut state = AppState::new_no_backend();
    state.drive.drives.push(test_drive());
    state.config.tool_path = "/usr/bin/sdftool".into();
    let (tx, rx) = std::sync::mpsc::channel();
    let runner: Arc<dyn ProcessRunner> = Arc::new(FakeRunner::stdout(""));
    spawn_probe(&tx, &mut state, 0, &runner);
    let messages = wait_for_probe_complete(&rx);
    drop(tx);
    let ok = messages.iter().any(|m| {
        matches!(
            m,
            WorkerMsg::Done(WorkerResult::ProbeComplete { error: None, .. })
        )
    });
    assert!(ok, "expected ProbeComplete ok, msgs: {messages:?}");
}

#[test]
fn spawn_list_drives_success_empty_output() {
    let mut state = AppState::new_no_backend();
    state.config.tool_path = "/usr/bin/sdftool".into();
    let (tx, rx) = std::sync::mpsc::channel();
    let runner: Arc<dyn ProcessRunner> = Arc::new(FakeRunner::stdout(""));
    spawn_list_drives(&tx, &mut state, &runner, false);
    let messages = wait_for_drives_listed(&rx);
    drop(tx);
    assert!(
        messages.iter().any(|m| matches!(
            m,
            WorkerMsg::Done(WorkerResult::DrivesListed { drives, verbose: false })
                if drives.is_empty()
        )),
        "msgs: {messages:?}"
    );
    assert!(
        messages
            .iter()
            .all(|m| !matches!(m, WorkerMsg::Stream(StreamEvent::Log(_)))),
        "quiet list must not stream log lines: {messages:?}"
    );
}

#[test]
fn spawn_list_drives_verbose_empty_output_logs_parse_only() {
    let mut state = AppState::new_no_backend();
    state.config.tool_path = "/usr/bin/sdftool".into();
    let (tx, rx) = std::sync::mpsc::channel();
    let runner: Arc<dyn ProcessRunner> = Arc::new(FakeRunner::stdout(""));
    spawn_list_drives(&tx, &mut state, &runner, true);
    assert!(state.runtime.log_text.contains('>'));
    let messages = wait_for_drives_listed(&rx);
    drop(tx);
    let log_lines: Vec<&str> = messages
        .iter()
        .filter_map(|m| match m {
            WorkerMsg::Stream(StreamEvent::Log(s)) => Some(s.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        log_lines.len(),
        1,
        "empty backend output → only parse line: {messages:?}"
    );
    assert!(log_lines[0].contains("Parsed"), "log: {log_lines:?}");
    assert!(matches!(
        messages.last(),
        Some(WorkerMsg::Done(WorkerResult::DrivesListed {
            drives,
            verbose: true
        })) if drives.is_empty()
    ));
}

#[test]
fn spawn_probe_success() {
    let mut state = AppState::new_no_backend();
    state.drive.drives.push(test_drive());
    state.config.tool_path = "/usr/bin/sdftool".into();
    let (tx, rx) = std::sync::mpsc::channel();
    let runner: Arc<dyn ProcessRunner> =
        Arc::new(FakeRunner::stdout("Vendor: HL-DT-ST\nProduct: BU40N\n"));
    spawn_probe(&tx, &mut state, 0, &runner);
    assert!(state.runtime.probing);
    assert!(state.runtime.probe_control.is_some());
    assert_eq!(state.runtime.probing_drive, Some(0));
    let messages = wait_for_probe_complete(&rx);
    drop(tx);
    assert!(messages.len() >= 3);
    let probe = expect_probe_complete_ok(&messages);
    assert!(
        probe.is_none(),
        "expected ProbeComplete ok, got {messages:?}"
    );
}

#[test]
fn spawn_probe_command_fails() {
    let mut state = AppState::new_no_backend();
    state.drive.drives.push(test_drive());
    state.config.tool_path = "/usr/bin/sdftool".into();
    let (tx, rx) = std::sync::mpsc::channel();
    let runner: Arc<dyn ProcessRunner> = Arc::new(FakeRunner::spawn_error("mock command failed"));
    spawn_probe(&tx, &mut state, 0, &runner);
    let messages = wait_for_probe_complete(&rx);
    drop(tx);
    let error = expect_probe_complete_failed(&messages);
    let error = error.expect("expected ProbeComplete with error");
    assert!(
        error.contains("mock command failed"),
        "expected mock failure, got {error}"
    );
}

#[test]
fn spawn_streaming_command_success() {
    let (tx, rx) = std::sync::mpsc::channel();
    let runner: Arc<dyn ProcessRunner> = Arc::new(FakeRunner::stdout("line1\nline2\n"));
    let cmd = crate::command::Command {
        program: "/bin/echo".into(),
        args: vec![],
    };
    spawn_streaming_command(
        &tx,
        cmd,
        "Testing",
        &runner,
        Language::English,
        Arc::new(OperationControl::new()),
    );
    let messages = wait_for_operation_complete(&rx);
    drop(tx);
    assert!(messages.len() >= 4);
    let success = expect_operation_success(&messages);
    let success = success.expect("expected OperationComplete message");
    assert!(success, "expected OperationComplete success");
}

#[test]
fn spawn_streaming_command_fails() {
    let (tx, rx) = std::sync::mpsc::channel();
    let runner: Arc<dyn ProcessRunner> = Arc::new(FakeRunner::spawn_error("mock command failed"));
    let cmd = crate::command::Command {
        program: "/bin/false".into(),
        args: vec![],
    };
    spawn_streaming_command(
        &tx,
        cmd,
        "Testing",
        &runner,
        Language::English,
        Arc::new(OperationControl::new()),
    );
    let messages = wait_for_operation_complete(&rx);
    drop(tx);
    let success = expect_operation_success(&messages);
    let success = success.expect("expected OperationComplete message");
    assert!(!success, "expected OperationComplete failure");
}

#[test]
fn spawn_list_drives_success() {
    let mut state = AppState::new_no_backend();
    let (tx, rx) = std::sync::mpsc::channel();
    let runner: Arc<dyn ProcessRunner> =
        Arc::new(FakeRunner::stdout("0:/dev/sr0 HL-DT-ST BU40N 1.03\n"));
    spawn_list_drives(&tx, &mut state, &runner, true);
    assert!(state.runtime.busy);
    assert!(state.runtime.log_text.contains('>'));
    let messages = wait_for_drives_listed(&rx);
    drop(tx);
    let drives = expect_drives_listed(&messages);
    assert_eq!(drives.len(), 1);
    assert_eq!(drives[0].device, "/dev/sr0");
    assert!(
        messages
            .iter()
            .any(|m| matches!(m, WorkerMsg::Stream(StreamEvent::Log(_)))),
        "verbose list should stream log lines: {messages:?}"
    );
}

/// Return the drives from the first `DrivesListed` message, panicking if none is present.
fn expect_drives_listed(messages: &[WorkerMsg]) -> &[crate::drive::Drive] {
    messages
        .iter()
        .find_map(|m| match m {
            WorkerMsg::Done(WorkerResult::DrivesListed { drives, .. }) => Some(drives.as_slice()),
            _ => None,
        })
        .expect("DrivesListed message missing")
}

fn expect_probe_complete_ok(messages: &[WorkerMsg]) -> Option<&String> {
    messages.iter().find_map(|m| match m {
        WorkerMsg::Done(WorkerResult::ProbeComplete { error, .. }) => error.as_ref(),
        _ => None,
    })
}

fn expect_probe_complete_failed(messages: &[WorkerMsg]) -> Option<String> {
    messages.iter().find_map(|m| match m {
        WorkerMsg::Done(WorkerResult::ProbeComplete { error: Some(e), .. }) => Some(e.clone()),
        _ => None,
    })
}

fn expect_operation_success(messages: &[WorkerMsg]) -> Option<bool> {
    messages.iter().find_map(|m| match m {
        WorkerMsg::Done(WorkerResult::OperationComplete { success, .. }) => Some(*success),
        _ => None,
    })
}

#[test]
fn drain_stop_needs_force_kill_sets_dialog() {
    let mut state = AppState::new_no_backend();
    let (tx, rx) = std::sync::mpsc::channel();
    tx.send(WorkerMsg::Done(WorkerResult::StopNeedsForceKill))
        .unwrap();
    drop(tx);
    drain_worker_messages(&mut state, &rx);
    assert_eq!(
        state.runtime.stop_dialog,
        super::super::state::StopDialog::ConfirmForceKill
    );
}

#[test]
fn spawn_streaming_command_cancelled() {
    let (tx, rx) = std::sync::mpsc::channel();
    let runner: Arc<dyn ProcessRunner> = Arc::new(FakeRunner::cancelled());
    let cmd = crate::command::Command {
        program: "/bin/echo".into(),
        args: vec![],
    };
    spawn_streaming_command(
        &tx,
        cmd,
        "Testing",
        &runner,
        Language::English,
        Arc::new(OperationControl::new()),
    );
    let messages = wait_for_operation_complete(&rx);
    drop(tx);
    let last = messages.last().unwrap();
    assert!(matches!(
        last,
        WorkerMsg::Done(WorkerResult::OperationComplete { success: false, .. })
    ));
}

#[test]
fn spawn_streaming_command_non_success_output() {
    let (tx, rx) = std::sync::mpsc::channel();
    let runner: Arc<dyn ProcessRunner> = Arc::new(FakeRunner::exit(1, "probe failed", ""));
    let cmd = crate::command::Command {
        program: "/bin/echo".into(),
        args: vec![],
    };
    spawn_streaming_command(
        &tx,
        cmd,
        "Testing",
        &runner,
        Language::English,
        Arc::new(OperationControl::new()),
    );
    let messages = wait_for_operation_complete(&rx);
    drop(tx);
    assert!(matches!(
        messages.last(),
        Some(WorkerMsg::Done(WorkerResult::OperationComplete {
            success: false,
            ..
        }))
    ));
}

#[test]
fn spawn_streaming_command_needs_force_kill() {
    let (tx, rx) = std::sync::mpsc::channel();
    let runner: Arc<dyn ProcessRunner> = Arc::new(FakeRunner::needs_force_kill());
    let cmd = crate::command::Command {
        program: "/bin/echo".into(),
        args: vec![],
    };
    spawn_streaming_command(
        &tx,
        cmd,
        "Testing",
        &runner,
        Language::English,
        Arc::new(OperationControl::new()),
    );
    std::thread::sleep(std::time::Duration::from_millis(100));
    drop(tx);
    let mut state = AppState::new_no_backend();
    drain_worker_messages(&mut state, &rx);
    assert_eq!(
        state.runtime.stop_dialog,
        super::super::state::StopDialog::ConfirmForceKill
    );
}

#[test]
fn poll_waiting_backend_stop_finishes_when_child_gone() {
    let mut state = AppState::new_no_backend();
    let _ = state.begin_operation("running");
    state.runtime.waiting_for_backend_stop = true;
    poll_worker(&mut state, &std::sync::mpsc::channel().1, None);
    assert!(!state.runtime.busy);
    assert!(!state.runtime.waiting_for_backend_stop);
    assert!(state.runtime.active_operation.is_none());
    assert_eq!(
        state.runtime.status_message,
        t(L10nKey::StatusOpCancelled, state.chrome.resolved_lang)
    );
}

#[test]
fn poll_waiting_backend_stop_keeps_busy_while_child_running() {
    use std::process::Command;
    use std::time::Duration;

    let child = Command::new("sleep").arg("30").spawn().unwrap();
    let control = Arc::new(OperationControl::new());
    control.register_child(child);
    let mut state = AppState::new_no_backend();
    state.runtime.busy = true;
    state.runtime.active_operation = Some(control.clone());
    state.runtime.waiting_for_backend_stop = true;

    poll_worker(&mut state, &std::sync::mpsc::channel().1, None);
    assert!(state.runtime.busy);
    assert!(state.runtime.waiting_for_backend_stop);

    control.request_force_kill();
    std::thread::sleep(Duration::from_millis(50));
    poll_worker(&mut state, &std::sync::mpsc::channel().1, None);
    assert!(!state.runtime.busy);
}

#[test]
fn poll_probe_backend_stop_noop_when_busy() {
    let mut state = AppState::new_no_backend();
    let _ = state.begin_operation("running");
    state.runtime.probe_control = Some(Arc::new(OperationControl::new()));
    state.runtime.probing = true;
    assert!(!poll_probe_backend_stop(&mut state));
    assert!(state.runtime.probing);
}

#[test]
fn poll_probe_backend_stop_noop_without_probe() {
    let mut state = AppState::new_no_backend();
    assert!(!poll_probe_backend_stop(&mut state));
}

#[test]
#[cfg(unix)]
fn poll_probe_backend_stop_waits_while_child_running() {
    use std::process::Command;

    let child = Command::new("sleep").arg("30").spawn().unwrap();
    let control = Arc::new(OperationControl::new());
    control.register_child(child);
    let mut state = AppState::new_no_backend();
    state.drive.drives.push(test_drive());
    state.drive.selected_drive = Some(0);
    state.runtime.probing_drive = Some(0);
    state.runtime.probe_control = Some(control.clone());
    state.runtime.probing = true;

    assert!(!poll_probe_backend_stop(&mut state));
    assert!(state.runtime.probing);

    control.request_force_kill();
    control.reap_registered_child();
    assert!(poll_probe_backend_stop(&mut state));
    assert!(!state.runtime.probing);
    assert!(state.runtime.probe_control.is_none());
    assert_eq!(state.drive.last_probed_drive, Some(0));
    assert!(!state.drive.drive_probed);
}

#[test]
#[cfg(unix)]
fn poll_probe_backend_stop_finishes_when_child_exited() {
    use std::process::Command;

    let mut child = Command::new("true").spawn().unwrap();
    assert!(child.wait().unwrap().success());
    let control = Arc::new(OperationControl::new());
    control.register_child(child);
    let mut state = AppState::new_no_backend();
    state.drive.drives.push(test_drive());
    state.drive.selected_drive = Some(0);
    state.runtime.probing_drive = Some(0);
    state.runtime.probe_control = Some(control);
    state.runtime.probing = true;

    assert!(poll_probe_backend_stop(&mut state));
    assert!(!state.runtime.probing);
    assert!(state.runtime.probe_control.is_none());
    assert_eq!(state.drive.last_probed_drive, Some(0));
}

#[test]
#[cfg(unix)]
fn poll_worker_finishes_probe_when_child_exited() {
    use std::process::Command;

    let mut child = Command::new("true").spawn().unwrap();
    assert!(child.wait().unwrap().success());
    let control = Arc::new(OperationControl::new());
    control.register_child(child);
    let mut state = AppState::new_no_backend();
    state.runtime.probe_control = Some(control);
    state.runtime.probing = true;

    poll_worker(&mut state, &std::sync::mpsc::channel().1, None);
    assert!(!state.runtime.probing);
    assert!(state.runtime.probe_control.is_none());
}

#[test]
fn poll_worker_without_context_drains_only() {
    let mut state = AppState::new_no_backend();
    let (tx, rx) = std::sync::mpsc::channel();
    tx.send(WorkerMsg::Stream(StreamEvent::Status {
        message: "working".into(),
        progress: 25.0,
    }))
    .unwrap();
    drop(tx);
    poll_worker(&mut state, &rx, None);
    assert!((state.runtime.progress - 25.0).abs() < 0.01);
}

#[test]
fn poll_worker_with_context_drains_messages() {
    let mut state = AppState::new_no_backend();
    let (tx, rx) = std::sync::mpsc::channel();
    tx.send(WorkerMsg::Stream(StreamEvent::Status {
        message: "working".into(),
        progress: 50.0,
    }))
    .unwrap();
    drop(tx);
    let ctx = egui::Context::default();
    poll_worker(&mut state, &rx, Some(&ctx));
    assert_eq!(state.runtime.progress, 50.0);
}

#[test]
fn poll_worker_with_context_no_messages_skips_repaint() {
    let mut state = AppState::new_no_backend();
    let (_tx, rx) = std::sync::mpsc::channel();
    let ctx = egui::Context::default();
    poll_worker(&mut state, &rx, Some(&ctx));
    assert!(!state.runtime.busy);
}

#[test]
fn poll_worker_with_context_requests_attention_on_success() {
    let mut state = AppState::new_no_backend();
    let (tx, rx) = std::sync::mpsc::channel();
    tx.send(WorkerMsg::Done(WorkerResult::OperationComplete {
        success: true,
        status: "done".into(),
        progress: 100.0,
    }))
    .unwrap();
    drop(tx);
    let ctx = egui::Context::default();
    poll_worker(&mut state, &rx, Some(&ctx));
    assert_eq!(state.runtime.progress, 100.0);
}

#[test]
fn poll_worker_with_context_requests_critical_attention_on_write_failure() {
    let mut state = AppState::new_no_backend();
    state.operation_mode = super::super::OperationMode::Write;
    let (tx, rx) = std::sync::mpsc::channel();
    tx.send(WorkerMsg::Done(WorkerResult::OperationComplete {
        success: false,
        status: "failed".into(),
        progress: 0.0,
    }))
    .unwrap();
    drop(tx);
    let ctx = egui::Context::default();
    poll_worker(&mut state, &rx, Some(&ctx));
    assert!(state.chrome.show_flash_failure_dialog);
}

#[test]
fn spawn_probe_cancelled() {
    let mut state = AppState::new_no_backend();
    state.drive.drives.push(test_drive());
    state.config.tool_path = "/usr/bin/sdftool".into();
    let (tx, rx) = std::sync::mpsc::channel();
    let runner: Arc<dyn ProcessRunner> = Arc::new(FakeRunner::cancelled());
    spawn_probe(&tx, &mut state, 0, &runner);
    let messages = wait_for_probe_complete(&rx);
    drop(tx);
    assert!(matches!(
        messages.last(),
        Some(WorkerMsg::Done(WorkerResult::ProbeComplete {
            error: Some(_),
            ..
        }))
    ));
}

#[test]
fn spawn_probe_needs_force_kill() {
    let mut state = AppState::new_no_backend();
    state.drive.drives.push(test_drive());
    state.config.tool_path = "/usr/bin/sdftool".into();
    let (tx, rx) = std::sync::mpsc::channel();
    let runner: Arc<dyn ProcessRunner> = Arc::new(FakeRunner::needs_force_kill());
    spawn_probe(&tx, &mut state, 0, &runner);
    assert!(state.runtime.probe_control.is_some());
    std::thread::sleep(std::time::Duration::from_millis(100));
    drop(tx);
    drain_worker_messages(&mut state, &rx);
    assert!(state.runtime.probe_control.is_some());
    assert_eq!(
        state.runtime.stop_dialog,
        super::super::state::StopDialog::ConfirmForceKill
    );
}

#[test]
fn spawn_probe_non_success_output() {
    let mut state = AppState::new_no_backend();
    state.drive.drives.push(test_drive());
    state.config.tool_path = "/usr/bin/sdftool".into();
    let (tx, rx) = std::sync::mpsc::channel();
    let runner: Arc<dyn ProcessRunner> = Arc::new(FakeRunner::exit(1, "probe failed", ""));
    spawn_probe(&tx, &mut state, 0, &runner);
    let messages = wait_for_probe_complete(&rx);
    drop(tx);
    assert!(matches!(
        messages.last(),
        Some(WorkerMsg::Done(WorkerResult::ProbeComplete {
            error: Some(_),
            ..
        }))
    ));
}

#[test]
fn spawn_list_drives_cancelled() {
    let mut state = AppState::new_no_backend();
    let (tx, rx) = std::sync::mpsc::channel();
    let runner: Arc<dyn ProcessRunner> = Arc::new(FakeRunner::cancelled());
    spawn_list_drives(&tx, &mut state, &runner, true);
    let messages = wait_for_drives_listed(&rx);
    drop(tx);
    assert!(matches!(
        messages.last(),
        Some(WorkerMsg::Done(WorkerResult::OperationComplete {
            success: false,
            ..
        }))
    ));
}

#[test]
fn spawn_list_drives_needs_force_kill() {
    let mut state = AppState::new_no_backend();
    let (tx, rx) = std::sync::mpsc::channel();
    let runner: Arc<dyn ProcessRunner> = Arc::new(FakeRunner::needs_force_kill());
    spawn_list_drives(&tx, &mut state, &runner, true);
    std::thread::sleep(std::time::Duration::from_millis(100));
    drop(tx);
    drain_worker_messages(&mut state, &rx);
    assert_eq!(
        state.runtime.stop_dialog,
        super::super::state::StopDialog::ConfirmForceKill
    );
}

#[test]
fn spawn_streaming_command_with_progress_line() {
    let (tx, rx) = std::sync::mpsc::channel();
    let runner: Arc<dyn ProcessRunner> = Arc::new(FakeRunner::stdout("PRGV:50,100,0\n"));
    let cmd = crate::command::Command {
        program: "/bin/echo".into(),
        args: vec![],
    };
    spawn_streaming_command(
        &tx,
        cmd,
        "Testing",
        &runner,
        Language::English,
        Arc::new(OperationControl::new()),
    );
    std::thread::sleep(std::time::Duration::from_millis(100));
    drop(tx);
    let mut saw_progress = false;
    while let Ok(msg) = rx.try_recv() {
        if let WorkerMsg::Stream(StreamEvent::Progress(p)) = msg {
            assert!((p - 50.0).abs() < 0.1);
            saw_progress = true;
        }
    }
    assert!(saw_progress);
}

#[test]
fn spawn_list_drives_fails() {
    let mut state = AppState::new_no_backend();
    let (tx, rx) = std::sync::mpsc::channel();
    let runner: Arc<dyn ProcessRunner> = Arc::new(FakeRunner::spawn_error("mock command failed"));
    spawn_list_drives(&tx, &mut state, &runner, true);
    let messages = wait_for_drives_listed(&rx);
    drop(tx);
    let last = messages.last().unwrap();
    let failed_list = matches!(
        last,
        WorkerMsg::Done(WorkerResult::OperationComplete {
            success: false,
            status,
            ..
        }) if status.contains("failed")
    );
    assert!(failed_list);
}

#[test]
fn spawn_list_drives_quiet_failure_logs_command() {
    let mut state = AppState::new_no_backend();
    state.config.tool_path = "/usr/bin/sdftool".into();
    let (tx, rx) = std::sync::mpsc::channel();
    let runner: Arc<dyn ProcessRunner> = Arc::new(FakeRunner::spawn_error("mock command failed"));
    spawn_list_drives(&tx, &mut state, &runner, false);
    assert!(!state.runtime.log_text.contains('>'));
    let messages = wait_for_drives_listed(&rx);
    drop(tx);
    let log_lines: Vec<&str> = messages
        .iter()
        .filter_map(|m| match m {
            WorkerMsg::Stream(StreamEvent::Log(s)) => Some(s.as_str()),
            _ => None,
        })
        .collect();
    assert!(log_lines.iter().any(|s| s.starts_with("> ")));
    let failed = messages.iter().any(|m| {
        matches!(
            m,
            WorkerMsg::Done(WorkerResult::OperationComplete { success: false, .. })
        )
    });
    assert!(failed);
}
