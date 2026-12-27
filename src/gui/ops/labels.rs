use super::super::state::AppState;
use super::super::OperationMode;
use crate::drive::Drive;
use crate::i18n::{t, L10nKey};

pub fn drive_label(drive: &Drive) -> String {
    if drive.vendor.is_empty() {
        return drive.device.clone();
    }
    let parts = [
        drive.device.as_str(),
        drive.vendor.as_str(),
        drive.product.as_str(),
        drive.revision.as_str(),
        drive.serial.as_str(),
    ];
    let mut label = String::with_capacity(parts.iter().map(|part| part.len()).sum::<usize>() + 4);
    let mut needs_space = false;
    for part in parts {
        if part.is_empty() {
            continue;
        }
        if needs_space {
            label.push(' ');
        }
        label.push_str(part);
        needs_space = true;
    }
    label
}

pub fn flash_mode_label_str(state: &AppState) -> &'static str {
    let lang = state.chrome.resolved_lang;
    match state.operation_mode {
        OperationMode::Read => t(L10nKey::TabRead, lang),
        OperationMode::Recover => t(L10nKey::FlashModeRecover, lang),
        OperationMode::Write => {
            if state.flash.include_boot_loader {
                t(L10nKey::FlashModeBootloader, lang)
            } else if state.flash.encrypted_write {
                t(L10nKey::FlashModeEncrypted, lang)
            } else {
                t(L10nKey::FlashModeStandard, lang)
            }
        }
    }
}

/// Human-readable flash/write mode for the confirmation summary.
pub fn flash_mode_label(state: &AppState) -> &'static str {
    flash_mode_label_str(state)
}

pub fn firmware_sha_prefix_str(state: &AppState) -> &str {
    state
        .flash
        .firmware_resolved
        .as_ref()
        .map(|resolved| &resolved.identification.sha256[..8])
        .unwrap_or_else(|| t(L10nKey::LabelNotAvailable, state.chrome.resolved_lang))
}

/// First 8 hex chars of the loaded firmware SHA-256 (from the stored
/// identification — never recomputed per frame), or localized N/A.
pub fn firmware_sha_prefix(state: &AppState) -> &str {
    firmware_sha_prefix_str(state)
}

pub fn firmware_basename_str(state: &AppState) -> &str {
    let path = state.flash.firmware_path.as_str();
    if path.is_empty() {
        return t(L10nKey::LabelNotAvailable, state.chrome.resolved_lang);
    }
    std::path::Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(path)
}

/// Basename of the selected firmware path, or localized N/A.
pub fn firmware_basename(state: &AppState) -> &str {
    firmware_basename_str(state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui::ops::testkit::*;

    #[test]
    fn drive_label_with_vendor() {
        let d = test_drive();
        let label = drive_label(&d);
        assert!(label.contains("HL-DT-ST"));
        assert!(label.contains("BU40N"));
        assert!(label.contains("1.03"));
        assert!(label.contains("/dev/sr0"));
    }

    #[test]
    fn flash_mode_label_read() {
        let mut state = AppState::new_no_backend();
        state.operation_mode = OperationMode::Read;
        assert!(flash_mode_label(&state).contains("Read"));
    }

    #[test]
    fn flash_mode_label_write_standard() {
        let mut state = AppState::new_no_backend();
        state.operation_mode = OperationMode::Write;
        assert!(flash_mode_label(&state).contains("Standard"));
    }

    #[test]
    fn firmware_sha_prefix_with_data() {
        let mut state = AppState::new_no_backend();
        let data = vec![1, 2, 3, 4];
        state.flash.firmware_resolved = Some(crate::firmware_db::identify(&data));
        state.flash.firmware_data = Some(data.clone());
        let prefix = firmware_sha_prefix(&state);
        assert_eq!(prefix, &crate::firmware_db::sha256_hex(&data)[..8]);
    }

    #[test]
    fn flash_mode_label_bootloader() {
        let mut state = AppState::new_no_backend();
        state.operation_mode = OperationMode::Write;
        state.flash.include_boot_loader = true;
        assert!(flash_mode_label(&state).contains("Boot"));
    }

    #[test]
    fn flash_mode_label_write_encrypted() {
        let mut state = AppState::new_no_backend();
        state.operation_mode = OperationMode::Write;
        state.flash.encrypted_write = true;
        assert!(flash_mode_label(&state).contains("Encrypted"));
    }

    #[test]
    fn flash_mode_label_recover() {
        let mut state = AppState::new_no_backend();
        state.operation_mode = OperationMode::Recover;
        assert!(flash_mode_label(&state).contains("Recovery"));
    }

    #[test]
    fn firmware_sha_prefix_without_data() {
        let state = AppState::new_no_backend();
        assert_eq!(firmware_sha_prefix(&state), "N/A");
    }

    #[test]
    fn firmware_basename_empty_path() {
        let state = AppState::new_no_backend();
        assert!(firmware_basename(&state).contains("N/A"));
    }

    #[test]
    fn firmware_basename_from_path() {
        let mut state = AppState::new_no_backend();
        state.flash.firmware_path = "/tmp/firmware/test_fw.bin".into();
        assert_eq!(firmware_basename(&state), "test_fw.bin");
    }

    #[test]
    fn drive_label_without_vendor() {
        let d = Drive {
            device: "/dev/sr0".into(),
            vendor: String::new(),
            product: String::new(),
            revision: String::new(),
            ..Default::default()
        };
        let label = drive_label(&d);
        assert_eq!(label, "/dev/sr0");
    }

    #[test]
    fn drive_label_includes_serial_when_present() {
        let mut d = test_drive();
        d.serial = "MODJ9TK3546".into();
        let label = drive_label(&d);
        assert!(label.contains("MODJ9TK3546"), "label={label}");
    }

    #[test]
    fn drive_label_without_serial_omits_extra_token() {
        let d = Drive {
            device: "/dev/sr0".into(),
            vendor: "VENDOR".into(),
            product: "PRODUCT".into(),
            revision: "REV".into(),
            ..Default::default()
        };
        assert_eq!(drive_label(&d), "/dev/sr0 VENDOR PRODUCT REV");
    }
}
