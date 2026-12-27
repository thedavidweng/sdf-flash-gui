use sdf_flash_gui::sdf;
use std::hint::black_box;
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Instant;

static BENCH_LOCK: Mutex<()> = Mutex::new(());

fn synthetic_parts() -> (Vec<u8>, Vec<u8>) {
    let total_size = 8 * 1024 * 1024;
    let metadata_target = 768 * 1024;
    let mut metadata = Vec::with_capacity(metadata_target);
    metadata.extend_from_slice(
        b"Vendor\0LG\0Model\0BU40N\0FirmwareVersion\01.04\0Capabilities\0enc,boot,raw\0",
    );
    let mut index = 0usize;
    while metadata.len() < metadata_target {
        let entry = format!("Key{index:06}\0Value{index:06}-0123456789abcdef0123456789abcdef\0");
        metadata.extend_from_slice(entry.as_bytes());
        index += 1;
    }
    metadata.push(0);

    let header_size = 24u32;
    let payload_offset = header_size + metadata.len() as u32;
    let mut data = Vec::with_capacity(total_size);
    data.extend_from_slice(sdf::SDF0_MAGIC);
    data.extend_from_slice(&1u32.to_be_bytes());
    data.extend_from_slice(&header_size.to_be_bytes());
    data.extend_from_slice(&header_size.to_be_bytes());
    data.extend_from_slice(&0u32.to_be_bytes());
    data.extend_from_slice(&payload_offset.to_be_bytes());
    data.extend_from_slice(&metadata);
    data.resize(total_size, 0xA5);
    (data, metadata)
}

fn fixture_path(data: &[u8]) -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "sdf-flash-gui-perf-sdf-{}-{}.bin",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("time")
            .as_nanos()
    ));
    std::fs::write(&path, data).expect("write fixture");
    path
}

fn measure<F: FnMut()>(iterations: u32, mut f: F) -> f64 {
    let mut best = f64::MAX;
    for _ in 0..5 {
        let start = Instant::now();
        for _ in 0..iterations {
            f();
        }
        let per_iter = start.elapsed().as_secs_f64() * 1_000_000.0 / f64::from(iterations);
        if per_iter < best {
            best = per_iter;
        }
    }
    best
}

#[test]
#[ignore]
fn perf_parse_container() {
    let _guard = BENCH_LOCK.lock().expect("benchmark lock");
    let (data, _) = synthetic_parts();
    let streaming = measure(30, || {
        let mut cursor = Cursor::new(black_box(&data));
        black_box(sdf::parse_sdf0(black_box(&mut cursor)).expect("parse"));
    });
    let slice = measure(30, || {
        black_box(sdf::parse_sdf0_slice(black_box(&data)).expect("parse"));
    });
    println!("parse_sdf0 8MiB: {streaming:.2} us/iter");
    println!("parse_sdf0_slice 8MiB: {slice:.2} us/iter");
    println!("slice_speedup: {:.2}x", streaming / slice);
}

#[test]
#[ignore]
fn perf_metadata_table() {
    let _guard = BENCH_LOCK.lock().expect("benchmark lock");
    let (_, metadata) = synthetic_parts();
    let elapsed = measure(30, || {
        black_box(sdf::parse_metadata_table(black_box(&metadata)).expect("metadata"));
    });
    println!("parse_metadata_table 768KiB: {elapsed:.2} us/iter");
}

#[test]
#[ignore]
fn perf_format_container_cli() {
    let _guard = BENCH_LOCK.lock().expect("benchmark lock");
    let (data, _) = synthetic_parts();
    let mut cursor = Cursor::new(&data);
    let container = sdf::parse_sdf0(&mut cursor).expect("parse");
    let elapsed = measure(40, || {
        black_box(sdf::format_container_cli(
            black_box(&container),
            black_box("fixture.bin"),
        ));
    });
    println!(
        "format_container_cli {} fields: {elapsed:.2} us/iter",
        container.metadata.extra.len()
    );
}

#[test]
#[ignore]
fn perf_file_read_container() {
    let _guard = BENCH_LOCK.lock().expect("benchmark lock");
    let (data, _) = synthetic_parts();
    let path = fixture_path(&data);
    let read_parse = measure(20, || {
        let bytes = std::fs::read(black_box(&path)).expect("read fixture");
        let mut cursor = Cursor::new(black_box(&bytes));
        black_box(sdf::parse_sdf0(black_box(&mut cursor)).expect("parse"));
    });
    let file_parse = measure(20, || {
        black_box(sdf::parse_sdf0_file(black_box(&path)).expect("parse file"));
    });
    println!("fs_read_plus_parse_sdf0 8MiB: {read_parse:.2} us/iter");
    println!("parse_sdf0_file 8MiB: {file_parse:.2} us/iter");
    println!("file_speedup: {:.2}x", read_parse / file_parse);
    std::fs::remove_file(path).expect("remove fixture");
}
