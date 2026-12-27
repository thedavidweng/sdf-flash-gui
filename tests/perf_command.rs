use sdf_flash_gui::command::{
    confirmation_matches, format_command, plan_command, Backend, Command, Operation, PlanRequest,
};
use sdf_flash_gui::drive::Drive;
use sdf_flash_gui::firmware_db;
use sdf_flash_gui::platform::{classify_drive, DriveFormFactor};
use sdf_flash_gui::warnings::flash_warnings;
use std::hint::black_box;
use std::time::Instant;

fn bench<F, R>(label: &str, iterations: usize, mut f: F)
where
    F: FnMut() -> R,
{
    let mut best = f64::MAX;
    for _ in 0..3 {
        let started = Instant::now();
        for _ in 0..iterations {
            black_box(f());
        }
        let per_iter = started.elapsed().as_nanos() as f64 / iterations as f64;
        best = best.min(per_iter);
    }
    println!("{label}: {best:.2} ns/iter (best of 3 x {iterations} iters)");
}

fn write_request() -> PlanRequest {
    PlanRequest {
        backend: Backend::SdfTool,
        tool_path: "sdftool64.exe".into(),
        sdf_path: "sdf.bin".into(),
        drive: "/dev/sr0".into(),
        drive_is_mt1959: true,
        confirmation: "FLASH /dev/sr0".into(),
        operation: Operation::Write {
            firmware_path: "firmware.bin".into(),
            encrypted: false,
            include_boot_loader: true,
        },
    }
}

fn warning_fixture() -> (Drive, firmware_db::ResolvedFirmware) {
    let drive = Drive {
        device: "/dev/sr0".into(),
        vendor: "HL-DT-ST".into(),
        product: "BD-RE BP50NB40".into(),
        revision: "9.99".into(),
        ..Default::default()
    };
    let data = [0u8; 4096];
    let mut resolved = firmware_db::identify(&data);
    resolved.identification.known = firmware_db::KNOWN_FIRMWARES
        .iter()
        .find(|known| known.model == "BW-16D1HT");
    resolved.model = Some("BW-16D1HT".into());
    (drive, resolved)
}

#[test]
#[ignore]
fn perf_command_planning() {
    bench("confirmation_matches", 1_000_000, || {
        confirmation_matches(black_box("/dev/sr0"), black_box("  FLASH /dev/sr0  "))
    });

    let request = write_request();
    bench("plan_command(write)", 1_000_000, || {
        plan_command(black_box(request.clone()))
    });

    let command = Command {
        program: "/opt/sdf tool/sdftool64.exe".into(),
        args: vec![
            "--all-yes".into(),
            "-d".into(),
            "/dev/sr0".into(),
            "rawflash".into(),
            "full".into(),
            "-i".into(),
            "firmware image.bin".into(),
            "boot=ABC\"DEF".into(),
        ],
    };
    bench("format_command", 1_000_000, || {
        format_command(black_box(&command))
    });

    let models = [
        "HL-DT-ST BD-RE BU40N",
        "ASUS BW-16D1HT",
        "HL-DT-ST WP50NB40",
        "PIONEER BDR-XD07",
    ];
    let mut model_index = 0usize;
    bench("classify_drive", 1_000_000, || {
        model_index = (model_index + 1) % models.len();
        classify_drive(black_box(models[model_index]))
    });

    let (drive, resolved) = warning_fixture();
    assert_eq!(
        flash_warnings(&drive, DriveFormFactor::Desktop, Some(&resolved)).len(),
        4
    );
    bench("flash_warnings(all four)", 1_000_000, || {
        flash_warnings(
            black_box(&drive),
            black_box(DriveFormFactor::Desktop),
            black_box(Some(&resolved)),
        )
    });
}
