//! Start enablement and execute_start planning/spawn.
use crate::i18n::{log_error, t, t_with_args, L10nKey, Language};
use crate::orchestration;
use crate::process::ProcessRunner;

use crate::gui::file_dialog::FileDialog;
use crate::gui::state::{AppState, Host};
use crate::gui::validation::validate_tool_path;
use crate::gui::workers::{spawn_streaming_command, WorkerMsg};
use crate::gui::OperationMode;

use std::sync::mpsc::Sender;

pub(crate) fn cross_flash_confirmation_required(state: &AppState) -> bool {
    let Some(drive) = state.selected_drive() else {
        return false;
    };
    crate::warnings::cross_flash_mismatch(
        crate::platform::classify_drive(&drive.product),
        state.flash.firmware_form_factor,
    )
}

/// Whether Start is enabled. Single source of rules: [`start_gate::evaluate`].
pub fn can_start(state: &AppState) -> bool {
    start_block(state).is_none()
}

pub fn start_block(state: &AppState) -> Option<crate::gui::start_gate::StartBlock> {
    crate::gui::start_gate::evaluate(&start_gate_input(state))
}

fn start_gate_input(state: &AppState) -> crate::gui::start_gate::StartGateInput<'_> {
    use crate::gui::start_gate::{StartGateInput, StartMode};
    let mode = match state.operation_mode {
        OperationMode::Read => StartMode::Read,
        OperationMode::Write => StartMode::Write,
        OperationMode::Recover => StartMode::Recover,
    };
    let device = state
        .selected_drive()
        .map(|d| d.device.as_str())
        .unwrap_or("");
    StartGateInput {
        busy: state.runtime.busy,
        probing: state.runtime.probing,
        has_drive: state.selected_drive().is_some(),
        drive_mt1959: state.drive.drive_mt1959,
        drive_mt1939: state.drive.drive_mt1939,
        tool_path: &state.config.tool_path,
        backend: state.config.backend,
        sdf_path: &state.config.sdf_path,
        lang: state.chrome.resolved_lang,
        mode,
        firmware_path: &state.flash.firmware_path,
        has_firmware_data: state.flash.firmware_data.is_some(),
        encrypted_write: state.flash.encrypted_write,
        include_boot_loader: state.flash.include_boot_loader,
        cross_flash_required: cross_flash_confirmation_required(state),
        cross_flash_confirmed: state.flash.cross_flash_confirmed,
        confirmation: &state.flash.confirmation,
        device,
        recovery_token: &state.flash.recovery_token,
        system_access: system_access(state),
    }
}

fn localized_start_block(block: crate::gui::start_gate::StartBlock, lang: Language) -> String {
    use crate::gui::start_gate::StartBlock;
    match block {
        StartBlock::Busy => t(L10nKey::ReasonBusy, lang).to_string(),
        StartBlock::Probing => t(L10nKey::ReasonProbing, lang).to_string(),
        StartBlock::NoDrive => t(L10nKey::ReasonNoDrive, lang).to_string(),
        StartBlock::NotMt1959 { is_mt1939: true } => {
            t(L10nKey::ReasonMt1939NotCompatible, lang).to_string()
        }
        StartBlock::NotMt1959 { is_mt1939: false } => t(L10nKey::ReasonNotMt1959, lang).to_string(),
        StartBlock::InvalidToolPath(ref e) => {
            t_with_args(L10nKey::ReasonInvalidToolPath, lang, &[("error", e)])
        }
        StartBlock::InvalidSdfPath(ref e) => {
            t_with_args(L10nKey::ReasonInvalidSdfPath, lang, &[("error", e)])
        }
        StartBlock::NoFirmware => t(L10nKey::ReasonNoFirmware, lang).to_string(),
        StartBlock::WriteModeConflict => t(L10nKey::ReasonConflict, lang).to_string(),
        StartBlock::CrossFlashNotConfirmed => {
            t(L10nKey::ReasonCrossFlashNotConfirmed, lang).to_string()
        }
        StartBlock::NeedConfirmation => t(L10nKey::ReasonEnterToken, lang).to_string(),
        StartBlock::WebDemo => t(L10nKey::ReasonWebDemo, lang).to_string(),
    }
}

/// Localized reason Start is disabled, or empty if start is allowed.
pub fn start_disabled_reason(state: &AppState) -> String {
    start_block(state).map_or_else(String::new, |block| {
        localized_start_block(block, state.chrome.resolved_lang)
    })
}

