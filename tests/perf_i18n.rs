use sdf_flash_gui::gui::state::AppState;
use sdf_flash_gui::gui::{drain_worker_messages, StreamEvent, WorkerMsg};
use sdf_flash_gui::i18n::{t, t_with_args, L10nKey, Language};
use std::hint::black_box;
use std::time::Instant;

#[test]
#[ignore]
fn bench_t_with_args_multi_arg() {
    let args = [
        ("path", "/tmp/firmware.bin"),
        ("size", "1048576"),
        ("hash", "0123456789abcdef"),
    ];
    let started = Instant::now();
    let mut len = 0usize;
    for _ in 0..1_000_000 {
        let text = t_with_args(
            black_box(L10nKey::LogFirmwareLoaded),
            black_box(Language::English),
            black_box(&args),
        );
        len = len.wrapping_add(black_box(text).len());
    }
    let elapsed = started.elapsed();
    black_box(len);
    println!("t_with_args 1M multi-arg: {elapsed:?}");
}

#[test]
#[ignore]
fn bench_worker_line_flood() {
    let mut state = AppState::with_persisted(None);
    let (tx, rx) = std::sync::mpsc::channel();
    for line in 0..10_000 {
        let _ = tx.send(WorkerMsg::Stream(StreamEvent::Log(format!(
            "progress {line}%"
        ))));
        let _ = tx.send(WorkerMsg::Stream(StreamEvent::Progress(
            line as f32 / 100.0,
        )));
    }
    drop(tx);
    let started = Instant::now();
    let (repaint, attention) = drain_worker_messages(&mut state, &rx);
    let elapsed = started.elapsed();
    black_box((repaint, attention));
    black_box((state.runtime.progress, state.runtime.log_text.len()));
    println!("worker 10k-line flood drain: {elapsed:?}");
}

#[test]
#[ignore]
fn bench_t_lookup() {
    let started = Instant::now();
    let mut len = 0usize;
    for _ in 0..1_000_000 {
        let text = t(
            black_box(L10nKey::LogFirmwareLoaded),
            black_box(Language::English),
        );
        len = len.wrapping_add(black_box(text).len());
    }
    let elapsed = started.elapsed();
    black_box(len);
    println!("t 1M lookups: {elapsed:?}");
}
