//! In-app update checks via `cargo-packager-updater` (minisign-verified).
//!
//! One manifest per platform is uploaded with each release; the endpoint URL
//! templates `{{target}}` and `{{arch}}` are filled in by the updater crate.

/// Public key matching the minisign private key used to sign update payloads
/// in the release workflow (`CARGO_PACKAGER_SIGN_PRIVATE_KEY`).
pub const PUBKEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDJDQTQ4MzY5RUI5QzBGREIKUldUYkQ1enJhWU9rTEVMVk12ak84Y21UeGlSNnBTWGgzZ2lSQlZTWlNLZ2VVQklJRGIrSkpsMjYK";

/// Release manifest endpoint; `{{target}}`/`{{arch}}` are substituted by
/// `cargo-packager-updater` with `macos`/`windows`/`linux` and the arch.
pub const ENDPOINT: &str = "https://github.com/thedavidweng/sdf-flash-gui/releases/latest/download/update-{{target}}-{{arch}}.json";

/// Self-updates are offered on macOS and Windows; on Linux only AppImage
/// installs self-update (`.deb` installs are updated by the package manager).
/// On macOS the install must run from inside an `.app` bundle: the updater
/// replaces the bundle in place, and a bare build binary's parent directory
/// is not one.
pub fn supported() -> bool {
    if cfg!(windows) {
        return true;
    }
    if cfg!(target_os = "macos") {
        return std::env::current_exe()
            .map(|exe| exe.to_string_lossy().contains(".app/Contents/MacOS"))
            .unwrap_or(false);
    }
    std::env::var_os("APPIMAGE").is_some()
}

pub use cargo_packager_updater::Update;

/// Abstraction over the network check so tests can stub it.
pub trait Checker {
    fn check(&self) -> Option<Update>;
}

pub struct RemoteChecker;

impl Checker for RemoteChecker {
    fn check(&self) -> Option<Update> {
        check_remote().ok().flatten()
    }
}

fn check_remote() -> cargo_packager_updater::Result<Option<Update>> {
    let config = cargo_packager_updater::Config {
        endpoints: vec![ENDPOINT.parse()?],
        pubkey: PUBKEY.into(),
        ..Default::default()
    };
    let current = semver::Version::parse(env!("CARGO_PKG_VERSION"))?;
    cargo_packager_updater::check_update(current, config)
}

/// Spawn the update check on a background thread, invoking `notify` when an
/// update was found and delivered (used to wake the GUI). Errors are
/// swallowed here; callers log nothing and show nothing, per spec.
pub fn spawn_check(
    checker: impl Checker + Send + 'static,
    notify: impl Fn() + Send + 'static,
) -> std::sync::mpsc::Receiver<Update> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        if let Some(update) = checker.check() {
            if tx.send(update).is_ok() {
                notify();
            }
        }
    });
    rx
}

/// Relaunch the freshly installed executable and exit this process.
/// Never returns: used after a successful install on macOS and Linux
/// (on Windows the installer relaunches the app itself).
pub fn relaunch() -> ! {
    let exe = relaunch_exe();
    let _ = std::process::Command::new(exe).spawn();
    std::process::exit(0);
}

/// Executable to relaunch after an update installs: the AppImage on Linux
/// when running as one, otherwise the current executable.
pub fn relaunch_exe() -> std::path::PathBuf {
    #[cfg(target_os = "linux")]
    if let Some(appimage) = std::env::var_os("APPIMAGE") {
        return std::path::PathBuf::from(appimage);
    }
    std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from("sdf-flash-gui"))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct NoUpdate;
    impl Checker for NoUpdate {
        fn check(&self) -> Option<Update> {
            None
        }
    }

    #[test]
    fn endpoint_uses_latest_release_and_templates() {
        assert!(ENDPOINT.starts_with(
            "https://github.com/thedavidweng/sdf-flash-gui/releases/latest/download/"
        ));
        assert!(ENDPOINT.contains("{{target}}"));
        assert!(ENDPOINT.contains("{{arch}}"));
        assert!(ENDPOINT.ends_with(".json"));
    }

    #[test]
    fn pubkey_is_base64_minisign_key() {
        assert!(!PUBKEY.is_empty());
        assert!(PUBKEY
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '/' || c == '='));
    }

    #[test]
    fn supported_matches_platform_rules() {
        let expected = if cfg!(windows) {
            true
        } else if cfg!(target_os = "macos") {
            std::env::current_exe()
                .map(|exe| exe.to_string_lossy().contains(".app/Contents/MacOS"))
                .unwrap_or(false)
        } else {
            std::env::var_os("APPIMAGE").is_some()
        };
        assert_eq!(supported(), expected);
    }

    #[test]
    fn supported_is_false_without_appimage_on_linux() {
        if cfg!(not(any(target_os = "macos", windows))) && std::env::var_os("APPIMAGE").is_none() {
            assert!(!supported());
        }
    }

    #[test]
    fn supported_is_true_on_windows() {
        if cfg!(windows) {
            assert!(supported());
        }
    }

    #[test]
    fn spawn_check_with_no_update_yields_empty_channel() {
        let notified = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = notified.clone();
        let rx = spawn_check(NoUpdate, move || {
            flag.store(true, std::sync::atomic::Ordering::SeqCst);
        });
        assert!(rx.try_recv().is_err());
        assert!(!notified.load(std::sync::atomic::Ordering::SeqCst));
    }

    #[test]
    fn relaunch_exe_prefers_appimage_on_linux() {
        let exe = relaunch_exe();
        if cfg!(target_os = "linux") && std::env::var_os("APPIMAGE").is_some() {
            assert_eq!(
                exe,
                std::path::PathBuf::from(std::env::var_os("APPIMAGE").unwrap())
            );
        } else {
            assert!(exe.is_absolute() || exe == std::path::PathBuf::from("sdf-flash-gui"));
        }
    }

    #[test]
    fn current_version_parses_as_semver() {
        assert!(semver::Version::parse(env!("CARGO_PKG_VERSION")).is_ok());
    }
}
