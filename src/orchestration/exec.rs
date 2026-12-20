use crate::command::{self, Backend, Command, Plan};
use crate::drive::{self, DriveIdentity, DriveSafety};
use crate::process::{CommandOutput, CommandRunOutcome, OperationControl, ProcessRunner};
use crate::process_runner::NativeRunner;

use super::plan::{
    detect_encrypted_write, plan_read, prepare_firmware_op, FirmwareOpRequest, FlashConfirm,
};

/// Failure modes shared by every cancellable backend operation (probe, list,
/// streaming write/read, execute).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackendOpError {
    Failed(String),
    Cancelled,
    NeedsForceKill,
}

impl std::fmt::Display for BackendOpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Failed(msg) => write!(f, "{msg}"),
            Self::Cancelled => write!(f, "operation cancelled"),
            Self::NeedsForceKill => write!(f, "backend did not stop; force kill required"),
        }
    }
}

/// Map a [`ProcessRunner`] outcome to the shared [`BackendOpError`] contract:
/// the `Cancelled`, `NeedsForceKill`, and spawn-error arms are uniform across
/// every backend operation; only the `Completed` arm is operation-specific.
pub(super) fn map_run_outcome<T>(
    outcome: Result<CommandRunOutcome, String>,
    on_completed: impl FnOnce(CommandOutput) -> Result<T, BackendOpError>,
) -> Result<T, BackendOpError> {
    match outcome {
        Ok(CommandRunOutcome::Completed(out)) => on_completed(out),
        Ok(CommandRunOutcome::Cancelled) => Err(BackendOpError::Cancelled),
        Ok(CommandRunOutcome::NeedsForceKill) => Err(BackendOpError::NeedsForceKill),
        Err(e) => Err(BackendOpError::Failed(e)),
    }
}

#[derive(Debug, Clone)]
pub struct ProbeResult {
    pub safety: DriveSafety,
    pub identity: DriveIdentity,
    pub output: String,
}

/// Build a [`ProbeResult`] from tool output (no process I/O).
pub fn probe_from_output(device: &str, output: &str) -> ProbeResult {
    let drive::ProbeInterpretation { safety, identity } = drive::interpret_info(device, output);
    ProbeResult {
        safety,
        identity,
        output: output.to_string(),
    }
}

/// Probe a drive via the process runner seam (shared by CLI and GUI).
pub fn probe_drive_with(
    backend: Backend,
    tool_path: &str,
    device: &str,
    runner: &dyn ProcessRunner,
    control: Option<&OperationControl>,
) -> Result<ProbeResult, BackendOpError> {
    let cmd = command::plan_drive_info(backend, tool_path, device);
    map_run_outcome(
        runner.run_command(&cmd.program, &cmd.args, control),
        |out| {
            let combined = out.combined();
            if !out.success() {
                return Err(BackendOpError::Failed(if combined.is_empty() {
                    "probe command failed".into()
                } else {
                    combined
                }));
            }
            Ok(probe_from_output(device, &combined))
        },
    )
}

/// Convenience probe using the native process runner (CLI / tests).
pub fn probe_drive(backend: Backend, tool_path: &str, device: &str) -> Result<ProbeResult, String> {
    probe_drive_with(backend, tool_path, device, &NativeRunner, None)
        .map_err(|e| format!("cannot probe drive: {e}"))
}

pub fn run_dump(
    backend: Backend,
    tool_path: &str,
    sdf_path: &str,
    device: &str,
    output_dir: &str,
) -> Result<(), String> {
    let plan = plan_read(backend, tool_path, sdf_path, device, output_dir, true)?;
    execute_command(&plan.command)
}

/// List drives via backend `-l`, using the shared process runner seam.
pub fn run_list_backend_with(
    backend: Backend,
    tool_path: &str,
    runner: &dyn ProcessRunner,
    control: Option<&OperationControl>,
) -> Result<CommandOutput, BackendOpError> {
    let cmd = command::plan_drive_list(backend, tool_path);
    map_run_outcome(
        runner.run_command(&cmd.program, &cmd.args, control),
        |out| {
            if out.success() {
                Ok(out)
            } else {
                Err(BackendOpError::Failed(out.combined()))
            }
        },
    )
}

pub fn execute_command(cmd: &Command) -> Result<(), String> {
    execute_command_with(&NativeRunner, cmd).map_err(|e| e.to_string())
}

pub fn execute_command_with(
    runner: &dyn ProcessRunner,
    cmd: &Command,
) -> Result<(), BackendOpError> {
    map_run_outcome(runner.run_command(&cmd.program, &cmd.args, None), |out| {
        if out.success() {
            Ok(())
        } else {
            Err(BackendOpError::Failed(out.combined()))
        }
    })
}

/// Run a planned command with per-line streaming via the process runner seam.
pub fn run_streaming_with(
    cmd: &Command,
    runner: &dyn ProcessRunner,
    on_line: &dyn Fn(&str),
    control: Option<&OperationControl>,
) -> Result<CommandOutput, BackendOpError> {
    map_run_outcome(
        runner.run_command_streaming(&cmd.program, &cmd.args, on_line, control),
        Ok,
    )
}

#[derive(Debug)]
pub struct FlashSessionRequest<'a> {
    pub backend: Backend,
    pub tool_path: &'a str,
    pub sdf_path: &'a str,
    pub device: &'a str,
    pub firmware_path: &'a str,
    pub encrypted: bool,
    pub include_boot_loader: bool,
    pub recover: bool,
    pub wrong_firmware: Option<&'a str>,
    pub recovery_token: Option<&'a str>,
    pub confirm: FlashConfirm,
}

#[derive(Debug)]
pub struct FlashSession {
    pub probe: ProbeResult,
    pub plan: Option<Plan>,
    pub would_execute: bool,
}

impl FlashSession {
    pub fn prepare(req: FlashSessionRequest<'_>) -> Result<Self, String> {
        Self::prepare_with(req, &NativeRunner, None)
    }

    pub fn prepare_with(
        req: FlashSessionRequest<'_>,
        runner: &dyn ProcessRunner,
        control: Option<&OperationControl>,
    ) -> Result<Self, String> {
        let probe = probe_drive_with(req.backend, req.tool_path, req.device, runner, control)
            .map_err(|e| e.to_string())?;

        let encrypted =
            req.encrypted || detect_encrypted_write(&probe.safety, req.firmware_path, req.recover);

        let prepared = prepare_firmware_op(FirmwareOpRequest {
            backend: req.backend,
            tool_path: req.tool_path,
            sdf_path: req.sdf_path,
            device: req.device,
            drive_is_mt1959: probe.safety.mt1959,
            firmware_path: req.firmware_path,
            encrypted,
            include_boot_loader: req.include_boot_loader,
            recover: req.recover,
            wrong_firmware: req.wrong_firmware,
            recovery_token: req.recovery_token,
            confirm: req.confirm,
        })?;

        Ok(Self {
            probe,
            plan: prepared.plan,
            would_execute: prepared.would_execute,
        })
    }

    pub fn execute(&self) -> Result<(), String> {
        self.execute_with(&NativeRunner)
    }

    pub fn execute_with(&self, runner: &dyn ProcessRunner) -> Result<(), String> {
        let plan = self.plan.as_ref().ok_or("no plan to execute")?;
        execute_command_with(runner, &plan.command).map_err(|e| e.to_string())
    }
}
