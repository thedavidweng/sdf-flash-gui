use sdf_flash_gui::command::Backend;
use sdf_flash_gui::drive::Drive;
use sdf_flash_gui::gui::state::perf;
use sdf_flash_gui::gui::state::AppState;
use sdf_flash_gui::gui::OperationMode;
use sdf_flash_gui::i18n::Language;
use std::fmt::Write as _;
use std::hint::black_box;
use std::time::{Duration, Instant};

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

fn time_loop(iterations: usize, mut f: impl FnMut()) -> Duration {
    let started = Instant::now();
    for _ in 0..iterations {
        f();
    }
    started.elapsed()
}

fn print_bench(name: &str, iterations: usize, elapsed: Duration) {
    println!(
        "{name}_{iterations}: {:.3} ms total, {:.1} ns/op",
        elapsed.as_secs_f64() * 1_000.0,
        elapsed.as_nanos() as f64 / iterations as f64
    );
}

fn start_state(tool_path: &str) -> AppState {
    let mut state = AppState::with_persisted(None);
    state.drive.drives.push(Drive {
        device: "/dev/sr0".into(),
        vendor: "HL-DT-ST".into(),
        product: "BU40N".into(),
        revision: "1.03".into(),
        ..Default::default()
    });
    state.drive.selected_drive = Some(0);
    state.drive.drive_mt1959 = true;
    state.operation_mode = OperationMode::Read;
    state.config.tool_path = tool_path.into();
    state.config.sdf_path = String::new();
    state
}

#[test]
#[ignore]
fn bench_per_frame_gui_hot_path() {
    let dir = std::env::temp_dir().join(format!("sdf_flash_perf_gui_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let tool = dir.join("SdFtOoL64");
    let sdf = dir.join("firmware.BIN");
    std::fs::write(&tool, b"").unwrap();
    std::fs::write(&sdf, b"").unwrap();
    let tool_path = tool.to_string_lossy().into_owned();
    let sdf_path = sdf.to_string_lossy().into_owned();

    let iterations = 50_000;
    let mut accepted = 0usize;
    let elapsed = time_loop(iterations, || {
        accepted += usize::from(
            perf::validate_tool_path(
                black_box(tool_path.as_str()),
                black_box(Backend::SdfTool),
                black_box(Language::English),
            )
            .is_ok(),
        );
    });
    black_box(accepted);
    print_bench("validate_tool_path", iterations, elapsed);

    let mut accepted = 0usize;
    let elapsed = time_loop(iterations, || {
        accepted += usize::from(
            perf::validate_sdf_path(black_box(sdf_path.as_str()), black_box(Language::English))
                .is_ok(),
        );
    });
    black_box(accepted);
    print_bench("validate_sdf_path", iterations, elapsed);

    let state = start_state(&tool_path);
    let iterations = 100_000;
    let mut enabled = 0usize;
    let elapsed = time_loop(iterations, || {
        enabled += usize::from(perf::can_start(black_box(&state)));
    });
    black_box(enabled);
    print_bench("can_start_enabled", iterations, elapsed);

    let mut disabled_state = start_state(&tool_path);
    disabled_state.runtime.busy = true;
    let mut enabled = 0usize;
    let elapsed = time_loop(iterations, || {
        enabled += usize::from(perf::can_start(black_box(&disabled_state)));
    });
    black_box(enabled);
    print_bench("can_start_disabled", iterations, elapsed);

    let drive = Drive {
        device: "/dev/sr0".into(),
        vendor: "HL-DT-ST".into(),
        product: "BU40N".into(),
        revision: "1.03".into(),
        serial: "MODJ9TK3546".into(),
        ..Default::default()
    };
    let iterations = 200_000;
    let mut bytes = 0usize;
    let elapsed = time_loop(iterations, || {
        bytes += perf::drive_label(black_box(&drive)).len();
    });
    black_box(bytes);
    print_bench("drive_label", iterations, elapsed);

    let _ = std::fs::remove_dir_all(&dir);
}
