use crate::command::{self, Backend, Operation, Plan, PlanError, PlanRequest};
use crate::drive::DriveSafety;

/// How the user confirmed a destructive firmware write/recover.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FlashConfirm {
    /// Dry-run / not confirmed.
    None,
    /// CLI `--confirm`: treated as typing the required `FLASH <device>` string.
    Flag,
    /// GUI typed confirmation string.
    Typed(String),
}

impl FlashConfirm {
    pub fn is_confirmed(&self, device: &str) -> bool {
        match self {
            Self::None => false,
            Self::Flag => true,
            Self::Typed(s) => command::confirmation_matches(device, s),
        }
    }

    pub fn plan_confirmation(&self, device: &str) -> String {
        match self {
            Self::None => String::new(),
            Self::Flag => command::required_flash_confirmation(device),
            Self::Typed(s) => s.clone(),
        }
    }
}

/// Plan a firmware dump (read) operation.
pub fn plan_read(
    backend: Backend,
    tool_path: &str,
    sdf_path: &str,
    device: &str,
    output_dir: &str,
    drive_is_mt1959: bool,
) -> Result<Plan, String> {
    command::plan_command(PlanRequest {
        backend,
        tool_path: tool_path.to_string(),
        sdf_path: sdf_path.to_string(),
        drive: device.to_string(),
        drive_is_mt1959,
        confirmation: String::new(),
        operation: Operation::Read {
            output_dir: output_dir.to_string(),
        },
    })
    .map_err(|e| format!("cannot plan dump: {e}"))
}

/// Extract a 0–100 progress value from a tool output line (MakeMKV PRGV, `NN%`, etc.).
pub fn parse_progress_percent(line: &str) -> Option<f32> {
    let line = line.trim();

    if let Some(rest) = line.strip_prefix("PRGV:") {
        let mut parts = rest.split(',');
        let current: f32 = parts.next()?.parse().ok()?;
        let total: f32 = parts.next()?.parse().ok()?;
        if total > 0.0 {
            return Some((current / total * 100.0).clamp(0.0, 100.0));
        }
    }

    if let Some(idx) = line.rfind('%') {
        let before = &line[..idx];
        let start = before
            .rfind(|c: char| !c.is_ascii_digit())
            .map_or(0, |i| i + 1);
        if let Ok(n) = before[start..].parse::<f32>() {
            return Some(n.clamp(0.0, 100.0));
        }
    }

    None
}

/// Inputs for planning a write/recover after identity is known.
/// Used by both GUI (pre-probed) and [`crate::orchestration::FlashSession::prepare`] (after probe).
#[derive(Debug)]
pub struct FirmwareOpRequest<'a> {
    pub backend: Backend,
    pub tool_path: &'a str,
    pub sdf_path: &'a str,
    pub device: &'a str,
    pub drive_is_mt1959: bool,
    pub firmware_path: &'a str,
    pub encrypted: bool,
    pub include_boot_loader: bool,
    pub recover: bool,
    pub wrong_firmware: Option<&'a str>,
    pub recovery_token: Option<&'a str>,
    pub confirm: FlashConfirm,
}

#[derive(Debug)]
pub struct PreparedFirmwareOp {
    pub plan: Option<Plan>,
    pub would_execute: bool,
}

/// Shared write/recover planning through [`command::plan_command`], the single
/// source of plan gates.
///
/// Every gate runs even when unconfirmed, so a dry-run validates the full
/// request; a missing confirmation alone yields `plan: None`.
pub fn prepare_firmware_op(req: FirmwareOpRequest<'_>) -> Result<PreparedFirmwareOp, String> {
    let would_execute = req.confirm.is_confirmed(req.device);

    let operation = if req.recover {
        let token = resolve_recovery_token(req.wrong_firmware, req.recovery_token)?;
        Operation::Recover {
            firmware_path: req.firmware_path.to_string(),
            recovery_boot_token: token,
        }
    } else {
        Operation::Write {
            firmware_path: req.firmware_path.to_string(),
            encrypted: req.encrypted,
            include_boot_loader: req.include_boot_loader,
        }
    };

    match command::plan_command(PlanRequest {
        backend: req.backend,
        tool_path: req.tool_path.to_string(),
        sdf_path: req.sdf_path.to_string(),
        drive: req.device.to_string(),
        drive_is_mt1959: req.drive_is_mt1959,
        confirmation: req.confirm.plan_confirmation(req.device),
        operation,
    }) {
        Ok(plan) => Ok(PreparedFirmwareOp {
            plan: Some(plan),
            would_execute,
        }),
        Err(PlanError::ConfirmationMismatch { .. }) if !would_execute => Ok(PreparedFirmwareOp {
            plan: None,
            would_execute: false,
        }),
        Err(e) => Err(plan_error_string(e)),
    }
}

pub(super) fn plan_error_string(e: PlanError) -> String {
    format!("cannot plan flash: {e}")
}

/// Best-effort encrypted-write detection for the probe-then-plan path: the
/// drive's probed firmware state OR the firmware file's own encryption
/// resolved by [`firmware_db::identify`]. An unreadable or oversized file
/// detects nothing.
pub(super) fn detect_encrypted_write(
    safety: &DriveSafety,
    firmware_path: &str,
    recover: bool,
) -> bool {
    if recover {
        return false;
    }
    if safety.encrypted_firmware {
        return true;
    }
    let firmware_file_encrypted = std::fs::metadata(firmware_path)
        .ok()
        .filter(|meta| meta.len() <= crate::firmware_db::MAX_FIRMWARE_BYTES)
        .and_then(|_| std::fs::read(firmware_path).ok())
        .and_then(|data| crate::firmware_db::identify(&data).encrypted);
    crate::firmware_db::encrypted_write_required(safety.encrypted_firmware, firmware_file_encrypted)
}

/// Resolve recovery boot token from either explicit value or by extracting from a firmware file.
pub fn resolve_recovery_token(
    wrong_firmware_path: Option<&str>,
    explicit_token: Option<&str>,
) -> Result<String, String> {
    if let Some(token) = explicit_token {
        return Ok(token.to_string());
    }
    if let Some(path) = wrong_firmware_path {
        let data =
            std::fs::read(path).map_err(|e| format!("cannot read wrong firmware {path}: {e}"))?;
        command::extract_recovery_boot_token(&data)
            .map_err(|e| format!("cannot extract recovery boot token: {e}"))
    } else {
        Err("--recover requires either --recovery-token or --wrong-firmware".to_string())
    }
}
