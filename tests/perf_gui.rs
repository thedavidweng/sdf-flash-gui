use sdf_flash_gui::gui::state::AppState;
use std::fmt::Write as _;
use std::hint::black_box;
use std::time::Instant;

#[test]
#[ignore]
fn bench_sustained_log_lines() {
    let mut state = AppState::with_persisted(None);
    let mut line = String::with_capacity(64);
    let started = Instant::now();
    for i in 0..200_000 {
        line.clear();
        write!(&mut line, "backend progress line {i}").unwrap();
        state.log(black_box(&line));
    }
    let elapsed = started.elapsed();
    let visible_bytes = (0..state.runtime.log_line_count())
        .map(|row| state.runtime.log_line(row).unwrap().len())
        .sum::<usize>()
        + state.runtime.log_line_count()
        - 1;
    println!(
        "log_200k_lines: {:.3} ms total, {:.1} ns/line, retained_lines={}, visible_bytes={}, backing_bytes={}",
        elapsed.as_secs_f64() * 1_000.0,
        elapsed.as_nanos() as f64 / 200_000.0,
        state.runtime.log_line_count(),
        visible_bytes,
        state.runtime.log_text.len()
    );
}

#[test]
#[ignore]
fn bench_per_frame_string_cache() {
    let status = "Writing firmware sector 12345";
    let tooltip = "Refresh drive list";
    let combo = if cfg!(target_os = "macos") {
        "⌘R"
    } else {
        "Ctrl+R"
    };

    let started = Instant::now();
    let mut uncached_bytes = 0usize;
    for _ in 0..100_000 {
        let status_text = format!("{}…", black_box(status).trim_end_matches('…'));
        let hint = format!("{} ({})", black_box(tooltip), combo);
        uncached_bytes += black_box(status_text.len() + hint.len());
    }
    let uncached = started.elapsed();

    let mut state = AppState::with_persisted(None);
    state.set_status(status, 42.0);
    let started = Instant::now();
    let mut cached_bytes = 0usize;
    for _ in 0..100_000 {
        let status_text = state.runtime.status_widget_text();
        let hint = state.chrome.shortcut_hints.get(
            black_box(tooltip),
            black_box("⌘R"),
            black_box("Ctrl+R"),
            None,
        );
        cached_bytes += black_box(status_text.text().len() + hint.text().len());
    }
    let cached = started.elapsed();

    println!(
        "per_frame_strings_100k: uncached {:.3} ms ({:.1} ns/frame-pair), cached {:.3} ms ({:.1} ns/frame-pair), speedup {:.1}x, bytes={uncached_bytes}/{cached_bytes}",
        uncached.as_secs_f64() * 1_000.0,
        uncached.as_nanos() as f64 / 100_000.0,
        cached.as_secs_f64() * 1_000.0,
        cached.as_nanos() as f64 / 100_000.0,
        uncached.as_secs_f64() / cached.as_secs_f64().max(0.000_000_001)
    );
}
