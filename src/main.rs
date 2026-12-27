#![forbid(unsafe_code)]

use sdf_flash_gui::command;
use sdf_flash_gui::drive;
use sdf_flash_gui::orchestration;
use sdf_flash_gui::process_runner::NativeRunner;
use sdf_flash_gui::sdf;

fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().any(|arg| arg == flag)
}

fn flag_value<'a>(args: &'a [String], name: &str) -> Option<&'a String> {
    args.iter()
        .position(|arg| arg == name)
        .and_then(|index| args.get(index + 1))
}

fn main() {
    let args: Vec<String> = std::env::args().collect();

    if args.len() <= 1 {
        if let Err(e) = sdf_flash_gui::gui::run() {
            eprintln!("GUI error: {e}");
            std::process::exit(1);
        }
        return;
    }

    match args[1].as_str() {
        "list" => cmd_list(),
        "info" => {
            if args.len() < 3 {
                eprintln!("Usage: sdf-flash-gui info <device>");
                std::process::exit(1);
            }
            cmd_info(&args[2]);
        }
        "dump" => {
            if args.len() < 3 {
                eprintln!("Usage: sdf-flash-gui dump <device> -o <output_dir>");
                std::process::exit(1);
            }
            let output_dir = flag_value(&args, "-o").map(String::as_str).unwrap_or(".");
            cmd_dump(&args[2], output_dir);
        }
        "flash" => {
            if args.len() < 3 || has_flag(&args, "--help") || has_flag(&args, "-h") {
                print_flash_help();
                if args.len() < 3 {
                    std::process::exit(1);
                }
                return;
            }
            cmd_flash(
                &args[2],
                FlashArgs {
                    firmware: flag_value(&args, "-i"),
                    sdf_path: flag_value(&args, "--sdf"),
                    encrypted: has_flag(&args, "--encrypted"),
                    include_boot_loader: has_flag(&args, "--include-boot-loader"),
                    recover: has_flag(&args, "--recover"),
                    wrong_firmware: flag_value(&args, "--wrong-firmware"),
                    recovery_token: flag_value(&args, "--recovery-token"),
                    confirm: has_flag(&args, "--confirm"),
                },
            );
        }
        "sdf-info" => {
            let file = args
                .iter()
                .position(|a| a == "--file" || a == "-f")
                .and_then(|i| args.get(i + 1));
            match file {
                Some(f) => cmd_sdf_info(f),
                None => {
                    eprintln!("Usage: sdf-flash-gui sdf-info --file <sdf.bin>");
                    std::process::exit(1);
                }
            }
        }
        "--help" | "-h" | "help" => print_help(),
        other => {
            eprintln!("Unknown command: {other}");
            print_help();
            std::process::exit(1);
        }
    }
}

fn print_help() {
    println!(
        "{} — Cross-platform SDFtool GUI",
        sdf_flash_gui::branding::DISPLAY_NAME
    );
    println!();
    println!("USAGE:");
    println!("  sdf-flash-gui                        Launch GUI");
    println!("  sdf-flash-gui list                   List optical drives");
    println!("  sdf-flash-gui info <device>          Show drive info");
    println!("  sdf-flash-gui dump <device> -o DIR   Dump firmware");
    println!("  sdf-flash-gui flash <device> -i FW   Flash firmware (dry-run)");
    println!("  sdf-flash-gui sdf-info --file FILE   Parse SDF0 container");
    println!();
    println!("OPTIONS:");
    println!("  -i <file>          Firmware image path");
    println!("  -o <dir>           Output directory");
    println!("  --confirm          Confirm flash operation");
    println!("  --file <file>      SDF0 container path");
    println!();
    println!("Run 'sdf-flash-gui flash --help' for flash-specific options.");
}

fn print_flash_help() {
    println!("USAGE: sdf-flash-gui flash <device> -i <firmware> [options]");
    println!();
    println!("OPTIONS:");
    println!("  -i <file>                  Firmware image path (required)");
    println!("  --sdf <file>               Path to sdf.bin (auto-detected if omitted)");
    println!("  --encrypted                Use encrypted rawflash mode");
    println!("  --include-boot-loader      Use full boot-loader rawflash mode");
    println!("  --recover                  Recovery flash mode");
    println!("  --wrong-firmware <file>    Extract recovery boot token from file");
    println!("  --recovery-token <token>   16-byte recovery boot token");
    println!("  --confirm                  Confirm and execute (otherwise dry-run)");
}

fn find_backend() -> (command::Backend, String) {
    drive::find_backend(command::Backend::SdfTool).unwrap_or_else(|| {
        eprintln!("ERROR: sdftool or makemkvcon not found. Install MakeMKV or sdftool.");
        std::process::exit(1);
    })
}

fn cmd_list() {
    let (backend, path) = find_backend();
    let mut drives = match orchestration::run_list_backend_with(backend, &path, &NativeRunner, None)
    {
        Ok(out) => drive::parse_drive_list(&out.stdout),
        Err(e) => {
            eprintln!("WARNING: backend list failed: {e}");
            Vec::new()
        }
    };

    if drives.is_empty() {
        drives = drive::enumerate_drives();
    }

    if drives.is_empty() {
        println!("No optical drives detected.");
        return;
    }

    println!("Optical Drives:");
    for d in &drives {
        if d.vendor.is_empty() {
            println!("  {}", d.device);
        } else {
            print!("  {} {} {} ({})", d.device, d.vendor, d.product, d.revision);
            if !d.serial.is_empty() {
                print!(" serial={}", d.serial);
            }
            if !d.firmware_date.is_empty() {
                print!(" fw-date={}", d.firmware_date_display());
            }
            println!();
        }
    }
}

