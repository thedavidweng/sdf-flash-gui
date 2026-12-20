use sdf_flash_gui::orchestration::parse_progress_percent;
use sdf_flash_gui::process::{for_each_lossy_line, for_each_lossy_line_ref};
use std::io::Cursor;
use std::time::Instant;

#[test]
#[ignore]
fn bench_lossy_line_progress_parsing() {
    let mut input = Vec::with_capacity(13_000_000);
    for _ in 0..1_000_000 {
        input.extend_from_slice(b"PRGV:50,100\n");
    }

    let owned_started = Instant::now();
    let mut owned_lines = 0usize;
    let mut owned_parsed = 0usize;
    for_each_lossy_line(Cursor::new(input.clone()), |line| {
        owned_lines += 1;
        if parse_progress_percent(&line).is_some() {
            owned_parsed += 1;
        }
    });
    let owned_elapsed = owned_started.elapsed();

    let borrowed_started = Instant::now();
    let mut lines = 0usize;
    let mut parsed = 0usize;
    for_each_lossy_line_ref(Cursor::new(input), |line| {
        lines += 1;
        if parse_progress_percent(line).is_some() {
            parsed += 1;
        }
    });
    let borrowed_elapsed = borrowed_started.elapsed();

    let owned_throughput = owned_lines as f64 / owned_elapsed.as_secs_f64();
    let throughput = lines as f64 / borrowed_elapsed.as_secs_f64();
    let speedup = owned_elapsed.as_secs_f64() / borrowed_elapsed.as_secs_f64();
    println!(
        "owned_lines={owned_lines} owned_parsed={owned_parsed} owned_elapsed={owned_elapsed:.3?} owned_throughput={owned_throughput:.0} lines/s"
    );
    println!(
        "lines={lines} parsed={parsed} elapsed={borrowed_elapsed:.3?} throughput={throughput:.0} lines/s speedup={speedup:.2}x"
    );
    assert_eq!(owned_lines, 1_000_000);
    assert_eq!(owned_parsed, 1_000_000);
    assert_eq!(lines, 1_000_000);
    assert_eq!(parsed, 1_000_000);
}
