mod control;
mod outcome;
mod run;
mod stream;

pub use control::OperationControl;
pub use outcome::{CommandOutput, CommandRunOutcome};
pub use run::{run_command_cancellable, run_command_streaming_cancellable, ProcessRunner};
pub use stream::{for_each_lossy_line, for_each_lossy_line_ref};

#[cfg(test)]
use control::{finish_cancelled_child, try_graceful_terminate, SKIP_GRACEFUL_TERMINATE};
#[cfg(test)]
use run::{completed_or_cancelled_after_pipes, join_pipe_readers};
#[cfg(test)]
use std::process::Command;
#[cfg(test)]
use std::thread;
#[cfg(test)]
use stream::collect_lossy_lines;

#[cfg(test)]
mod tests {
    use super::*;

    struct RestoreGracefulTerminate(());

    impl RestoreGracefulTerminate {
        fn disable() -> Self {
            SKIP_GRACEFUL_TERMINATE.with(|skip| skip.set(true));
            Self(())
        }
    }

    impl Drop for RestoreGracefulTerminate {
        fn drop(&mut self) {
            SKIP_GRACEFUL_TERMINATE.with(|skip| skip.set(false));
        }
    }

    #[cfg(unix)]
    fn wait_until_child_exited(control: &OperationControl) {
        use std::time::{Duration, Instant};

        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline && control.is_child_running() {
            thread::sleep(Duration::from_millis(5));
        }
        assert!(!control.is_child_running(), "child did not exit within 5s");
    }

    #[cfg(unix)]
    fn make_exit_status(code: i32) -> std::process::ExitStatus {
        use std::os::unix::process::ExitStatusExt;
        std::process::ExitStatus::from_raw(code)
    }

    #[test]
    #[cfg(unix)]
    fn combined_both_empty() {
        let out = CommandOutput {
            status: make_exit_status(0),
            stdout: String::new(),
            stderr: String::new(),
        };
        assert_eq!(out.combined(), "");
    }

    #[test]
    #[cfg(unix)]
    fn combined_only_stdout() {
        let out = CommandOutput {
            status: make_exit_status(0),
            stdout: "hello\n".into(),
            stderr: String::new(),
        };
        assert_eq!(out.combined(), "hello");
    }

    #[test]
    #[cfg(unix)]
    fn combined_only_stderr() {
        let out = CommandOutput {
            status: make_exit_status(0),
            stdout: String::new(),
            stderr: "error\n".into(),
        };
        assert_eq!(out.combined(), "error");
    }

    #[test]
    #[cfg(unix)]
    fn combined_both_present() {
        let out = CommandOutput {
            status: make_exit_status(0),
            stdout: "out\n".into(),
            stderr: "err\n".into(),
        };
        let c = out.combined();
        assert!(c.contains("out"));
        assert!(c.contains("err"));
    }

    #[test]
    #[cfg(unix)]
    fn combined_whitespace_only_stdout() {
        let out = CommandOutput {
            status: make_exit_status(0),
            stdout: "   \n  ".into(),
            stderr: "err\n".into(),
        };
        assert_eq!(out.combined(), "err");
    }

    #[test]
    fn lossy_lines_survive_invalid_utf8_and_crlf() {
        let mut lines = Vec::new();
        let bytes: &[u8] = b"ok\n\xff\xfe\nafter\r\nlast";
        for_each_lossy_line(std::io::Cursor::new(bytes), |l| lines.push(l));
        assert_eq!(lines, ["ok", "\u{FFFD}\u{FFFD}", "after", "last"]);
    }

    #[test]
    fn lossy_lines_empty_reader() {
        let mut lines = Vec::new();
        for_each_lossy_line(std::io::Cursor::new(b"" as &[u8]), |l| lines.push(l));
        assert!(lines.is_empty());
    }

