use std::process::{Child, ChildStderr, ChildStdout, Command, Stdio};
use std::sync::mpsc;
use std::thread;

use super::control::{finish_cancelled_child, OperationControl, POLL_INTERVAL};
use super::outcome::{CommandOutput, CommandRunOutcome};
use super::stream::{collect_lossy_lines, for_each_lossy_line_ref};

fn spawn_with_pipes(
    program: &str,
    args: &[String],
) -> Result<(Child, ChildStdout, ChildStderr), String> {
    let mut child = Command::new(program)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("failed to run {program}: {e}"))?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "failed to capture stdout".to_string())?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| "failed to capture stderr".to_string())?;

    Ok((child, stdout, stderr))
}

pub fn run_command_cancellable(
    program: &str,
    args: &[String],
    control: Option<&OperationControl>,
) -> Result<CommandRunOutcome, String> {
    let (child, stdout, stderr) = spawn_with_pipes(program, args)?;

    let stdout_handle = thread::spawn(move || collect_lossy_lines(stdout));
    let stderr_handle = thread::spawn(move || collect_lossy_lines(stderr));

    let mut owned_child = Some(child);
    if let Some(control) = control {
        let child = owned_child
            .take()
            .ok_or_else(|| "child process handle missing".to_string())?;
        control.register_child(child);
        loop {
            if control.is_cancel_requested() || control.is_force_kill_requested() {
                let outcome = finish_cancelled_child(control, String::new(), String::new())?;
                join_pipe_readers(stdout_handle, stderr_handle, &outcome);
                return Ok(outcome);
            }
            if !control.is_child_running() {
                break;
            }
            thread::sleep(POLL_INTERVAL);
        }
        let stdout = stdout_handle
            .join()
            .map_err(|_| "stdout reader panicked".to_string())?;
        let stderr = stderr_handle
            .join()
            .map_err(|_| "stderr reader panicked".to_string())?;
        return completed_or_cancelled_after_pipes(control, stdout, stderr);
    }

    let status = owned_child
        .take()
        .ok_or_else(|| "child process handle missing".to_string())?
        .wait()
        .map_err(|e| e.to_string())?;
    let stdout = stdout_handle
        .join()
        .map_err(|_| "stdout reader panicked".to_string())?;
    let stderr = stderr_handle
        .join()
        .map_err(|_| "stderr reader panicked".to_string())?;

    Ok(CommandRunOutcome::Completed(CommandOutput {
        status,
        stdout,
        stderr,
    }))
}

/// Run a command, invoking `on_line` for each stdout/stderr line as it arrives (cancellable).
pub fn run_command_streaming_cancellable<F>(
    program: &str,
    args: &[String],
    mut on_line: F,
    control: Option<&OperationControl>,
) -> Result<CommandRunOutcome, String>
where
    F: FnMut(&str),
{
    let (child, stdout, stderr) = spawn_with_pipes(program, args)?;

    enum PipeLine {
        Out(String),
        Err(String),
    }

    let (tx, rx) = mpsc::channel::<PipeLine>();
    let tx_out = tx.clone();

    let stdout_handle = thread::spawn(move || {
        for_each_lossy_line_ref(stdout, |line| {
            let _ = tx_out.send(PipeLine::Out(line.to_string()));
        });
    });

    let tx_err = tx.clone();
    let stderr_handle = thread::spawn(move || {
        for_each_lossy_line_ref(stderr, |line| {
            let _ = tx_err.send(PipeLine::Err(line.to_string()));
        });
    });

    drop(tx);

    let mut owned_child = Some(child);
    if let Some(control) = control {
        let child = owned_child
            .take()
            .ok_or_else(|| "child process handle missing".to_string())?;
        control.register_child(child);
    }

    let mut stdout_buf = String::new();
    let mut stderr_buf = String::new();
    let mut cancelled = false;
    loop {
        if let Some(control) = control {
            if control.is_cancel_requested() || control.is_force_kill_requested() {
                cancelled = true;
                break;
            }
        }
        match rx.recv_timeout(POLL_INTERVAL) {
            Ok(msg) => {
                let line = match msg {
                    PipeLine::Out(line) => {
                        if !stdout_buf.is_empty() {
                            stdout_buf.push('\n');
                        }
                        stdout_buf.push_str(&line);
                        line
                    }
                    PipeLine::Err(line) => {
                        if !stderr_buf.is_empty() {
                            stderr_buf.push('\n');
                        }
                        stderr_buf.push_str(&line);
                        line
                    }
                };
                on_line(&line);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }

    if let Some(control) = control {
        if cancelled || control.is_cancel_requested() || control.is_force_kill_requested() {
            let outcome = finish_cancelled_child(control, stdout_buf, stderr_buf)?;
            join_pipe_readers(stdout_handle, stderr_handle, &outcome);
            return Ok(outcome);
        }
        let status = control.wait_for_registered_child()?;
        stdout_handle
            .join()
            .map_err(|_| "stdout reader panicked".to_string())?;
        stderr_handle
            .join()
            .map_err(|_| "stderr reader panicked".to_string())?;
        return Ok(CommandRunOutcome::Completed(CommandOutput {
            status,
            stdout: stdout_buf,
            stderr: stderr_buf,
        }));
    }

    stdout_handle
        .join()
        .map_err(|_| "stdout reader panicked".to_string())?;
    stderr_handle
        .join()
        .map_err(|_| "stderr reader panicked".to_string())?;

    let status = owned_child
        .take()
        .ok_or_else(|| "child process handle missing".to_string())?
        .wait()
        .map_err(|e| e.to_string())?;

    Ok(CommandRunOutcome::Completed(CommandOutput {
        status,
        stdout: stdout_buf,
        stderr: stderr_buf,
    }))
}

pub(super) fn completed_or_cancelled_after_pipes(
    control: &OperationControl,
    stdout: String,
    stderr: String,
) -> Result<CommandRunOutcome, String> {
    if control.is_cancel_requested() || control.is_force_kill_requested() {
        finish_cancelled_child(control, stdout, stderr)
    } else {
        let status = control.wait_for_registered_child()?;
        Ok(CommandRunOutcome::Completed(CommandOutput {
            status,
            stdout,
            stderr,
        }))
    }
}

/// Join pipe reader threads unless the child still needs a force-kill prompt.
/// Joining while the backend is alive would block on pipe EOF indefinitely.
pub(super) fn join_pipe_readers<T>(
    stdout: thread::JoinHandle<T>,
    stderr: thread::JoinHandle<T>,
    outcome: &CommandRunOutcome,
) {
    if matches!(outcome, CommandRunOutcome::NeedsForceKill) {
        drop(stdout);
        drop(stderr);
    } else {
        let _ = stdout.join();
        let _ = stderr.join();
    }
}

/// Seam for backend process execution.
///
/// Production uses [`crate::process_runner::NativeRunner`] (coverage-ignored thin
/// adapter). Tests inject mocks that implement this trait.
pub trait ProcessRunner: Send + Sync + 'static {
    fn run_command(
        &self,
        program: &str,
        args: &[String],
        control: Option<&OperationControl>,
    ) -> Result<CommandRunOutcome, String>;

    fn run_command_streaming(
        &self,
        program: &str,
        args: &[String],
        on_line: &dyn Fn(&str),
        control: Option<&OperationControl>,
    ) -> Result<CommandRunOutcome, String>;
}
