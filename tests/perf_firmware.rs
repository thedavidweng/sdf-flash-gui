//! std-only micro-benchmarks for firmware binary analysis and drive parsing.
//!
//! Run with: cargo test --release --test perf_firmware -- --ignored --nocapture

use sdf_flash_gui::drive::{
    format_firmware_date_raw, interpret_info, parse_drive_list, parse_underscore_identity_full,
    Drive, MAX_OPTICAL_DRIVES,
};
use sdf_flash_gui::firmware_db;
use std::time::Instant;

mod platform {
    pub use sdf_flash_gui::platform::DriveFormFactor;
}

#[allow(dead_code)]
#[path = "../src/firmware_db/db.rs"]
mod firmware_db_impl;

#[allow(dead_code)]
#[path = "../src/drive/parse/macos.rs"]
mod drive_parse_impl;

fn firmware_like_binary() -> Vec<u8> {
    let mut data = vec![0u8; 2 * 1024 * 1024];
    for (i, b) in data.iter_mut().enumerate() {
        *b = (i.wrapping_mul(2654435761) >> 24) as u8;
    }
    let boot = b"MT1959 Boot JB8 ";
    data[12288..12288 + boot.len()].copy_from_slice(boot);
    let model = b"ASUS    BW-16D1HT       BOOT";
    data[1_600_000..1_600_000 + model.len()].copy_from_slice(model);
    let date = b"211810291936";
    data[1_700_000..1_700_000 + date.len()].copy_from_slice(date);
    data
}

fn probe_info_output() -> &'static str {
    "SDF.bin version: 0x00A6\n\
Drive platform: MT1959\n\
Vendor: HL-DT-ST\n\
Product: BD-RE BU40N\n\
Revision: 1.03\n\
internal: mtk:19:59: H\n\
Drive Specific SDF not present\n\
LibreDrive Information\n\
8000:LibreDrive Information\n\
8013:Status\n\
8102:Possible, not yet enabled\n\
Firmware timestamp: 211904231648\n\
0000:MT1959\n\
0001:drive capability data\n\
0002:more identification data\n"
}

fn ioreg_services_output() -> String {
    let mut output = String::new();
    for i in 0..(MAX_OPTICAL_DRIVES + 2) {
        output.push_str(&format!(
            "Device Characteristics\n  \"Vendor Name\"=\"HL-DT-ST\"\n  \"Product Name\"=\"BD-RE BU40N\"\n  \"Product Revision Level\"=\"1.{i:02}\"\n"
        ));
        output.push_str(&"padding".repeat(80));
    }
    output
}

fn bench<F: FnMut()>(label: &str, iterations: u32, mut f: F) {
    let mut best = f64::MAX;
    for _ in 0..3 {
        let start = Instant::now();
        for _ in 0..iterations {
            std::hint::black_box(&mut f);
            f();
        }
        let per_iter = start.elapsed().as_micros() as f64 / f64::from(iterations);
        if per_iter < best {
            best = per_iter;
        }
    }
    println!("{label}: {best:.2} us/iter (best of 3 x {iterations} iters)");
}

#[test]
#[ignore]
fn perf_identify_firmware_binary() {
    let data = firmware_like_binary();
    bench("identify(2MiB binary)", 50, || {
        std::hint::black_box(firmware_db::identify(std::hint::black_box(&data)));
    });
}

#[test]
#[ignore]
fn perf_parse_drive_list() {
    let mut listing = String::from("Found 16 drives(s)\n");
    for i in 0..16 {
        listing.push_str(&format!(
            "{i:02}: /dev/sr{i}\n  HL-DT-ST_BD-RE_BU40N_1.03_211904231648_MODJ9TK3546\n"
        ));
    }
    bench("parse_drive_list(16 drives)", 5000, || {
        std::hint::black_box(parse_drive_list(std::hint::black_box(&listing)));
    });
}

#[test]
#[ignore]
fn perf_underscore_identity() {
    let ident = "HL-DT-ST_BD-RE_BU40N_1.03_211904231648_MODJ9TK3546";
    bench("parse_underscore_identity_full", 20000, || {
        std::hint::black_box(parse_underscore_identity_full(std::hint::black_box(ident)));
    });
}

#[test]
#[ignore]
fn perf_drive_id_helpers() {
    let drive = Drive {
        device: "/dev/sr0".into(),
        vendor: "HL-DT-ST".into(),
        product: "BD-RE BU40N".into(),
        revision: "1.03".into(),
        serial: "MODJ9TK3546".into(),
        firmware_date: "211904231648".into(),
    };
    bench("identity_key+build_drive_id+date_display", 20000, || {
        let d = std::hint::black_box(&drive);
        std::hint::black_box(d.identity_key());
        std::hint::black_box(d.build_drive_id());
        std::hint::black_box(d.firmware_date_display());
        std::hint::black_box(format_firmware_date_raw("211904231648"));
    });
}

#[test]
#[ignore]
fn perf_interpret_info() {
    let output = probe_info_output();
    bench("interpret_info", 50000, || {
        std::hint::black_box(interpret_info(
            std::hint::black_box("HL-DT-ST_BU40N_1.03"),
            std::hint::black_box(output),
        ));
    });
}

#[test]
#[ignore]
fn perf_compare_versions() {
    bench("compare_versions(numeric)", 1000000, || {
        std::hint::black_box(firmware_db::compare_versions(
            std::hint::black_box("3.10.1.4"),
            std::hint::black_box("3.10.1.5"),
        ));
    });
}

#[test]
#[ignore]
fn perf_lookup_known_firmware() {
    let hit = "f98acee01998afb043d9cfaa0c519e7e0799824a58e565789b2c3ca735204231";
    let miss = "0000000000000000000000000000000000000000000000000000000000000000";
    bench("lookup_known_firmware(hit)", 2000000, || {
        std::hint::black_box(firmware_db_impl::lookup_known_firmware(
            std::hint::black_box(hit),
        ));
    });
    bench("lookup_known_firmware(miss)", 2000000, || {
        std::hint::black_box(firmware_db_impl::lookup_known_firmware(
            std::hint::black_box(miss),
        ));
    });
}

#[test]
#[ignore]
fn perf_ioreg_parse() {
    let output = ioreg_services_output();
    bench("parse_ioreg_optical_services(18 blocks)", 20000, || {
        std::hint::black_box(drive_parse_impl::parse_ioreg_optical_services(
            std::hint::black_box(&output),
            std::hint::black_box("IOBDServices"),
        ));
    });
}