    struct ChunkedReader<'a> {
        bytes: &'a [u8],
        chunk_len: usize,
        position: usize,
    }

    impl std::io::Read for ChunkedReader<'_> {
        fn read(&mut self, output: &mut [u8]) -> std::io::Result<usize> {
            if self.position == self.bytes.len() {
                return Ok(0);
            }
            let len = self
                .chunk_len
                .min(output.len())
                .min(self.bytes.len() - self.position);
            output[..len].copy_from_slice(&self.bytes[self.position..self.position + len]);
            self.position += len;
            Ok(len)
        }
    }

    #[test]
    fn lossy_lines_strip_crlf_across_reader_chunks() {
        let mut lines = Vec::new();
        let reader = ChunkedReader {
            bytes: b"abc\r\ndef",
            chunk_len: 4,
            position: 0,
        };
        for_each_lossy_line_ref(reader, |line| lines.push(line.to_string()));
        assert_eq!(lines, ["abc", "def"]);
    }

    struct InterruptedOnceReader<'a> {
        bytes: &'a [u8],
        interrupted: bool,
    }

    impl std::io::Read for InterruptedOnceReader<'_> {
        fn read(&mut self, output: &mut [u8]) -> std::io::Result<usize> {
            if !self.interrupted {
                self.interrupted = true;
                return Err(std::io::Error::new(
                    std::io::ErrorKind::Interrupted,
                    "interrupted",
                ));
            }
            let len = output.len().min(self.bytes.len());
            output[..len].copy_from_slice(&self.bytes[..len]);
            self.bytes = &self.bytes[len..];
            Ok(len)
        }
    }

    #[test]
    fn lossy_lines_retry_interrupted_reads() {
        let mut lines = Vec::new();
        let reader = InterruptedOnceReader {
            bytes: b"after interrupt\n",
            interrupted: false,
        };
        for_each_lossy_line_ref(reader, |line| lines.push(line.to_string()));
        assert_eq!(lines, ["after interrupt"]);
    }

    #[test]
    fn collect_lossy_lines_preserves_empty_line_positions() {
        let bytes: &[u8] = b"\nabc\n\nlast";
        assert_eq!(
            collect_lossy_lines(std::io::Cursor::new(bytes)),
            "\nabc\n\nlast"
        );
    }

    #[test]
    #[cfg(unix)]
    fn collected_output_matches_legacy_line_joining() {
        let out = as_completed(
            run_command_cancellable(
                "sh",
                &[
                    "-c".into(),
                    r"printf 'ok\r\nafter\n\nlast\r\n'; printf 'err\r\nnext\n' >&2".into(),
                ],
                None,
            )
            .expect("spawn"),
        )
        .expect("completed");
        assert_eq!(out.stdout, "ok\nafter\n\nlast");
        assert_eq!(out.stderr, "err\nnext");
    }

    #[test]
    #[cfg(unix)]
    fn streaming_output_matches_legacy_line_joining() {
        let mut lines = Vec::new();
        let out = as_completed(
            run_command_streaming_cancellable(
                "sh",
                &["-c".into(), r"printf 'ok\r\nafter\n\nlast\r\n'".into()],
                |line| lines.push(line.to_string()),
                None,
            )
            .expect("spawn"),
        )
        .expect("completed");
        assert_eq!(out.stdout, "ok\nafter\n\nlast");
        assert_eq!(lines, ["ok", "after", "", "last"]);

        let mut err_lines = Vec::new();
        let err_out = as_completed(
            run_command_streaming_cancellable(
                "sh",
                &["-c".into(), r"printf 'err\r\nnext\n' >&2".into()],
                |line| err_lines.push(line.to_string()),
                None,
            )
            .expect("spawn"),
        )
        .expect("completed");
        assert_eq!(err_out.stderr, "err\nnext");
        assert_eq!(err_lines, ["err", "next"]);
    }

    #[test]
    #[cfg(unix)]
    fn collected_output_continues_after_invalid_utf8_line() {
        let out = as_completed(
            run_command_cancellable(
                "sh",
                &["-c".into(), r"printf 'ok\n\377\376\nafter\n'".into()],
                None,
            )
            .expect("spawn"),
        )
        .expect("completed");
        assert!(out.stdout.contains("ok"));
        assert!(out.stdout.contains("after"));
    }

    #[test]
    #[cfg(unix)]
    fn streaming_continues_after_invalid_utf8_line() {
        let lines = std::sync::Mutex::new(Vec::new());
        let outcome = run_command_streaming_cancellable(
            "sh",
            &["-c".into(), r"printf 'ok\n\377\376\nafter\n'".into()],
            |line| lines.lock().unwrap().push(line.to_string()),
            None,
        )
        .expect("spawn");
        assert!(matches!(outcome, CommandRunOutcome::Completed(_)));
        let lines = lines.into_inner().unwrap();
        assert!(lines.iter().any(|l| l == "after"), "lines={lines:?}");
    }

    fn as_completed(outcome: CommandRunOutcome) -> Result<CommandOutput, &'static str> {
        match outcome {
            CommandRunOutcome::Completed(out) => Ok(out),
            CommandRunOutcome::Cancelled => Err("cancelled"),
            CommandRunOutcome::NeedsForceKill => Err("needs_force_kill"),
        }
    }

    #[test]
    fn as_completed_maps_all_outcomes() {
        assert!(matches!(
            as_completed(CommandRunOutcome::Cancelled),
            Err("cancelled")
        ));
        assert!(matches!(
            as_completed(CommandRunOutcome::NeedsForceKill),
            Err("needs_force_kill")
        ));
        let out =
            as_completed(run_command_cancellable("echo", &["ok".into()], None).expect("spawn"))
                .expect("completed");
        assert!(out.stdout.contains("ok"));
    }

    #[test]
    fn run_command_echo() {
        let out =
            as_completed(run_command_cancellable("echo", &["hello".into()], None).expect("spawn"))
                .expect("completed");
        assert!(out.success());
        assert!(out.stdout.contains("hello"));
    }

    #[test]
    fn run_command_fails_for_nonexistent() {
        let result = run_command_cancellable("definitely_not_a_real_command_12345", &[], None);
        assert!(result.is_err());
    }

    #[test]
    fn run_command_exit_code() {
        let out = as_completed(
            run_command_cancellable("sh", &["-c".into(), "exit 42".into()], None).expect("spawn"),
        )
        .expect("completed");
        assert!(!out.success());
    }

    #[test]
    fn run_command_stderr() {
        let out = as_completed(
            run_command_cancellable("sh", &["-c".into(), "echo error >&2".into()], None)
                .expect("spawn"),
        )
        .expect("completed");
        assert!(out.stderr.contains("error"));
    }

    #[test]
    fn run_command_streaming_echo() {
        let mut lines = Vec::new();
        let out = as_completed(
            run_command_streaming_cancellable(
                "echo",
                &["hello".into()],
                |line| {
                    lines.push(line.to_string());
                },
                None,
            )
            .expect("spawn"),
        )
        .expect("completed");
        assert!(out.success());
        assert!(lines.iter().any(|l| l.contains("hello")));
    }

    #[test]
    fn run_command_streaming_fails() {
        let result =
            run_command_streaming_cancellable("definitely_not_real_12345", &[], |_| {}, None);
        assert!(result.is_err());
    }

    #[test]
    fn run_command_streaming_stderr() {
        let mut lines = Vec::new();
        let result = run_command_streaming_cancellable(
            "sh",
            &["-c".into(), "echo out; echo err >&2".into()],
            |line| {
                lines.push(line.to_string());
            },
            None,
        );
        assert!(result.is_ok());
        assert!(lines.iter().any(|l| l.contains("out")));
        assert!(lines.iter().any(|l| l.contains("err")));
    }

    #[test]
    fn run_command_streaming_multi_line_stdout() {
        let mut lines = Vec::new();
        let out = as_completed(
            run_command_streaming_cancellable(
                "sh",
                &["-c".into(), "echo line1; echo line2".into()],
                |line| {
                    lines.push(line.to_string());
                },
                None,
            )
            .expect("spawn"),
        )
        .expect("completed");
        assert!(out.stdout.contains("line1"));
        assert!(out.stdout.contains("line2"));
        assert!(lines.iter().any(|l| l.contains("line1")));
        assert!(lines.iter().any(|l| l.contains("line2")));
    }

    #[test]
    fn run_command_streaming_multi_line_stderr() {
        let mut lines = Vec::new();
        let out = as_completed(
            run_command_streaming_cancellable(
                "sh",
                &["-c".into(), "echo err1 >&2; echo err2 >&2".into()],
                |line| {
                    lines.push(line.to_string());
                },
                None,
            )
            .expect("spawn"),
        )
        .expect("completed");
        assert!(out.stderr.contains("err1"));
        assert!(out.stderr.contains("err2"));
    }

    #[test]
    fn operation_control_default_is_fresh() {
        let control = OperationControl::default();
        assert!(!control.is_cancel_requested());
        assert!(!control.is_force_kill_requested());
    }

    #[test]
    fn operation_control_tracks_cancel_and_force_kill() {
        let control = OperationControl::new();
        assert!(!control.is_cancel_requested());
        assert!(!control.is_force_kill_requested());
        control.request_graceful_cancel();
        assert!(control.is_cancel_requested());
        control.request_force_kill();
        assert!(control.is_force_kill_requested());
    }

    #[test]
    fn run_command_cancellable_completes_without_control() {
        let outcome = run_command_cancellable("echo", &["cancellable".into()], None).unwrap();
        assert!(matches!(
            outcome,
            CommandRunOutcome::Completed(ref out) if out.success()
                && out.stdout.contains("cancellable")
        ));
    }

    #[test]
    fn run_command_streaming_cancellable_completes_without_control() {
        let mut lines = Vec::new();
        let outcome = run_command_streaming_cancellable(
            "echo",
            &["stream".into()],
            |line| {
                lines.push(line.to_string());
            },
            None,
        )
        .unwrap();
        assert!(matches!(
            outcome,
            CommandRunOutcome::Completed(ref out) if out.success()
                && lines.iter().any(|l| l.contains("stream"))
        ));
    }

    #[test]
    #[cfg(unix)]
    fn run_command_cancellable_graceful_cancel() {
        use std::thread;
        use std::time::Duration;

        let control = OperationControl::new();
        let ctrl = control.clone();
        let trigger = thread::spawn(move || {
            thread::sleep(Duration::from_millis(150));
            ctrl.request_graceful_cancel();
        });
        let outcome = run_command_cancellable("sleep", &["5".into()], Some(&control)).unwrap();
        trigger.join().unwrap();
        assert!(matches!(
            outcome,
            CommandRunOutcome::Cancelled | CommandRunOutcome::Completed(_)
        ));
    }

    #[test]
    fn join_pipe_readers_skips_join_on_needs_force_kill() {
        let stdout = thread::spawn(|| "stdout".to_string());
        let stderr = thread::spawn(|| "stderr".to_string());
        join_pipe_readers(stdout, stderr, &CommandRunOutcome::NeedsForceKill);
    }

    #[test]
    #[cfg(unix)]
    fn finish_cancelled_child_stops_running_process() {
        use std::process::Command;
        use std::time::Duration;

        let control = OperationControl::new();
        let child = Command::new("sleep")
            .arg("30")
            .spawn()
            .expect("spawn sleep");
        control.register_child(child);
        control.request_graceful_cancel();
        let outcome =
            finish_cancelled_child(&control, String::new(), String::new()).expect("cancel");
        assert!(matches!(
            outcome,
            CommandRunOutcome::Cancelled | CommandRunOutcome::NeedsForceKill
        ));
        thread::sleep(Duration::from_millis(50));
    }

    #[test]
    #[cfg(unix)]
    fn run_command_streaming_cancellable_graceful_cancel() {
        use std::thread;
        use std::time::Duration;

        let control = OperationControl::new();
        let ctrl = control.clone();
        let trigger = thread::spawn(move || {
            thread::sleep(Duration::from_millis(150));
            ctrl.request_graceful_cancel();
        });
        let outcome =
            run_command_streaming_cancellable("sleep", &["5".into()], |_| {}, Some(&control))
                .unwrap();
        trigger.join().unwrap();
        assert!(matches!(
            outcome,
            CommandRunOutcome::Cancelled | CommandRunOutcome::Completed(_)
        ));
    }

    #[test]
    fn operation_control_request_force_kill() {
        let control = OperationControl::new();
        control.request_force_kill();
        assert!(control.is_force_kill_requested());
        assert!(control.is_cancel_requested());
    }

    #[test]
    #[cfg(unix)]
    fn operation_control_request_graceful_cancel_with_registered_child() {
        use std::process::Command;

        let child = Command::new("sleep").arg("30").spawn().unwrap();
        let control = OperationControl::new();
        control.register_child(child);
        control.request_graceful_cancel();
        assert!(control.is_cancel_requested());
    }

    #[test]
    #[cfg(unix)]
    fn operation_control_request_force_kill_with_registered_child() {
        use std::process::Command;
        use std::time::Duration;

        let child = Command::new("sleep").arg("30").spawn().unwrap();
        let control = OperationControl::new();
        control.register_child(child);
        control.request_force_kill();
        thread::sleep(Duration::from_millis(50));
        assert!(!control.is_child_running());
    }

    #[test]
    #[cfg(unix)]
    fn finish_cancelled_child_graceful_terminate_before_timeout() {
        use std::process::Command;

        let control = OperationControl::new();
        let child = Command::new("sleep").arg("30").spawn().unwrap();
        control.register_child(child);
        control.set_cancel_requested_for_test();
        let outcome =
            finish_cancelled_child(&control, String::new(), String::new()).expect("cancel");
        assert!(matches!(
            outcome,
            CommandRunOutcome::Cancelled | CommandRunOutcome::NeedsForceKill
        ));
    }

    #[test]
    #[cfg(unix)]
    fn finish_cancelled_child_force_kill_after_kill_when_child_exits() {
        use std::process::Command;

        let control = OperationControl::new();
        let child = Command::new("sleep").arg("30").spawn().unwrap();
        control.register_child(child);
        control.request_force_kill();
        let outcome =
            finish_cancelled_child(&control, String::new(), String::new()).expect("force kill");
        assert!(matches!(outcome, CommandRunOutcome::Cancelled));
    }

    #[test]
    #[cfg(unix)]
    fn finish_cancelled_child_skips_early_completed_when_child_still_running() {
        use std::process::Command;

        let control = OperationControl::new();
        let child = Command::new("sleep").arg("30").spawn().unwrap();
        control.register_child(child);
        let outcome =
            finish_cancelled_child(&control, String::new(), String::new()).expect("still running");
        assert!(matches!(
            outcome,
            CommandRunOutcome::Completed(_) | CommandRunOutcome::Cancelled
        ));
    }

    #[test]
    #[cfg(unix)]
    fn run_command_cancellable_cancel_set_during_pipe_join() {
        use std::time::Duration;

        let control = OperationControl::new();
        let ctrl = control.clone();
        let trigger = thread::spawn(move || {
            thread::sleep(Duration::from_millis(80));
            ctrl.set_cancel_requested_for_test();
        });
        let outcome = run_command_cancellable(
            "sh",
            &["-c".into(), "yes | head -n 500".into()],
            Some(&control),
        )
        .unwrap();
        trigger.join().unwrap();
        assert!(matches!(
            outcome,
            CommandRunOutcome::Cancelled | CommandRunOutcome::Completed(_)
        ));
    }

    #[test]
    #[cfg(unix)]
    fn run_command_streaming_cancellable_breaks_when_child_exits_and_pipe_drained() {
        let control = OperationControl::new();
        let mut lines = Vec::new();
        let outcome = run_command_streaming_cancellable(
            "sh",
            &["-c".into(), "echo drained; sleep 0.12".into()],
            |line| {
                lines.push(line.to_string());
            },
            Some(&control),
        )
        .unwrap();
        assert!(matches!(
            outcome,
            CommandRunOutcome::Completed(ref out) if out.success()
        ));
        assert!(lines.iter().any(|l| l.contains("drained")));
    }

    #[test]
    #[cfg(unix)]
    fn try_graceful_terminate_on_exited_child_returns_err() {
        use std::process::Command;

        let mut child = Command::new("true").spawn().unwrap();
        child.wait().expect("wait");
        assert!(try_graceful_terminate(&child).is_err());
    }

    #[test]
    #[cfg(unix)]
    fn finish_cancelled_child_returns_cancelled_after_mid_loop_force_kill() {
        use std::time::Duration;

        let control = OperationControl::new();
        let child = Command::new("sleep").arg("30").spawn().unwrap();
        control.register_child(child);
        control.set_cancel_requested_for_test();
        let ctrl = control.clone();
        let trigger = thread::spawn(move || {
            thread::sleep(Duration::from_millis(50));
            ctrl.request_force_kill();
        });
        let outcome = finish_cancelled_child(&control, String::new(), String::new()).unwrap();
        trigger.join().unwrap();
        assert!(matches!(outcome, CommandRunOutcome::Cancelled));
    }

    #[test]
    #[cfg(unix)]
    fn run_command_streaming_cancellable_true_exits_without_output() {
        let control = OperationControl::new();
        let outcome =
            run_command_streaming_cancellable("true", &[], |_| {}, Some(&control)).unwrap();
        assert!(matches!(
            outcome,
            CommandRunOutcome::Completed(ref out) if out.success()
        ));
    }

    #[test]
    fn operation_control_is_child_running_without_child() {
        let control = OperationControl::new();
        assert!(!control.is_child_running());
    }

    #[test]
    #[cfg(unix)]
    fn reap_registered_child_waits_for_running_child() {
        use std::process::Command;

        let control = OperationControl::new();
        let child = Command::new("sleep").arg("30").spawn().unwrap();
        control.register_child(child);
        control.request_force_kill();
        control.reap_registered_child();
        assert!(!control.is_child_running());
    }

    #[test]
    fn reap_registered_child_noop_without_child() {
        let control = OperationControl::new();
        control.reap_registered_child();
        assert!(!control.is_child_running());
    }

    #[test]
    #[cfg(unix)]
    fn operation_control_is_child_running_uses_exit_cache() {
        use std::process::Command;

        let control = OperationControl::new();
        let child = Command::new("true").spawn().unwrap();
        control.register_child(child);
        wait_until_child_exited(&control);
        assert!(!control.is_child_running());
        assert!(!control.is_child_running());
    }

    #[test]
    #[cfg(unix)]
    fn operation_control_is_child_running_with_live_child() {
        use std::process::Command;
        use std::time::Duration;

        let child = Command::new("sleep").arg("30").spawn().unwrap();
        let control = OperationControl::new();
        control.register_child(child);
        assert!(control.is_child_running());
        control.request_force_kill();
        thread::sleep(Duration::from_millis(50));
        assert!(!control.is_child_running());
    }

    #[test]
    #[cfg(unix)]
    fn operation_control_graceful_cancel_with_running_child() {
        use std::process::Command;

        let control = OperationControl::new();
        let child = Command::new("sleep").arg("30").spawn().expect("spawn");
        control.register_child(child);
        control.request_graceful_cancel();
        assert!(control.is_cancel_requested());
        control.request_force_kill();
        let _ = finish_cancelled_child(&control, String::new(), String::new());
    }

    #[test]
    #[cfg(unix)]
    fn operation_control_requests_apply_to_registered_child() {
        use std::process::Command;
        use std::time::Duration;

        let control = OperationControl::new();
        let child = Command::new("sleep").arg("30").spawn().expect("spawn");
        control.register_child(child);
        control.request_graceful_cancel();
        thread::sleep(Duration::from_millis(50));
        control.request_force_kill();
        let outcome =
            finish_cancelled_child(&control, String::new(), String::new()).expect("cancelled");
        assert!(matches!(
            outcome,
            CommandRunOutcome::Cancelled | CommandRunOutcome::NeedsForceKill
        ));
    }

    #[test]
    #[cfg(unix)]
    fn finish_cancelled_child_completes_when_child_already_exited_without_cancel() {
        use std::process::Command;

        let control = OperationControl::new();
        let child = Command::new("true").spawn().expect("spawn true");
        control.register_child(child);
        wait_until_child_exited(&control);
        let outcome =
            finish_cancelled_child(&control, "stdout".into(), "stderr".into()).expect("completed");
        assert!(matches!(
            outcome,
            CommandRunOutcome::Completed(ref out) if out.success()
                && out.stdout == "stdout"
                && out.stderr == "stderr"
        ));
    }

    #[test]
    #[cfg(unix)]
    fn run_command_streaming_cancellable_completes_with_control() {
        let control = OperationControl::new();
        let outcome = run_command_streaming_cancellable(
            "echo",
            &["stream-control".into()],
            |_| {},
            Some(&control),
        )
        .unwrap();
        assert!(matches!(
            outcome,
            CommandRunOutcome::Completed(ref out) if out.success()
                && out.stdout.contains("stream-control")
        ));
    }

    #[test]
    #[cfg(unix)]
    fn run_command_streaming_cancellable_cancel_during_output() {
        use std::time::Duration;

        let control = OperationControl::new();
        let ctrl = control.clone();
        let trigger = thread::spawn(move || {
            thread::sleep(Duration::from_millis(80));
            ctrl.request_graceful_cancel();
        });
        let outcome = run_command_streaming_cancellable(
            "sh",
            &["-c".into(), "echo line1; sleep 2; echo line2".into()],
            |_| {},
            Some(&control),
        )
        .unwrap();
        trigger.join().unwrap();
        assert!(matches!(
            outcome,
            CommandRunOutcome::Cancelled | CommandRunOutcome::NeedsForceKill
        ));
    }

    #[test]
    #[cfg(unix)]
    fn completed_or_cancelled_after_pipes_honours_cancel() {
        use std::process::Command;

        let control = OperationControl::new();
        let child = Command::new("sleep").arg("30").spawn().unwrap();
        control.register_child(child);
        control.set_cancel_requested_for_test();
        let outcome =
            completed_or_cancelled_after_pipes(&control, "out".into(), "err".into()).unwrap();
        assert!(matches!(outcome, CommandRunOutcome::Cancelled));
    }

    #[test]
    #[cfg(unix)]
    fn completed_or_cancelled_after_pipes_completes_when_child_exited() {
        use std::process::Command;

        let control = OperationControl::new();
        let child = Command::new("true").spawn().unwrap();
        control.register_child(child);
        wait_until_child_exited(&control);
        let outcome =
            completed_or_cancelled_after_pipes(&control, "out".into(), "err".into()).unwrap();
        assert!(matches!(
            outcome,
            CommandRunOutcome::Completed(ref out) if out.success()
                && out.stdout == "out"
                && out.stderr == "err"
        ));
    }

    #[test]
    #[cfg(unix)]
    fn run_command_streaming_cancellable_breaks_on_child_exit_with_open_channel() {
        let control = OperationControl::new();
        let mut lines = Vec::new();
        let outcome = run_command_streaming_cancellable(
            "sh",
            &["-c".into(), "sleep 0.2; echo done >&2".into()],
            |line| {
                lines.push(line.to_string());
            },
            Some(&control),
        )
        .unwrap();
        assert!(matches!(
            outcome,
            CommandRunOutcome::Completed(ref out) if out.success()
        ));
        assert!(lines.iter().any(|l| l.contains("done")));
    }

    #[test]
    #[cfg(unix)]
    fn run_command_streaming_cancellable_child_exit_breaks_read_loop() {
        let control = OperationControl::new();
        let mut lines = Vec::new();
        let outcome = run_command_streaming_cancellable(
            "sh",
            &["-c".into(), "echo streamed; sleep 0.05".into()],
            |line| {
                lines.push(line.to_string());
            },
            Some(&control),
        )
        .unwrap();
        assert!(matches!(
            outcome,
            CommandRunOutcome::Completed(ref out) if out.success()
        ));
        assert!(lines.iter().any(|l| l.contains("streamed")));
    }

    #[test]
    fn join_pipe_readers_joins_on_cancelled() {
        let stdout = thread::spawn(|| "stdout".to_string());
        let stderr = thread::spawn(|| "stderr".to_string());
        join_pipe_readers(stdout, stderr, &CommandRunOutcome::Cancelled);
    }

    #[test]
    #[cfg(unix)]
    fn finish_cancelled_child_force_kill_stops_stubborn_process() {
        use std::process::Command;

        let control = OperationControl::new();
        let child = Command::new("sh")
            .args(["-c", "trap '' INT; while true; do sleep 1; done"])
            .spawn()
            .expect("spawn stubborn shell");
        control.register_child(child);
        control.request_force_kill();
        let outcome =
            finish_cancelled_child(&control, String::new(), String::new()).expect("force kill");
        assert!(matches!(outcome, CommandRunOutcome::Cancelled));
    }

    #[test]
    #[cfg(unix)]
    fn finish_cancelled_child_needs_force_kill_when_sigint_ignored() {
        use std::process::Command;

        let _guard = RestoreGracefulTerminate::disable();
        let control = OperationControl::new();
        let child = Command::new("sleep")
            .arg("30")
            .spawn()
            .expect("spawn sleep");
        control.register_child(child);
        control.set_cancel_requested_for_test();
        let outcome =
            finish_cancelled_child(&control, String::new(), String::new()).expect("timed out");
        assert!(matches!(outcome, CommandRunOutcome::NeedsForceKill));
        control.request_force_kill();
        let _ = finish_cancelled_child(&control, String::new(), String::new());
    }

    #[test]
    #[cfg(unix)]
    fn run_command_cancellable_completes_with_control() {
        let control = OperationControl::new();
        let outcome =
            run_command_cancellable("echo", &["with-control".into()], Some(&control)).unwrap();
        assert!(matches!(
            outcome,
            CommandRunOutcome::Completed(ref out) if out.success()
                && out.stdout.contains("with-control")
        ));
    }

    #[test]
    #[cfg(unix)]
    fn run_command_cancellable_force_kill() {
        use std::time::Duration;

        let control = OperationControl::new();
        let ctrl = control.clone();
        let trigger = thread::spawn(move || {
            thread::sleep(Duration::from_millis(100));
            ctrl.request_force_kill();
        });
        let outcome = run_command_cancellable("sleep", &["30".into()], Some(&control)).unwrap();
        trigger.join().unwrap();
        assert!(matches!(
            outcome,
            CommandRunOutcome::Cancelled | CommandRunOutcome::NeedsForceKill
        ));
    }

    #[test]
    #[cfg(unix)]
    fn run_command_streaming_cancellable_force_kill() {
        use std::time::Duration;

        let control = OperationControl::new();
        let ctrl = control.clone();
        let trigger = thread::spawn(move || {
            thread::sleep(Duration::from_millis(100));
            ctrl.request_force_kill();
        });
        let outcome =
            run_command_streaming_cancellable("sleep", &["30".into()], |_| {}, Some(&control))
                .unwrap();
        trigger.join().unwrap();
        assert!(matches!(
            outcome,
            CommandRunOutcome::Cancelled | CommandRunOutcome::NeedsForceKill
        ));
    }
}