/// Whether the host can reach files, processes, and drives (false in the web demo).
pub fn system_access(state: &AppState) -> bool {
    state.chrome.host == Host::Desktop
}

/// Returns true when a valid backend executable is configured (the web demo simulates one).
pub fn backend_configured(state: &AppState) -> bool {
    tool_path_status(state, Language::English).is_ok()
}

/// Tool path validation as shown in Settings; the web demo's simulated backend is always valid.
pub fn tool_path_status(state: &AppState, lang: Language) -> Result<(), String> {
    if !system_access(state) {
        return Ok(());
    }
    validate_tool_path(&state.config.tool_path, state.config.backend, lang)
}
pub fn on_operation_mode_changed(state: &mut AppState, mode: OperationMode) {
    state.flash.confirmation.clear();
    match mode {
        OperationMode::Read => {
            state.set_status_key(L10nKey::StatusHintRead, 0.0);
        }
        OperationMode::Write => {
            state.set_status_key(L10nKey::StatusHintWrite, 0.0);
        }
        OperationMode::Recover => {
            state.set_status_key(L10nKey::StatusHintRecover, 0.0);
            state.flash.pending_recover_browse = true;
        }
    }
}

pub fn execute_start(
    state: &mut AppState,
    worker_tx: &Sender<WorkerMsg>,
    dialog: &impl FileDialog,
    runner: &std::sync::Arc<dyn ProcessRunner>,
) {
    let lang = state.chrome.resolved_lang;
    if let Some(block) = start_block(state) {
        state.log(&localized_start_block(block, lang));
        return;
    }

    match state.operation_mode {
        OperationMode::Read => {
            let Some(drive) = state.selected_drive() else {
                return;
            };
            let Some(folder) = dialog.pick_folder() else {
                return;
            };
            let output_dir = folder.to_string_lossy().to_string();
            match orchestration::plan_read(
                state.config.backend,
                &state.config.tool_path,
                &state.config.sdf_path,
                &drive.device,
                &output_dir,
                state.drive.drive_mt1959,
            ) {
                Ok(plan) => {
                    let status = t(L10nKey::StatusReadingFirmware, lang);
                    let control = state.begin_operation(status);
                    spawn_streaming_command(worker_tx, plan.command, status, runner, lang, control);
                }
                Err(e) => state.log(&log_error(lang, &e)),
            }
        }
        OperationMode::Write | OperationMode::Recover => {
            let Some(drive) = state.selected_drive().cloned() else {
                return;
            };
            let recover = matches!(state.operation_mode, OperationMode::Recover);
            let confirm = orchestration::FlashConfirm::Typed(state.flash.confirmation.clone());

            let prepared =
                match orchestration::prepare_firmware_op(orchestration::FirmwareOpRequest {
                    backend: state.config.backend,
                    tool_path: &state.config.tool_path,
                    sdf_path: &state.config.sdf_path,
                    device: &drive.device,
                    drive_is_mt1959: state.drive.drive_mt1959,
                    firmware_path: &state.flash.firmware_path,
                    encrypted: state.flash.encrypted_write,
                    include_boot_loader: state.flash.include_boot_loader,
                    recover,
                    wrong_firmware: None,
                    recovery_token: recover.then_some(state.flash.recovery_token.as_str()),
                    confirm,
                }) {
                    Ok(p) => p,
                    Err(e) => {
                        state.log(&log_error(lang, &e));
                        return;
                    }
                };

            let Some(plan) = prepared.plan else {
                return;
            };

            if !recover && state.flash.dry_run_only {
                state.log(&t_with_args(
                    L10nKey::LogDryRunCommand,
                    lang,
                    &[("command", &crate::command::format_command(&plan.command))],
                ));
                state.set_status_key(L10nKey::StatusReady, 100.0);
                return;
            }

            let status = if recover {
                t(L10nKey::StatusRecoveringDrive, lang)
            } else {
                t(L10nKey::StatusWritingFirmware, lang)
            };
            let control = state.begin_operation(status);
            spawn_streaming_command(worker_tx, plan.command, status, runner, lang, control);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui::ops::testkit::*;

    #[test]
    fn backend_configured_empty_path() {
        let state = AppState::new_no_backend();
        assert!(!backend_configured(&state));
    }

    #[test]
    fn can_start_no_drive() {
        let mut state = AppState::new_no_backend();
        state.drive.selected_drive = None;
        assert!(!can_start(&state));
    }

    #[test]
    fn can_start_busy() {
        let mut state = AppState::new_no_backend();
        state.drive.drives.push(test_drive());
        state.drive.selected_drive = Some(0);
        state.drive.drive_mt1959 = true;
        state.runtime.busy = true;
        assert!(!can_start(&state));
    }

    #[test]
    fn start_block_busy_returns_typed_block() {
        let mut state = AppState::new_no_backend();
        state.runtime.busy = true;
        assert_eq!(
            start_block(&state),
            Some(crate::gui::start_gate::StartBlock::Busy)
        );
    }

    #[test]
    fn start_block_matches_can_start_for_enabled_state() {
        let (mut state, temp_dir) = state_with_valid_paths("startblock_enabled");
        state.drive.drives.push(test_drive());
        state.drive.selected_drive = Some(0);
        state.drive.drive_mt1959 = true;
        state.operation_mode = OperationMode::Read;
        assert_eq!(start_block(&state), None);
        assert!(can_start(&state));
        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn can_start_probing() {
        let mut state = AppState::new_no_backend();
        state.drive.drives.push(test_drive());
        state.drive.selected_drive = Some(0);
        state.drive.drive_mt1959 = true;
        state.runtime.probing = true;
        assert!(!can_start(&state));
    }

    #[test]
    fn can_start_not_mt1959() {
        let mut state = AppState::new_no_backend();
        state.drive.drives.push(test_drive());
        state.drive.selected_drive = Some(0);
        state.drive.drive_mt1959 = false;
        assert!(!can_start(&state));
    }

    #[test]
    fn can_start_read_mode_valid() {
        let mut state = AppState::new_no_backend();
        state.drive.drives.push(test_drive());
        state.drive.selected_drive = Some(0);
        state.drive.drive_mt1959 = true;
        state.operation_mode = OperationMode::Read;
        let temp_dir = std::env::temp_dir().join("sdf_flash_test_ops");
        let _ = std::fs::create_dir_all(&temp_dir);
        let tool = temp_dir.join("sdftool_test");
        std::fs::write(&tool, b"").unwrap();
        state.config.tool_path = tool.to_string_lossy().to_string();
        state.config.sdf_path = String::new();
        assert!(can_start(&state));
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn can_start_write_no_firmware() {
        let mut state = AppState::new_no_backend();
        state.drive.drives.push(test_drive());
        state.drive.selected_drive = Some(0);
        state.drive.drive_mt1959 = true;
        state.operation_mode = OperationMode::Write;
        state.flash.firmware_data = None;
        state.flash.firmware_path = String::new();
        assert!(!can_start(&state));
    }

    #[test]
    fn can_start_write_conflicting_modes() {
        let mut state = AppState::new_no_backend();
        state.drive.drives.push(test_drive());
        state.drive.selected_drive = Some(0);
        state.drive.drive_mt1959 = true;
        state.operation_mode = OperationMode::Write;
        state.flash.firmware_data = Some(vec![0u8; 100]);
        state.flash.firmware_path = "fw.bin".into();
        state.flash.encrypted_write = true;
        state.flash.include_boot_loader = true;
        assert!(!can_start(&state));
    }

    #[test]
    fn can_start_recover_no_token() {
        let mut state = AppState::new_no_backend();
        state.drive.drives.push(test_drive());
        state.drive.selected_drive = Some(0);
        state.drive.drive_mt1959 = true;
        state.operation_mode = OperationMode::Recover;
        state.flash.recovery_token = String::new();
        assert!(!can_start(&state));
    }

    #[test]
    fn can_start_recover_wrong_confirmation() {
        let mut state = AppState::new_no_backend();
        state.drive.drives.push(test_drive());
        state.drive.selected_drive = Some(0);
        state.drive.drive_mt1959 = true;
        state.operation_mode = OperationMode::Recover;
        state.flash.recovery_token = "ABCDEFGHIJKLMNOP".into();
        state.flash.firmware_path = "fw.bin".into();
        state.flash.confirmation = "WRONG".into();
        assert!(!can_start(&state));
    }

    #[test]
    fn start_disabled_reason_busy() {
        let mut state = AppState::new_no_backend();
        state.runtime.busy = true;
        let reason = start_disabled_reason(&state);
        assert!(reason.contains("progress"));
    }

    #[test]
    fn start_disabled_reason_probing() {
        let mut state = AppState::new_no_backend();
        state.runtime.probing = true;
        let reason = start_disabled_reason(&state);
        assert!(reason.contains("Probing"));
    }

    #[test]
    fn start_disabled_reason_no_drive() {
        let mut state = AppState::new_no_backend();
        state.drive.selected_drive = None;
        let reason = start_disabled_reason(&state);
        assert!(reason.contains("drive"));
    }

    #[test]
    fn start_disabled_reason_not_mt1959() {
        let (mut state, temp_dir) = state_with_valid_paths("reason_not_mt1959");
        state.drive.drives.push(test_drive());
        state.drive.selected_drive = Some(0);
        state.drive.drive_mt1959 = false;
        state.operation_mode = OperationMode::Read;
        let reason = start_disabled_reason(&state);
        assert!(reason.contains("MT1959"));
        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn start_disabled_reason_write_no_firmware() {
        let (mut state, temp_dir) = state_with_valid_paths("nofw");
        state.drive.drives.push(test_drive());
        state.drive.selected_drive = Some(0);
        state.drive.drive_mt1959 = true;
        state.operation_mode = OperationMode::Write;
        state.flash.firmware_data = None;
        let reason = start_disabled_reason(&state);
        assert!(
            !reason.is_empty(),
            "reason should not be empty when no firmware"
        );
        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn start_disabled_reason_write_conflict() {
        let (mut state, temp_dir) = state_with_valid_paths("conflict");
        state.drive.drives.push(test_drive());
        state.drive.selected_drive = Some(0);
        state.drive.drive_mt1959 = true;
        state.operation_mode = OperationMode::Write;
        state.flash.firmware_data = Some(vec![0u8; 100]);
        state.flash.encrypted_write = true;
        state.flash.include_boot_loader = true;
        let reason = start_disabled_reason(&state);
        assert!(!reason.is_empty(), "reason should not be empty");
        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn start_disabled_reason_recover() {
        let (mut state, temp_dir) = state_with_valid_paths("recover");
        state.drive.drives.push(test_drive());
        state.drive.selected_drive = Some(0);
        state.drive.drive_mt1959 = true;
        state.operation_mode = OperationMode::Recover;
        state.flash.recovery_token = String::new();
        let reason = start_disabled_reason(&state);
        assert!(!reason.is_empty(), "reason should not be empty");
        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn on_operation_mode_changed_read() {
        let mut state = AppState::new_no_backend();
        state.flash.confirmation = "test".into();
        on_operation_mode_changed(&mut state, OperationMode::Read);
        assert!(state.flash.confirmation.is_empty());
    }

    #[test]
    fn on_operation_mode_changed_write() {
        let mut state = AppState::new_no_backend();
        on_operation_mode_changed(&mut state, OperationMode::Write);
        assert!(state.flash.confirmation.is_empty());
        assert!(
            state.runtime.status_message.contains("firmware"),
            "got: {}",
            state.runtime.status_message
        );
    }

    #[test]
    fn on_operation_mode_changed_recover() {
        let mut state = AppState::new_no_backend();
        on_operation_mode_changed(&mut state, OperationMode::Recover);
        assert!(state.flash.pending_recover_browse);
        assert!(
            state.runtime.status_message.contains("token"),
            "got: {}",
            state.runtime.status_message
        );
    }

    #[test]
    fn can_start_read_no_tool_path() {
        let mut state = AppState::new_no_backend();
        state.drive.drives.push(test_drive());
        state.drive.selected_drive = Some(0);
        state.drive.drive_mt1959 = true;
        state.operation_mode = OperationMode::Read;
        state.config.tool_path = String::new();
        assert!(!can_start(&state));
    }

    #[test]
    fn can_start_read_invalid_sdf_path() {
        let (mut state, temp_dir) = state_with_valid_paths("invaliddf");
        state.drive.drives.push(test_drive());
        state.drive.selected_drive = Some(0);
        state.drive.drive_mt1959 = true;
        state.operation_mode = OperationMode::Read;
        state.config.sdf_path = "/nonexistent/file.txt".into();
        assert!(!can_start(&state));
        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn execute_start_write_validation_fails() {
        let mut state = AppState::new_no_backend();
        state.drive.drives.push(test_drive());
        state.drive.selected_drive = Some(0);
        state.drive.drive_mt1959 = true;
        state.operation_mode = OperationMode::Write;
        state.flash.firmware_data = None;
        let (tx, _rx) = std::sync::mpsc::channel();
        execute_start(&mut state, &tx, &no_dialog(), &mock_runner());
        assert!(!state.runtime.busy);
    }

    #[test]
    fn execute_start_write_success_path() {
        let (mut state, temp_dir) = state_with_valid_paths("exwrite");
        let data = vec![0u8; 1024];
        state.drive.drives.push(test_drive());
        state.drive.selected_drive = Some(0);
        state.drive.drive_mt1959 = true;
        state.operation_mode = OperationMode::Write;
        state.flash.firmware_data = Some(data);
        state.flash.firmware_path = "fw.bin".into();
        state.flash.confirmation =
            crate::command::required_flash_confirmation(&test_drive().device);
        let (tx, _rx) = std::sync::mpsc::channel();
        execute_start(&mut state, &tx, &no_dialog(), &mock_runner());
        assert!(state.runtime.busy, "log: {}", state.runtime.log_text);
        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn execute_start_recover_success_path() {
        let (mut state, temp_dir) = state_with_valid_paths("exrecover");
        state.drive.drives.push(test_drive());
        state.drive.selected_drive = Some(0);
        state.drive.drive_mt1959 = true;
        state.operation_mode = OperationMode::Recover;
        state.flash.firmware_path = "fw.bin".into();
        state.flash.recovery_token = "ABCDEFGHIJKLMNOP".into();
        state.flash.confirmation =
            crate::command::required_flash_confirmation(&test_drive().device);
        let (tx, _rx) = std::sync::mpsc::channel();
        execute_start(&mut state, &tx, &no_dialog(), &mock_runner());
        assert!(state.runtime.busy);
        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn execute_start_write_no_drive_selected() {
        let mut state = AppState::new_no_backend();
        state.operation_mode = OperationMode::Write;
        state.drive.selected_drive = None;
        let (tx, _rx) = std::sync::mpsc::channel();
        execute_start(&mut state, &tx, &no_dialog(), &mock_runner());
        assert!(!state.runtime.busy);
    }

    #[test]
    fn execute_start_write_unconfirmed_does_not_start() {
        let (mut state, temp_dir) = state_with_valid_paths("planfail");
        let data = vec![0u8; 16];
        state.drive.drives.push(test_drive());
        state.drive.selected_drive = Some(0);
        state.drive.drive_mt1959 = true;
        state.operation_mode = OperationMode::Write;
        state.flash.firmware_data = Some(data);
        state.flash.firmware_path = "fw.bin".into();
        state.flash.confirmation = "WRONG".into();
        let (tx, _rx) = std::sync::mpsc::channel();
        execute_start(&mut state, &tx, &no_dialog(), &mock_runner());
        assert!(!state.runtime.busy);
        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn execute_start_recover_unconfirmed_does_not_start() {
        let (mut state, temp_dir) = state_with_valid_paths("recplanfail");
        state.drive.drives.push(test_drive());
        state.drive.selected_drive = Some(0);
        state.drive.drive_mt1959 = true;
        state.operation_mode = OperationMode::Recover;
        state.flash.firmware_path = "fw.bin".into();
        state.flash.recovery_token = "ABCDEFGHIJKLMNOP".into();
        state.flash.confirmation = "WRONG".into();
        let (tx, _rx) = std::sync::mpsc::channel();
        execute_start(&mut state, &tx, &no_dialog(), &mock_runner());
        assert!(!state.runtime.busy);
        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn start_disabled_reason_read_empty() {
        let (mut state, temp_dir) = state_with_valid_paths("readempty");
        state.drive.drives.push(test_drive());
        state.drive.selected_drive = Some(0);
        state.drive.drive_mt1959 = true;
        state.operation_mode = OperationMode::Read;
        let reason = start_disabled_reason(&state);
        assert!(
            reason.is_empty(),
            "read mode should be startable, got: {reason}"
        );
        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn start_disabled_reason_write_with_firmware() {
        let (mut state, temp_dir) = state_with_valid_paths("writeok");
        state.drive.drives.push(test_drive());
        state.drive.selected_drive = Some(0);
        state.drive.drive_mt1959 = true;
        state.operation_mode = OperationMode::Write;
        state.flash.firmware_data = Some(vec![0u8; 100]);
        state.flash.firmware_path = "fw.bin".into();
        let reason = start_disabled_reason(&state);
        assert!(!reason.is_empty());
        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn start_disabled_reason_recover_with_token() {
        let (mut state, temp_dir) = state_with_valid_paths("recoverok");
        state.drive.drives.push(test_drive());
        state.drive.selected_drive = Some(0);
        state.drive.drive_mt1959 = true;
        state.operation_mode = OperationMode::Recover;
        state.flash.recovery_token = "ABCDEFGHIJKLMNOP".into();
        state.flash.firmware_path = "fw.bin".into();
        let reason = start_disabled_reason(&state);
        assert!(!reason.is_empty());
        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn can_start_write_valid() {
        let (mut state, temp_dir) = state_with_valid_paths("canwrite");
        state.drive.drives.push(test_drive());
        state.drive.selected_drive = Some(0);
        state.drive.drive_mt1959 = true;
        state.operation_mode = OperationMode::Write;
        state.flash.firmware_data = Some(vec![0u8; 100]);
        state.flash.firmware_path = "fw.bin".into();
        state.flash.confirmation =
            crate::command::required_flash_confirmation(&test_drive().device);
        assert!(can_start(&state));
        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn can_start_write_rejects_empty_firmware_path() {
        let (mut state, temp_dir) = state_with_valid_paths("emptyfwpath");
        state.drive.drives.push(test_drive());
        state.drive.selected_drive = Some(0);
        state.drive.drive_mt1959 = true;
        state.operation_mode = OperationMode::Write;
        state.flash.firmware_data = Some(vec![0u8; 8]);
        state.flash.firmware_path.clear();
        assert!(!can_start(&state));
        assert_eq!(
            start_disabled_reason(&state),
            t(L10nKey::ReasonNoFirmware, Language::English)
        );
        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn can_start_write_rejects_mode_conflict() {
        let (mut state, temp_dir) = state_with_valid_paths("modeconflict");
        state.drive.drives.push(test_drive());
        state.drive.selected_drive = Some(0);
        state.drive.drive_mt1959 = true;
        state.operation_mode = OperationMode::Write;
        state.flash.firmware_data = Some(vec![0u8; 8]);
        state.flash.firmware_path = "fw.bin".into();
        state.flash.encrypted_write = true;
        state.flash.include_boot_loader = true;
        assert!(!can_start(&state));
        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn start_disabled_reason_write_needs_confirmation() {
        let (mut state, temp_dir) = state_with_valid_paths("nomfconfirm");
        state.drive.drives.push(test_drive());
        state.drive.selected_drive = Some(0);
        state.drive.drive_mt1959 = true;
        state.operation_mode = OperationMode::Write;
        state.flash.firmware_data = Some(vec![0u8; 8]);
        state.flash.firmware_path = "fw.bin".into();
        state.flash.confirmation.clear();
        let reason = start_disabled_reason(&state);
        assert!(!reason.is_empty());
        state.flash.confirmation =
            crate::command::required_flash_confirmation(&test_drive().device);
        assert!(start_disabled_reason(&state).is_empty());
        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn execute_start_write_gate_failure_logs_reason() {
        let (mut state, temp_dir) = state_with_valid_paths("prepfail");
        state.drive.drives.push(test_drive());
        state.drive.selected_drive = Some(0);
        state.drive.drive_mt1959 = true;
        state.operation_mode = OperationMode::Write;
        state.flash.firmware_data = Some(vec![0u8; 8]);
        state.flash.firmware_path = "fw.bin".into();
        state.flash.encrypted_write = true;
        state.flash.include_boot_loader = true;
        state.flash.confirmation =
            crate::command::required_flash_confirmation(&test_drive().device);
        let (tx, _rx) = std::sync::mpsc::channel();
        execute_start(&mut state, &tx, &no_dialog(), &mock_runner());
        assert!(!state.runtime.busy);
        assert!(
            state.runtime.log_text.contains("conflict"),
            "log: {}",
            state.runtime.log_text
        );
        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn can_start_recover_valid() {
        let (mut state, temp_dir) = state_with_valid_paths("canrecover");
        state.drive.drives.push(test_drive());
        state.drive.selected_drive = Some(0);
        state.drive.drive_mt1959 = true;
        state.operation_mode = OperationMode::Recover;
        state.flash.firmware_path = "fw.bin".into();
        state.flash.recovery_token = "ABCDEFGHIJKLMNOP".into();
        state.flash.confirmation =
            crate::command::required_flash_confirmation(&test_drive().device);
        assert!(can_start(&state));
        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn start_disabled_reason_invalid_tool_path() {
        let mut state = AppState::new_no_backend();
        state.drive.drives.push(test_drive());
        state.drive.selected_drive = Some(0);
        state.drive.drive_mt1959 = true;
        state.config.tool_path = "/nonexistent/sdftool".into();
        let reason = start_disabled_reason(&state);
        assert!(reason.contains("Invalid tool path"));
    }

    #[test]
    fn start_disabled_reason_invalid_sdf_path() {
        let (mut state, temp_dir) = state_with_valid_paths("invsdf");
        state.drive.drives.push(test_drive());
        state.drive.selected_drive = Some(0);
        state.drive.drive_mt1959 = true;
        state.config.sdf_path = "/nonexistent/sdf.bin".into();
        let reason = start_disabled_reason(&state);
        assert!(reason.contains("Invalid sdf"));
        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn execute_start_read_no_drive_selected() {
        let mut state = AppState::new_no_backend();
        state.operation_mode = OperationMode::Read;
        let (tx, _rx) = std::sync::mpsc::channel();
        execute_start(&mut state, &tx, &no_dialog(), &mock_runner());
        assert!(!state.runtime.busy);
    }

    #[test]
    fn execute_start_read_no_folder_selected() {
        let (mut state, temp_dir) = state_with_valid_paths("readnofolder");
        state.drive.drives.push(test_drive());
        state.drive.selected_drive = Some(0);
        state.drive.drive_mt1959 = true;
        state.operation_mode = OperationMode::Read;
        let (tx, _rx) = std::sync::mpsc::channel();
        execute_start(&mut state, &tx, &no_dialog(), &mock_runner());
        assert!(!state.runtime.busy);
        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn execute_start_read_with_folder() {
        let (mut state, temp_dir) = state_with_valid_paths("readfolder");
        state.drive.drives.push(test_drive());
        state.drive.selected_drive = Some(0);
        state.drive.drive_mt1959 = true;
        state.operation_mode = OperationMode::Read;
        let dialog = MockDialog::returning_folder("/tmp/output");
        let (tx, _rx) = std::sync::mpsc::channel();
        execute_start(&mut state, &tx, &dialog, &mock_runner());
        assert!(state.runtime.busy);
        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn execute_start_read_plan_fails_logs_error() {
        let (mut state, temp_dir) = state_with_valid_paths("readplanfail");
        state.drive.drives.push(test_drive());
        state.drive.selected_drive = Some(0);
        state.drive.drive_mt1959 = true;
        state.operation_mode = OperationMode::Read;
        let dialog = MockDialog::returning_folder("");
        let (tx, _rx) = std::sync::mpsc::channel();
        execute_start(&mut state, &tx, &dialog, &mock_runner());
        assert!(!state.runtime.busy);
        assert!(state.runtime.log_text.contains("ERROR"));
        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn execute_start_write_dry_run_only_logs_command() {
        let (mut state, temp_dir) = state_with_valid_paths("dryrun");
        let data = vec![0u8; 16];
        let fw_path = temp_dir.join("fw.bin");
        std::fs::write(&fw_path, &data).unwrap();
        state.drive.drives.push(test_drive());
        state.drive.selected_drive = Some(0);
        state.drive.drive_mt1959 = true;
        state.operation_mode = OperationMode::Write;
        state.flash.dry_run_only = true;
        state.flash.firmware_path = fw_path.to_string_lossy().into();
        state.flash.firmware_data = Some(data);
        state.flash.confirmation =
            crate::command::required_flash_confirmation(&test_drive().device);
        let (tx, _rx) = std::sync::mpsc::channel();
        execute_start(&mut state, &tx, &no_dialog(), &mock_runner());
        assert!(!state.runtime.busy);
        let log = &state.runtime.log_text;
        assert!(
            log.contains("Dry-run"),
            "expected dry-run log entry, log: {log}"
        );
        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn start_disabled_reason_recover_empty_when_valid() {
        let (mut state, temp_dir) = state_with_valid_paths("recover_valid");
        state.drive.drives.push(Drive {
            device: "/dev/sr0".into(),
            vendor: "HL-DT-ST".into(),
            product: "BU40N".into(),
            revision: "1.03".into(),
            ..Default::default()
        });
        state.drive.selected_drive = Some(0);
        state.drive.drive_mt1959 = true;
        state.operation_mode = OperationMode::Recover;
        state.flash.firmware_path = "fw.bin".into();
        state.flash.firmware_data = Some(vec![0u8; 100]);
        state.flash.recovery_token = "1234567890ABCDEF".into();
        state.flash.confirmation = crate::command::required_flash_confirmation("/dev/sr0");
        assert_eq!(start_disabled_reason(&state), "");
        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn start_disabled_reason_recover_shows_reason_when_token_missing() {
        let (mut state, temp_dir) = state_with_valid_paths("recover_no_token");
        state.drive.drives.push(Drive {
            device: "/dev/sr0".into(),
            vendor: "HL-DT-ST".into(),
            product: "BU40N".into(),
            revision: "1.03".into(),
            ..Default::default()
        });
        state.drive.selected_drive = Some(0);
        state.drive.drive_mt1959 = true;
        state.operation_mode = OperationMode::Recover;
        state.flash.firmware_path = "fw.bin".into();
        state.flash.recovery_token = String::new();
        let reason = start_disabled_reason(&state);
        assert!(!reason.is_empty());
        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn cross_flash_confirmation_required_no_drive_returns_false() {
        let (mut state, temp_dir) = state_with_valid_paths("no_drive_cross");
        state.drive.selected_drive = None;
        state.flash.firmware_form_factor = crate::platform::DriveFormFactor::Desktop;
        assert!(!cross_flash_confirmation_required(&state));
        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn can_start_blocks_cross_flash_not_confirmed() {
        let (mut state, temp_dir) = state_with_valid_paths("crossflash");
        state.drive.drives.push(Drive {
            device: "/dev/sr0".into(),
            vendor: "HL-DT-ST".into(),
            product: "BU40N".into(),
            revision: "1.03".into(),
            ..Default::default()
        });
        state.drive.selected_drive = Some(0);
        state.drive.drive_mt1959 = true;
        state.operation_mode = OperationMode::Write;
        state.flash.firmware_data = Some(vec![0u8; 100]);
        state.flash.firmware_path = "fw.bin".into();
        state.flash.firmware_form_factor = crate::platform::DriveFormFactor::Desktop;
        state.flash.cross_flash_confirmed = false;
        state.flash.confirmation = crate::command::required_flash_confirmation("/dev/sr0");
        assert!(!can_start(&state));
        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn can_start_allows_cross_flash_when_confirmed() {
        let (mut state, temp_dir) = state_with_valid_paths("crossflash_ok");
        state.drive.drives.push(Drive {
            device: "/dev/sr0".into(),
            vendor: "HL-DT-ST".into(),
            product: "BU40N".into(),
            revision: "1.03".into(),
            ..Default::default()
        });
        state.drive.selected_drive = Some(0);
        state.drive.drive_mt1959 = true;
        state.operation_mode = OperationMode::Write;
        state.flash.firmware_data = Some(vec![0u8; 100]);
        state.flash.firmware_path = "fw.bin".into();
        state.flash.firmware_form_factor = crate::platform::DriveFormFactor::Desktop;
        state.flash.cross_flash_confirmed = true;
        state.flash.confirmation = crate::command::required_flash_confirmation("/dev/sr0");
        assert!(can_start(&state));
        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn can_start_allows_when_platform_matches() {
        let (mut state, temp_dir) = state_with_valid_paths("platformmatch");
        state.drive.drives.push(Drive {
            device: "/dev/sr0".into(),
            vendor: "HL-DT-ST".into(),
            product: "BU40N".into(),
            revision: "1.03".into(),
            ..Default::default()
        });
        state.drive.selected_drive = Some(0);
        state.drive.drive_mt1959 = true;
        state.operation_mode = OperationMode::Write;
        state.flash.firmware_data = Some(vec![0u8; 100]);
        state.flash.firmware_path = "fw.bin".into();
        state.flash.firmware_form_factor = crate::platform::DriveFormFactor::Slim;
        state.flash.cross_flash_confirmed = false;
        state.flash.confirmation = crate::command::required_flash_confirmation("/dev/sr0");
        assert!(can_start(&state));
        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn start_disabled_reason_cross_flash_not_confirmed() {
        let (mut state, temp_dir) = state_with_valid_paths("reason_crossflash");
        state.drive.drives.push(Drive {
            device: "/dev/sr0".into(),
            vendor: "HL-DT-ST".into(),
            product: "BU40N".into(),
            revision: "1.03".into(),
            ..Default::default()
        });
        state.drive.selected_drive = Some(0);
        state.drive.drive_mt1959 = true;
        state.operation_mode = OperationMode::Write;
        state.flash.firmware_data = Some(vec![0u8; 100]);
        state.flash.firmware_path = "fw.bin".into();
        state.flash.firmware_form_factor = crate::platform::DriveFormFactor::Desktop;
        state.flash.cross_flash_confirmed = false;
        state.flash.confirmation = crate::command::required_flash_confirmation("/dev/sr0");
        let reason = start_disabled_reason(&state);
        assert!(reason.contains("cross-flash"));
        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn start_disabled_reason_mt1939() {
        let (mut state, _temp_dir) = state_with_valid_paths("reason_mt1939");
        state.drive.drives.push(test_drive());
        state.drive.selected_drive = Some(0);
        state.drive.drive_mt1959 = false;
        state.drive.drive_mt1939 = true;
        state.operation_mode = OperationMode::Read;
        let reason = start_disabled_reason(&state);
        assert!(reason.contains("MT1939"));
    }
}
