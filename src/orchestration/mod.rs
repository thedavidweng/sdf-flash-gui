mod exec;
mod plan;

pub use exec::{
    execute_command, execute_command_with, probe_drive, probe_drive_with, probe_from_output,
    run_dump, run_list_backend_with, run_streaming_with, BackendOpError, FlashSession,
    FlashSessionRequest, ProbeResult,
};
pub use plan::{
    parse_progress_percent, plan_read, prepare_firmware_op, resolve_recovery_token,
    FirmwareOpRequest, FlashConfirm, PreparedFirmwareOp,
};

#[cfg(test)]
use crate::command::{self, PlanError};
#[cfg(test)]
use crate::process::ProcessRunner;
#[cfg(test)]
use exec::map_run_outcome;
#[cfg(test)]
use plan::{detect_encrypted_write, plan_error_string};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drive::DriveIdentity;
    use crate::test_support::FakeRunner;

    fn test_identity() -> DriveIdentity {
        DriveIdentity {
            vendor: "HL-DT-ST".into(),
            model: "BU40N".into(),
            revision: "1.03".into(),
        }
    }

    #[test]
    fn resolve_recovery_token_explicit() {
        let token = resolve_recovery_token(None, Some("ABCDEFGHIJKLMNOP")).unwrap();
        assert_eq!(token, "ABCDEFGHIJKLMNOP");
    }

    #[test]
    fn resolve_recovery_token_missing_both() {
        let err = resolve_recovery_token(None, None).unwrap_err();
        assert!(err.contains("--recover"));
    }

    #[test]
    fn resolve_recovery_token_from_file() {
        let dir = std::env::temp_dir().join("sdf_flash_test_token");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("wrong_fw.bin");
        let mut data = vec![0u8; 12_288 + 16];
        data[12_288..12_304].copy_from_slice(b"ABCDEFGHIJKLMNOP");
        std::fs::write(&file, &data).unwrap();

        let token = resolve_recovery_token(Some(&file.to_string_lossy()), None).unwrap();
        assert_eq!(token, "ABCDEFGHIJKLMNOP");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn resolve_recovery_token_from_file_not_found() {
        let err = resolve_recovery_token(Some("/nonexistent/fw.bin"), None).unwrap_err();
        assert!(err.contains("cannot read wrong firmware"));
    }

    #[test]
    fn probe_drive_parses_mock_output() {
        let runner = FakeRunner::stdout(
            "Drive platform: MT1959\nVendor: HL-DT-ST\nProduct: BU40N\nRevision: 1.03\n",
        );
        let probe = probe_drive_with(
            crate::command::Backend::SdfTool,
            "/mock/sdftool",
            "/dev/sr0",
            &runner,
            None,
        )
        .expect("probe");
        assert!(probe.safety.mt1959);
        assert_eq!(probe.identity.vendor, "HL-DT-ST");
        assert_eq!(probe.identity.model, "BU40N");
    }

    #[test]
    fn native_wrappers_map_spawn_errors() {
        let err = expect_error_string(probe_drive(
            crate::command::Backend::SdfTool,
            "/nonexistent/sdftool_coverage_probe_xyz",
            "/dev/sr0",
        ));
        assert!(
            err.contains("cannot probe") || err.contains("failed"),
            "err={err}"
        );

        let out_dir =
            std::env::temp_dir().join(format!("sdf_flash_dump_err_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&out_dir);
        let err = expect_error_string(run_dump(
            crate::command::Backend::SdfTool,
            "/nonexistent/sdftool_coverage_dump_xyz",
            "",
            "/dev/sr0",
            &out_dir.to_string_lossy(),
        ));
        let _ = std::fs::remove_dir_all(&out_dir);
        assert!(err.contains("failed") || !err.is_empty(), "err={err}");

        let cmd = crate::command::Command {
            program: "definitely_not_a_real_command_xyz_12345".into(),
            args: vec![],
        };
        assert!(!expect_error_string(execute_command(&cmd)).is_empty());
    }

    #[test]
    fn run_list_backend_success() {
        let runner = FakeRunner::stdout("0:/dev/sr0 HL-DT-ST BU40N 1.03\n");
        let out = run_list_backend_with(
            crate::command::Backend::SdfTool,
            "/mock/sdftool",
            &runner,
            None,
        )
        .expect("list");
        assert!(out.stdout.contains("/dev/sr0") || out.combined().contains("/dev/sr0"));
    }

    #[test]
    fn run_dump_with_mock_tool() {
        let runner = FakeRunner::stdout("");
        let out_dir = std::env::temp_dir().join(format!(
            "sdf_flash_dump_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&out_dir).unwrap();
        let plan = plan_read(
            crate::command::Backend::SdfTool,
            "/mock/sdftool",
            "",
            "/dev/sr0",
            &out_dir.to_string_lossy(),
            true,
        )
        .expect("plan dump");
        execute_command_with(&runner, &plan.command).expect("dump");
        let _ = std::fs::remove_dir_all(&out_dir);
    }

    #[test]
    fn execute_command_success() {
        let cmd = crate::command::Command {
            program: "echo".into(),
            args: vec!["ok".into()],
        };
        execute_command(&cmd).expect("echo should succeed");
    }

    #[test]
    fn execute_command_failure() {
        let cmd = crate::command::Command {
            program: "sh".into(),
            args: vec!["-c".into(), "exit 7".into()],
        };
        assert!(execute_command(&cmd).is_err());
    }

    #[test]
    fn plan_error_string_formats_plan_errors() {
        let msg = plan_error_string(PlanError::MissingFirmware);
        assert!(msg.starts_with("cannot plan flash:"));
        assert!(msg.contains("firmware"));
    }

    #[test]
    fn flash_session_execute_without_plan() {
        let session = FlashSession {
            probe: ProbeResult {
                safety: crate::drive::DriveSafety {
                    mt1959: true,
                    mt1939: false,
                    encrypted_firmware: false,
                    firmware_date_prefix: None,
                    mtk_mode: None,
                    libredrive: crate::drive::LibreDriveStatus::Unknown,
                    sdf_version: None,
                },
                identity: test_identity(),
                output: String::new(),
            },
            plan: None,
            would_execute: false,
        };
        let err = session.execute().unwrap_err();
        assert!(err.contains("no plan to execute"));
    }

    #[test]
    fn flash_session_prepare_rejects_encrypted_and_bootloader() {
        let runner = FakeRunner::stdout(mt1959_probe_stdout());
        let err = FlashSession::prepare_with(
            FlashSessionRequest {
                backend: crate::command::Backend::SdfTool,
                tool_path: "/mock/sdftool",
                sdf_path: "",
                device: "/dev/sr0",
                firmware_path: "/tmp/fw.bin",
                encrypted: true,
                include_boot_loader: true,
                recover: false,
                wrong_firmware: None,
                recovery_token: None,
                confirm: FlashConfirm::None,
            },
            &runner,
            None,
        )
        .unwrap_err();
        assert!(err.contains("cannot be combined"));
    }

    #[test]
    fn backend_op_error_display() {
        assert_eq!(BackendOpError::Failed("boom".into()).to_string(), "boom");
        assert_eq!(BackendOpError::Cancelled.to_string(), "operation cancelled");
        assert!(BackendOpError::NeedsForceKill
            .to_string()
            .contains("force kill"));
    }

    #[test]
    fn flash_confirm_flag_and_typed() {
        assert!(!FlashConfirm::None.is_confirmed("/dev/sr0"));
        assert!(FlashConfirm::Flag.is_confirmed("/dev/sr0"));
        assert!(FlashConfirm::Typed("FLASH /dev/sr0".into()).is_confirmed("/dev/sr0"));
        assert!(!FlashConfirm::Typed("nope".into()).is_confirmed("/dev/sr0"));
        assert_eq!(FlashConfirm::None.plan_confirmation("/dev/sr0"), "");
        assert_eq!(
            FlashConfirm::Flag.plan_confirmation("/dev/sr0"),
            command::required_flash_confirmation("/dev/sr0")
        );
        assert_eq!(
            FlashConfirm::Typed("FLASH /dev/sr0".into()).plan_confirmation("/dev/sr0"),
            "FLASH /dev/sr0"
        );
    }

    fn mt1959_probe_stdout() -> &'static str {
        "Drive platform: MT1959\nVendor: HL-DT-ST\nProduct: BU40N\nRevision: 1.03\n"
    }

    fn assert_cancel_and_force_kill<T>(run: impl Fn(&FakeRunner) -> Result<T, BackendOpError>) {
        let cancelled = FakeRunner::cancelled();
        assert!(matches!(run(&cancelled), Err(BackendOpError::Cancelled)));
        let force = FakeRunner::needs_force_kill();
        assert!(matches!(run(&force), Err(BackendOpError::NeedsForceKill)));
    }

    fn expect_error_string<T>(result: Result<T, String>) -> String {
        match result {
            Ok(_) => panic!("expected error"),
            Err(err) => err,
        }
    }

    #[test]
    fn probe_drive_with_empty_failure_output() {
        let runner = FakeRunner::exit(1, "", "");
        let err = probe_drive_with(
            crate::command::Backend::SdfTool,
            "/usr/bin/sdftool",
            "/dev/sr0",
            &runner,
            None,
        )
        .unwrap_err();
        assert!(matches!(err, BackendOpError::Failed(ref m) if m.contains("probe command failed")));
    }

    #[test]
    fn probe_drive_with_cancelled_and_force_kill() {
        assert_cancel_and_force_kill(|runner| {
            probe_drive_with(
                crate::command::Backend::SdfTool,
                "/usr/bin/sdftool",
                "/dev/sr0",
                runner,
                None,
            )
        });
    }

    #[test]
    fn execute_command_with_cancel_outcomes() {
        let cmd = crate::command::Command {
            program: "echo".into(),
            args: vec![],
        };
        assert_cancel_and_force_kill(|runner| execute_command_with(runner, &cmd));
        let failed = FakeRunner::exit(1, "nope", "");
        assert_eq!(
            execute_command_with(&failed, &cmd).unwrap_err().to_string(),
            "nope"
        );
    }

    #[test]
    fn run_list_backend_with_typed_errors() {
        assert_cancel_and_force_kill(|runner| {
            run_list_backend_with(
                crate::command::Backend::SdfTool,
                "/usr/bin/sdftool",
                runner,
                None,
            )
        });
        let spawn_err = FakeRunner::spawn_error("boom");
        assert!(matches!(
            run_list_backend_with(
                crate::command::Backend::SdfTool,
                "/usr/bin/sdftool",
                &spawn_err,
                None,
            ),
            Err(BackendOpError::Failed(ref m)) if m == "boom"
        ));
        let _ = spawn_err.run_command_streaming("x", &[], &|_| {}, None);
    }

    #[test]
    fn prepare_firmware_op_requires_confirm() {
        let prepared = prepare_firmware_op(FirmwareOpRequest {
            backend: crate::command::Backend::SdfTool,
            tool_path: "/usr/bin/sdftool",
            sdf_path: "",
            device: "/dev/sr0",
            drive_is_mt1959: true,
            firmware_path: "/tmp/fw.bin",
            encrypted: false,
            include_boot_loader: false,
            recover: false,
            wrong_firmware: None,
            recovery_token: None,
            confirm: FlashConfirm::None,
        })
        .expect("prepare");
        assert!(!prepared.would_execute);
        assert!(prepared.plan.is_none());
    }

    #[test]
    fn prepare_firmware_op_with_flag_plans() {
        let prepared = prepare_firmware_op(FirmwareOpRequest {
            backend: crate::command::Backend::SdfTool,
            tool_path: "/usr/bin/sdftool",
            sdf_path: "",
            device: "/dev/sr0",
            drive_is_mt1959: true,
            firmware_path: "/tmp/fw.bin",
            encrypted: false,
            include_boot_loader: false,
            recover: false,
            wrong_firmware: None,
            recovery_token: None,
            confirm: FlashConfirm::Flag,
        })
        .expect("prepare");
        assert!(prepared.would_execute);
        assert!(prepared.plan.is_some());
    }

    #[test]
    fn probe_from_output_detects_libredrive() {
        let probe = probe_from_output(
            "/dev/sr0",
            "SDF.bin version: 0x00A6\n\nDrive Specific SDF present\n",
        );
        assert_eq!(
            probe.safety.libredrive,
            crate::drive::LibreDriveStatus::Enabled
        );
        assert_eq!(probe.safety.sdf_version.as_deref(), Some("0x00A6"));
    }

    #[test]
    fn probe_from_output_no_libredrive_when_absent() {
        let probe = probe_from_output(
            "/dev/sr0",
            "SDF.bin version: 0x00A6\n\nDrive Specific SDF not present\n",
        );
        assert_ne!(
            probe.safety.libredrive,
            crate::drive::LibreDriveStatus::Enabled
        );
    }

    #[test]
    fn prepare_firmware_op_rejects_non_mt1959() {
        let err = prepare_firmware_op(FirmwareOpRequest {
            backend: crate::command::Backend::SdfTool,
            tool_path: "/usr/bin/sdftool",
            sdf_path: "",
            device: "/dev/sr0",
            drive_is_mt1959: false,
            firmware_path: "/tmp/fw.bin",
            encrypted: false,
            include_boot_loader: false,
            recover: false,
            wrong_firmware: None,
            recovery_token: None,
            confirm: FlashConfirm::Flag,
        })
        .unwrap_err();
        assert!(err.contains("MT1959"));
    }

    #[test]
    fn prepare_firmware_op_dry_run_validates_missing_firmware() {
        let err = prepare_firmware_op(FirmwareOpRequest {
            backend: crate::command::Backend::SdfTool,
            tool_path: "/usr/bin/sdftool",
            sdf_path: "",
            device: "/dev/sr0",
            drive_is_mt1959: true,
            firmware_path: "",
            encrypted: false,
            include_boot_loader: false,
            recover: false,
            wrong_firmware: None,
            recovery_token: None,
            confirm: FlashConfirm::None,
        })
        .unwrap_err();
        assert!(err.contains("firmware path is required"));
    }

    #[test]
    fn prepare_firmware_op_dry_run_validates_recovery_token() {
        let err = prepare_firmware_op(FirmwareOpRequest {
            backend: crate::command::Backend::SdfTool,
            tool_path: "/usr/bin/sdftool",
            sdf_path: "",
            device: "/dev/sr0",
            drive_is_mt1959: true,
            firmware_path: "/tmp/fw.bin",
            encrypted: false,
            include_boot_loader: false,
            recover: true,
            wrong_firmware: None,
            recovery_token: Some("short"),
            confirm: FlashConfirm::None,
        })
        .unwrap_err();
        assert!(err.contains("16 printable ASCII"));
    }

    #[test]
    fn prepare_firmware_op_mode_conflict() {
        let err = prepare_firmware_op(FirmwareOpRequest {
            backend: crate::command::Backend::SdfTool,
            tool_path: "/usr/bin/sdftool",
            sdf_path: "",
            device: "/dev/sr0",
            drive_is_mt1959: true,
            firmware_path: "/tmp/fw.bin",
            encrypted: true,
            include_boot_loader: true,
            recover: false,
            wrong_firmware: None,
            recovery_token: None,
            confirm: FlashConfirm::Flag,
        })
        .unwrap_err();
        assert!(err.contains("cannot be combined"));
    }

    #[test]
    fn prepare_firmware_op_recover_with_token() {
        let prepared = prepare_firmware_op(FirmwareOpRequest {
            backend: crate::command::Backend::SdfTool,
            tool_path: "/usr/bin/sdftool",
            sdf_path: "",
            device: "/dev/sr0",
            drive_is_mt1959: true,
            firmware_path: "/tmp/fw.bin",
            encrypted: false,
            include_boot_loader: false,
            recover: true,
            wrong_firmware: None,
            recovery_token: Some("ABCDEFGHIJKLMNOP"),
            confirm: FlashConfirm::Flag,
        })
        .expect("recover prepare");
        assert!(prepared.would_execute);
        assert!(prepared.plan.is_some());
    }

    #[test]
    fn flash_session_prepare_respects_confirm() {
        let runner = FakeRunner::stdout(mt1959_probe_stdout());
        let session = FlashSession::prepare_with(
            FlashSessionRequest {
                backend: crate::command::Backend::SdfTool,
                tool_path: "/mock/sdftool",
                sdf_path: "",
                device: "/dev/sr0",
                firmware_path: "/tmp/fw.bin",
                encrypted: false,
                include_boot_loader: false,
                recover: false,
                wrong_firmware: None,
                recovery_token: None,
                confirm: FlashConfirm::Flag,
            },
            &runner,
            None,
        )
        .expect("prepare should succeed");
        assert!(session.probe.safety.mt1959);
        assert!(session.would_execute);
        assert!(session.plan.is_some());
    }

    #[test]
    fn flash_session_prepare_rejects_non_mt1959() {
        let runner = FakeRunner::stdout("Vendor: Old\nProduct: Drive\n");
        let err = FlashSession::prepare_with(
            FlashSessionRequest {
                backend: crate::command::Backend::SdfTool,
                tool_path: "/mock/sdftool",
                sdf_path: "",
                device: "/dev/sr0",
                firmware_path: "/tmp/fw.bin",
                encrypted: false,
                include_boot_loader: false,
                recover: false,
                wrong_firmware: None,
                recovery_token: None,
                confirm: FlashConfirm::None,
            },
            &runner,
            None,
        )
        .unwrap_err();
        assert!(err.contains("MT1959"));
    }

    fn temp_firmware_file(name: &str, date_stamp: &[u8]) -> std::path::PathBuf {
        let path =
            std::env::temp_dir().join(format!("sdf_flash_enc_{}_{}", std::process::id(), name));
        let mut data = vec![0u8; 4096];
        data[100..100 + date_stamp.len()].copy_from_slice(date_stamp);
        std::fs::write(&path, &data).unwrap();
        path
    }

    #[test]
    fn flash_session_detects_encrypted_firmware_file() {
        let fw = temp_firmware_file("file_enc", b"212005070917");
        let runner = FakeRunner::stdout(mt1959_probe_stdout());
        let session = FlashSession::prepare_with(
            FlashSessionRequest {
                backend: crate::command::Backend::SdfTool,
                tool_path: "/mock/sdftool",
                sdf_path: "",
                device: "/dev/sr0",
                firmware_path: &fw.to_string_lossy(),
                encrypted: false,
                include_boot_loader: false,
                recover: false,
                wrong_firmware: None,
                recovery_token: None,
                confirm: FlashConfirm::Flag,
            },
            &runner,
            None,
        )
        .expect("prepare");
        let _ = std::fs::remove_file(&fw);
        let plan = session.plan.expect("plan");
        assert!(plan.command.args.contains(&"enc".to_string()));
    }

    #[test]
    fn flash_session_detects_encrypted_drive_from_probe() {
        let runner = FakeRunner::stdout(
            "Drive platform: MT1959\nfirmware 212005070917\nVendor: HL-DT-ST\nProduct: BU40N\n",
        );
        let session = FlashSession::prepare_with(
            FlashSessionRequest {
                backend: crate::command::Backend::SdfTool,
                tool_path: "/mock/sdftool",
                sdf_path: "",
                device: "/dev/sr0",
                firmware_path: "/nonexistent/fw.bin",
                encrypted: false,
                include_boot_loader: false,
                recover: false,
                wrong_firmware: None,
                recovery_token: None,
                confirm: FlashConfirm::Flag,
            },
            &runner,
            None,
        )
        .expect("prepare");
        assert!(session.probe.safety.encrypted_firmware);
        let plan = session.plan.expect("plan");
        assert!(plan.command.args.contains(&"enc".to_string()));
    }

    #[test]
    fn flash_session_unreadable_firmware_stays_plain() {
        let runner = FakeRunner::stdout(mt1959_probe_stdout());
        let session = FlashSession::prepare_with(
            FlashSessionRequest {
                backend: crate::command::Backend::SdfTool,
                tool_path: "/mock/sdftool",
                sdf_path: "",
                device: "/dev/sr0",
                firmware_path: "/nonexistent/fw.bin",
                encrypted: false,
                include_boot_loader: false,
                recover: false,
                wrong_firmware: None,
                recovery_token: None,
                confirm: FlashConfirm::Flag,
            },
            &runner,
            None,
        )
        .expect("prepare");
        let plan = session.plan.expect("plan");
        assert!(!plan.command.args.contains(&"enc".to_string()));
    }

    #[test]
    fn flash_session_skips_detection_for_oversized_firmware() {
        let path = std::env::temp_dir().join(format!(
            "sdf_flash_oversized_cli_{}.bin",
            std::process::id()
        ));
        let f = std::fs::File::create(&path).unwrap();
        f.set_len(crate::firmware_db::MAX_FIRMWARE_BYTES + 1)
            .unwrap();
        drop(f);
        let runner = FakeRunner::stdout(mt1959_probe_stdout());
        let session = FlashSession::prepare_with(
            FlashSessionRequest {
                backend: crate::command::Backend::SdfTool,
                tool_path: "/mock/sdftool",
                sdf_path: "",
                device: "/dev/sr0",
                firmware_path: &path.to_string_lossy(),
                encrypted: false,
                include_boot_loader: false,
                recover: false,
                wrong_firmware: None,
                recovery_token: None,
                confirm: FlashConfirm::Flag,
            },
            &runner,
            None,
        )
        .expect("prepare");
        let _ = std::fs::remove_file(&path);
        let plan = session.plan.expect("plan");
        assert!(!plan.command.args.contains(&"enc".to_string()));
    }

    #[test]
    fn flash_session_encrypted_file_conflicts_with_bootloader() {
        let fw = temp_firmware_file("file_enc_boot", b"212005070917");
        let runner = FakeRunner::stdout(mt1959_probe_stdout());
        let err = FlashSession::prepare_with(
            FlashSessionRequest {
                backend: crate::command::Backend::SdfTool,
                tool_path: "/mock/sdftool",
                sdf_path: "",
                device: "/dev/sr0",
                firmware_path: &fw.to_string_lossy(),
                encrypted: false,
                include_boot_loader: true,
                recover: false,
                wrong_firmware: None,
                recovery_token: None,
                confirm: FlashConfirm::Flag,
            },
            &runner,
            None,
        )
        .unwrap_err();
        let _ = std::fs::remove_file(&fw);
        assert!(err.contains("cannot be combined"));
    }

    #[test]
    fn run_list_backend_failure() {
        let runner = FakeRunner::exit(1, "", "mock fail");
        let err = run_list_backend_with(
            crate::command::Backend::SdfTool,
            "/mock/sdftool",
            &runner,
            None,
        )
        .err()
        .expect("list should fail");
        assert!(matches!(err, BackendOpError::Failed(_)));
    }

    fn test_safety(encrypted_firmware: bool) -> crate::drive::DriveSafety {
        crate::drive::DriveSafety {
            mt1959: true,
            mt1939: false,
            encrypted_firmware,
            firmware_date_prefix: None,
            mtk_mode: None,
            libredrive: crate::drive::LibreDriveStatus::Unknown,
            sdf_version: None,
        }
    }

    #[test]
    fn map_run_outcome_maps_terminal_outcomes() {
        let cmd = crate::command::Command {
            program: "echo".into(),
            args: vec![],
        };
        assert_cancel_and_force_kill(|runner| {
            let outcome = runner.run_command(&cmd.program, &cmd.args, None);
            map_run_outcome(outcome, |_| Ok(()))
        });

        let failed = FakeRunner::exit(3, "out", "err");
        let outcome = failed.run_command(&cmd.program, &cmd.args, None);
        match map_run_outcome(outcome, |out| {
            assert!(!out.success());
            Ok(out.combined())
        }) {
            Ok(combined) => assert!(combined.contains("out") || combined.contains("err")),
            Err(e) => panic!("expected completed outcome, got {e}"),
        }
    }

    #[test]
    fn detect_encrypted_write_short_circuits_encrypted_drive() {
        let safety = test_safety(true);
        assert!(detect_encrypted_write(
            &safety,
            "/nonexistent/firmware_xyz.bin",
            false
        ));
    }

    #[test]
    fn detect_encrypted_write_plain_drive_unreadable_file() {
        let safety = test_safety(false);
        assert!(!detect_encrypted_write(
            &safety,
            "/nonexistent/firmware_xyz.bin",
            false
        ));
    }

    #[test]
    fn detect_encrypted_write_skips_recover() {
        let safety = test_safety(true);
        assert!(!detect_encrypted_write(&safety, "/any/path.bin", true));
    }

    #[test]
    fn flash_session_prepare_recover_operation() {
        let runner = FakeRunner::stdout(mt1959_probe_stdout());
        let session = FlashSession::prepare_with(
            FlashSessionRequest {
                backend: crate::command::Backend::SdfTool,
                tool_path: "/mock/sdftool",
                sdf_path: "",
                device: "/dev/sr0",
                firmware_path: "/tmp/fw.bin",
                encrypted: false,
                include_boot_loader: false,
                recover: true,
                wrong_firmware: None,
                recovery_token: Some("ABCDEFGHIJKLMNOP"),
                confirm: FlashConfirm::Flag,
            },
            &runner,
            None,
        )
        .expect("recover prepare");
        assert!(session.plan.is_some());
        assert!(session.would_execute);
    }

    #[test]
    fn flash_session_execute_with_plan() {
        let runner = FakeRunner::stdout(mt1959_probe_stdout());
        let session = FlashSession::prepare_with(
            FlashSessionRequest {
                backend: crate::command::Backend::SdfTool,
                tool_path: "/mock/sdftool",
                sdf_path: "",
                device: "/dev/sr0",
                firmware_path: "/tmp/fw.bin",
                encrypted: false,
                include_boot_loader: false,
                recover: false,
                wrong_firmware: None,
                recovery_token: None,
                confirm: FlashConfirm::Flag,
            },
            &runner,
            None,
        )
        .expect("prepare");
        session.execute_with(&runner).expect("execute");
    }

    #[test]
    fn parses_prgv() {
        assert_eq!(parse_progress_percent("PRGV:50,100,0"), Some(50.0));
        assert_eq!(parse_progress_percent("PRGV:100,100,0"), Some(100.0));
    }

    #[test]
    fn parses_percent_suffix() {
        assert_eq!(parse_progress_percent("Progress: 42%"), Some(42.0));
        assert_eq!(
            parse_progress_percent("100% Operation finished"),
            Some(100.0)
        );
    }

    #[test]
    fn ignores_non_progress() {
        assert_eq!(parse_progress_percent("MSG:1005,0,2"), None);
    }

    #[test]
    fn prgv_format() {
        assert_eq!(parse_progress_percent("PRGV:50,100"), Some(50.0));
        assert_eq!(parse_progress_percent("PRGV:0,100"), Some(0.0));
        assert_eq!(parse_progress_percent("PRGV:100,100"), Some(100.0));
    }

    #[test]
    fn prgv_format_partial() {
        let p = parse_progress_percent("PRGV:33,99").unwrap();
        assert!((p - 33.33).abs() < 0.1);
    }

    #[test]
    fn percent_format() {
        assert_eq!(parse_progress_percent("42%"), Some(42.0));
        assert_eq!(parse_progress_percent("Progress: 75%"), Some(75.0));
        assert_eq!(parse_progress_percent("100%"), Some(100.0));
    }

    #[test]
    fn no_progress() {
        assert_eq!(parse_progress_percent("some random text"), None);
        assert_eq!(parse_progress_percent(""), None);
    }

    #[test]
    fn prgv_zero_total_clamps() {
        assert_eq!(parse_progress_percent("PRGV:0,0"), None);
    }

    #[test]
    fn parse_progress_percent_prgv_partial() {
        assert_eq!(parse_progress_percent("PRGV:50"), None);
    }

    #[test]
    fn parse_progress_percent_prgv_over_100() {
        let p = parse_progress_percent("PRGV:200,100").unwrap();
        assert!((p - 100.0).abs() < 0.01);
    }

    #[test]
    fn parse_progress_percent_prgv_negative() {
        let p = parse_progress_percent("PRGV:-10,100").unwrap();
        assert!((p - 0.0).abs() < 0.01);
    }

    #[test]
    fn parse_progress_percent_multiple_percent_signs() {
        assert_eq!(parse_progress_percent("10% then 90%"), Some(90.0));
    }

    #[test]
    fn parse_progress_percent_no_digits_before_percent() {
        assert_eq!(parse_progress_percent("%"), None);
    }
}
