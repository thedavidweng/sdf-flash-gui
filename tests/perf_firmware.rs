//! std-only micro-benchmarks for firmware binary analysis and drive parsing.
//!
//! Run with: cargo test --release --test perf_firmware -- --ignored --nocapture

use sdf_flash_gui::drive::{
    format_firmware_date_raw, parse_drive_list, parse_underscore_identity_full, Drive,
};
use sdf_flash_gui::firmware_db;
use std::time::Instant;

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
    bench("parse_drive_list(16 drives)", 2000, || {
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
