use crate::gui::file_dialog::FileDialog;
use std::path::PathBuf;
use std::sync::Mutex;

pub(crate) use crate::drive::Drive;
#[allow(unused_imports)]
pub(crate) use crate::gui::state::{AppState, StopDialog};
#[allow(unused_imports)]
pub(crate) use crate::gui::OperationMode;
#[allow(unused_imports)]
pub(crate) use crate::i18n::{t, L10nKey, Language};

pub(crate) struct MockDialog {
    folder: Mutex<Option<PathBuf>>,
    file: Mutex<Option<PathBuf>>,
}

impl MockDialog {
    pub(crate) fn returning_nothing() -> Self {
        Self {
            folder: Mutex::new(None),
            file: Mutex::new(None),
        }
    }

    pub(crate) fn returning_folder(path: &str) -> Self {
        Self {
            folder: Mutex::new(Some(PathBuf::from(path))),
            file: Mutex::new(None),
        }
    }

    pub(crate) fn returning_file(path: &str) -> Self {
        Self {
            folder: Mutex::new(None),
            file: Mutex::new(Some(PathBuf::from(path))),
        }
    }
}

impl FileDialog for MockDialog {
    fn pick_folder(&self) -> Option<PathBuf> {
        self.folder.lock().unwrap().take()
    }

    fn pick_file_with_title(
        &self,
        _title: &str,
        _filter_name: &str,
        _extensions: &[&str],
        _initial_dir: Option<&std::path::Path>,
    ) -> Option<PathBuf> {
        self.file.lock().unwrap().take()
    }
}

pub(crate) fn no_dialog() -> MockDialog {
    MockDialog::returning_nothing()
}

pub(crate) fn mock_runner() -> std::sync::Arc<dyn crate::process::ProcessRunner> {
    std::sync::Arc::new(crate::test_support::FakeRunner::spawn_error(
        "mock: not implemented",
    ))
}

pub(crate) fn test_drive() -> Drive {
    Drive {
        device: "/dev/sr0".into(),
        vendor: "HL-DT-ST".into(),
        product: "BU40N".into(),
        revision: "1.03".into(),
        ..Default::default()
    }
}

pub(crate) fn state_with_valid_paths(suffix: &str) -> (AppState, std::path::PathBuf) {
    let temp_dir = std::env::temp_dir().join(format!("sdf_flash_test_reasons_{suffix}"));
    let _ = std::fs::create_dir_all(&temp_dir);
    let tool = temp_dir.join("sdftool_test");
    std::fs::write(&tool, b"").unwrap();
    let mut state = AppState::new_no_backend();
    state.config.tool_path = tool.to_string_lossy().to_string();
    state.config.sdf_path = String::new();
    (state, temp_dir)
}

pub(crate) fn build_sdf0_firmware(vendor: &str, model: &str, version: &str) -> Vec<u8> {
    let mut data = Vec::new();
    data.extend_from_slice(b"SDF0");
    data.extend_from_slice(&1u32.to_be_bytes());
    data.extend_from_slice(&24u32.to_be_bytes());
    data.extend_from_slice(&24u32.to_be_bytes());
    data.extend_from_slice(&0u32.to_be_bytes());
    let metadata = format!("Vendor\0{vendor}\0Model\0{model}\0Version\0{version}\0");
    let payload_offset = 24 + metadata.len() as u32;
    data.extend_from_slice(&payload_offset.to_be_bytes());
    data.extend_from_slice(metadata.as_bytes());
    data
}

#[test]
fn mock_runner_run_command_returns_err() {
    let runner = mock_runner();
    assert!(runner.run_command("anything", &[], None).is_err());
}
