use std::process::{Child, ExitStatus};
#[cfg(any(unix, windows))]
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use super::outcome::{CommandOutput, CommandRunOutcome};

/// Shared handle for cancelling a running backend process.
#[derive(Clone)]
pub struct OperationControl {
    cancel_requested: Arc<AtomicBool>,
    force_kill: Arc<AtomicBool>,
    child_exited: Arc<AtomicBool>,
    child: Arc<Mutex<Option<Child>>>,
}

impl OperationControl {
    pub fn new() -> Self {
        Self {
            cancel_requested: Arc::new(AtomicBool::new(false)),
            force_kill: Arc::new(AtomicBool::new(false)),
            child_exited: Arc::new(AtomicBool::new(false)),
            child: Arc::new(Mutex::new(None)),
        }
    }

    pub fn is_cancel_requested(&self) -> bool {
        self.cancel_requested.load(Ordering::SeqCst)
    }

    pub fn is_force_kill_requested(&self) -> bool {
        self.force_kill.load(Ordering::SeqCst)
    }

    /// Ask the backend to stop gracefully (e.g. SIGINT).
    pub fn request_graceful_cancel(&self) {
        self.cancel_requested.store(true, Ordering::SeqCst);
        let _ = self.with_child(|child| try_graceful_terminate(child));
    }

    /// Forcibly terminate the backend process.
    pub fn request_force_kill(&self) {
        self.force_kill.store(true, Ordering::SeqCst);
        self.cancel_requested.store(true, Ordering::SeqCst);
        let _ = self.with_child(|child| child.kill());
    }

    /// Block until the registered child is reaped, force-killing first if needed.
    pub fn reap_registered_child(&self) {
        let Some(mut child) = self.child.lock().ok().and_then(|mut guard| guard.take()) else {
            return;
        };
        if child.try_wait().ok().flatten().is_none() {
            let _ = child.kill();
        }
        let _ = child.wait();
        self.child_exited.store(true, Ordering::SeqCst);
    }

    /// Returns true while the registered child process is still running.
    pub fn is_child_running(&self) -> bool {
        if self.child_exited.load(Ordering::SeqCst) {
            return false;
        }
        self.child.lock().ok().is_some_and(|mut guard| {
            guard.as_mut().is_some_and(|child| {
                let running = matches!(child.try_wait(), Ok(None));
                if !running {
                    self.child_exited.store(true, Ordering::SeqCst);
                }
                running
            })
        })
    }

    pub(crate) fn register_child(&self, child: Child) {
        self.child_exited.store(false, Ordering::SeqCst);
        if let Ok(mut guard) = self.child.lock() {
            *guard = Some(child);
        }
    }

    pub(super) fn take_child(&self) -> Option<Child> {
        self.child.lock().ok().and_then(|mut guard| guard.take())
    }

    pub(super) fn wait_for_registered_child(&self) -> Result<ExitStatus, String> {
        let mut child = self
            .take_child()
            .ok_or_else(|| "child handle missing".to_string())?;
        child.wait().map_err(|e| e.to_string())
    }

    fn take_exited_child_status(&self) -> Option<ExitStatus> {
        let status = self.child_exit_status()?;
        let _ = self.take_child();
        Some(status)
    }

    fn with_child<R>(&self, f: impl FnOnce(&mut Child) -> R) -> Option<R> {
        self.child
            .lock()
            .ok()
            .and_then(|mut guard| guard.as_mut().map(f))
    }

    fn child_exit_status(&self) -> Option<ExitStatus> {
        self.child.lock().ok().and_then(|mut guard| {
            guard
                .as_mut()
                .and_then(|child| child.try_wait().ok().flatten())
        })
    }

    #[cfg(test)]
    pub(crate) fn set_cancel_requested_for_test(&self) {
        self.cancel_requested.store(true, Ordering::SeqCst);
    }
}

impl Default for OperationControl {
    fn default() -> Self {
        Self::new()
    }
}

pub(super) const GRACEFUL_CANCEL_TIMEOUT: Duration = if cfg!(test) {
    Duration::from_millis(800)
} else {
    Duration::from_secs(5)
};
pub(super) const POLL_INTERVAL: Duration = if cfg!(test) {
    Duration::from_millis(5)
} else {
    Duration::from_millis(100)
};

#[cfg(test)]
thread_local! {
    pub(super) static SKIP_GRACEFUL_TERMINATE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub(super) fn try_graceful_terminate(child: &Child) -> Result<(), String> {
    #[cfg(test)]
    if SKIP_GRACEFUL_TERMINATE.with(|skip| skip.get()) {
        let _ = child;
        return Ok(());
    }

    let pid = child.id();
    #[cfg(unix)]
    {
        let status = Command::new("kill")
            .args(["-INT", &pid.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| format!("failed to send SIGINT to {pid}: {e}"))?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("kill -INT {pid} exited with {status}"))
        }
    }
    #[cfg(windows)]
    {
        let status = Command::new("taskkill")
            .args(["/PID", &pid.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| format!("failed to request graceful stop for {pid}: {e}"))?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("taskkill /PID {pid} exited with {status}"))
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        Err(format!(
            "graceful stop is unsupported for {pid} on this platform"
        ))
    }
}

pub(super) fn finish_cancelled_child(
    control: &OperationControl,
    stdout: String,
    stderr: String,
) -> Result<CommandRunOutcome, String> {
    if !control.is_cancel_requested() && !control.is_force_kill_requested() {
        if let Some(status) = control.take_exited_child_status() {
            return Ok(CommandRunOutcome::Completed(CommandOutput {
                status,
                stdout,
                stderr,
            }));
        }
    }

    if !control.is_force_kill_requested() {
        let _ = control.with_child(|child| try_graceful_terminate(child));
    }

    let deadline = Instant::now() + GRACEFUL_CANCEL_TIMEOUT;
    loop {
        if control.take_exited_child_status().is_some() {
            return Ok(CommandRunOutcome::Cancelled);
        }
        if control.is_force_kill_requested() {
            let _ = control.with_child(|child| child.kill());
            continue;
        }
        if Instant::now() >= deadline && !control.is_force_kill_requested() {
            return Ok(CommandRunOutcome::NeedsForceKill);
        }
        thread::sleep(POLL_INTERVAL);
    }
}