fn cmd_info(device: &str) {
    let (backend, path) = find_backend();
    match orchestration::probe_drive(backend, &path, device) {
        Ok(probe) => {
            print!("{}", probe.output);
            if !probe.output.is_empty() {
                println!();
            }
            println!("Platform: MT1959={}", probe.safety.mt1959);
            println!("Encrypted firmware: {}", probe.safety.encrypted_firmware);
            println!("LibreDrive: {:?}", probe.safety.libredrive);
            if let Some(prefix) = probe.safety.firmware_date_prefix {
                println!("Firmware date prefix: {prefix}");
            }
            if let Some(mode) = probe.safety.mtk_mode {
                println!("MTK mode: {mode}");
            }
            if !probe.identity.vendor.is_empty() || !probe.identity.model.is_empty() {
                println!(
                    "Identity: {} {} {}",
                    probe.identity.vendor, probe.identity.model, probe.identity.revision
                );
            }
        }
        Err(e) => eprintln!("ERROR: {e}"),
    }
}

fn validate_output_dir(path: &str) -> Result<(), String> {
    let p = std::path::Path::new(path);
    if !p.exists() {
        return Err(format!("output directory does not exist: {path}"));
    }
    if !p.is_dir() {
        return Err(format!("output path is not a directory: {path}"));
    }
    let probe = p.join(".sdf-flash-gui-write-test");
    std::fs::write(&probe, b"").map_err(|e| format!("output directory is not writable: {e}"))?;
    let _ = std::fs::remove_file(probe);
    Ok(())
}

fn cmd_dump(device: &str, output_dir: &str) {
    if let Err(e) = validate_output_dir(output_dir) {
        eprintln!("ERROR: {e}");
        std::process::exit(1);
    }
    let (backend, path) = find_backend();
    let sdf_path = drive::find_sdf_bin();
    match orchestration::run_dump(backend, &path, &sdf_path, device, output_dir) {
        Ok(()) => println!("Firmware dumped to {output_dir}"),
        Err(e) => {
            eprintln!("ERROR: {e}");
            std::process::exit(1);
        }
    }
}

struct FlashArgs<'a> {
    firmware: Option<&'a String>,
    sdf_path: Option<&'a String>,
    encrypted: bool,
    include_boot_loader: bool,
    recover: bool,
    wrong_firmware: Option<&'a String>,
    recovery_token: Option<&'a String>,
    confirm: bool,
}

fn cmd_flash(device: &str, args: FlashArgs<'_>) {
    let firmware = match args.firmware {
        Some(f) => f.as_str(),
        None => {
            eprintln!("ERROR: -i <firmware> is required");
            std::process::exit(1);
        }
    };

    let (backend, path) = find_backend();
    let sdf_path_owned;
    let sdf_path = match args.sdf_path.map(String::as_str) {
        Some(p) => p,
        None => {
            sdf_path_owned = drive::find_sdf_bin();
            sdf_path_owned.as_str()
        }
    };
    let session = match orchestration::FlashSession::prepare(orchestration::FlashSessionRequest {
        backend,
        tool_path: &path,
        sdf_path,
        device,
        firmware_path: firmware,
        encrypted: args.encrypted,
        include_boot_loader: args.include_boot_loader,
        recover: args.recover,
        wrong_firmware: args.wrong_firmware.map(String::as_str),
        recovery_token: args.recovery_token.map(String::as_str),
        confirm: if args.confirm {
            orchestration::FlashConfirm::Flag
        } else {
            orchestration::FlashConfirm::None
        },
    }) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    };

    if !args.confirm {
        println!("Dry-run complete. Add --confirm to proceed.");
        std::process::exit(1);
    }

    match session.execute() {
        Ok(()) => println!("Flash completed successfully."),
        Err(e) => {
            eprintln!("ERROR: {e}");
            std::process::exit(1);
        }
    }
}

fn cmd_sdf_info(file: &str) {
    match sdf::parse_sdf0_file(std::path::Path::new(file)) {
        Ok(container) => print!("{}", sdf::format_container_cli(&container, file)),
        Err(e) => {
            eprintln!("ERROR: {e}");
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{flag_value, has_flag};

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_string()).collect()
    }

    #[test]
    fn has_flag_matches_exact_argument() {
        let argv = args(&["sdf-flash-gui", "flash", "/dev/sr0", "--confirm"]);
        assert!(has_flag(&argv, "--confirm"));
        assert!(!has_flag(&argv, "--recover"));
    }

    #[test]
    fn has_flag_requires_exact_argument() {
        let argv = args(&["flash", "--wrong-firmware", "--confirm"]);
        assert!(!has_flag(&argv, "--wrong"));
        assert!(!has_flag(&argv, "confirm"));
    }

    #[test]
    fn flag_value_returns_following_argument() {
        let argv = args(&["flash", "/dev/sr0", "-i", "firmware.bin", "--confirm"]);
        assert_eq!(
            flag_value(&argv, "-i").map(String::as_str),
            Some("firmware.bin")
        );
    }

    #[test]
    fn flag_value_returns_none_without_following_argument() {
        let argv = args(&["flash", "/dev/sr0", "-i"]);
        assert!(flag_value(&argv, "-i").is_none());
        assert!(flag_value(&argv, "--sdf").is_none());
    }
}
