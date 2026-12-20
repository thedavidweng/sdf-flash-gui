//! Firmware load and recovery-token extraction.
use crate::firmware_db;
use crate::gui::file_dialog::FileDialog;
use crate::gui::state::AppState;
use crate::i18n::{log_error, t, t_with_args, L10nKey};
use crate::orchestration;

/// Display label for a firmware candidate path (basename, or full path as fallback).
pub(crate) fn firmware_picker_label(path: &str) -> String {
    std::path::Path::new(path)
        .file_name()
        .and_then(|n| n.to_str())
        .map(str::to_string)
        .unwrap_or_else(|| path.to_string())
}

pub fn load_firmware(state: &mut AppState, path: &str) {
    let lang = state.chrome.resolved_lang;
    state.flash.firmware_path = path.to_string();
    state.flash.cross_flash_confirmed = false;
    state.flash.firmware_resolved = None;
    state.flash.firmware_form_factor = crate::platform::DriveFormFactor::Unknown;
    state.flash.firmware_file_encrypted = None;
    let oversized =
        std::fs::metadata(path).is_ok_and(|m| m.len() > firmware_db::MAX_FIRMWARE_BYTES);
    let mut loaded_log_details = None;
    if oversized {
        state.log(&t_with_args(
            L10nKey::LogFirmwareTooLarge,
            lang,
            &[
                ("path", path),
                ("limit", &firmware_db::MAX_FIRMWARE_BYTES.to_string()),
            ],
        ));
        state.flash.firmware_data = None;
    } else {
        match std::fs::read(path) {
            Ok(data) => {
                if data.is_empty() {
                    state.log(&t_with_args(
                        L10nKey::LogFirmwareEmpty,
                        lang,
                        &[("path", path)],
                    ));
                    state.flash.firmware_data = None;
                } else {
                    let resolved = firmware_db::identify(&data);
                    loaded_log_details =
                        Some((data.len(), resolved.identification.sha256[..16].to_string()));
                    state.flash.firmware_form_factor = resolved.form_factor;
                    state.flash.firmware_file_encrypted = resolved.encrypted;
                    state.flash.firmware_resolved = Some(resolved);
                    state.flash.firmware_data = Some(data);
                }
            }
            Err(e) => {
                state.log(&t_with_args(
                    L10nKey::LogFirmwareReadFailed,
                    lang,
                    &[("path", path), ("error", &e.to_string())],
                ));
                state.flash.firmware_data = None;
            }
        }
    }

    state.recompute_encrypted_write();

    if let Some(parent) = std::path::Path::new(path).parent() {
        state.flash.firmware_candidates = std::fs::read_dir(parent)
            .map(|entries| {
                let mut files: Vec<String> = entries
                    .filter_map(|e| e.ok())
                    .map(|e| e.path())
                    .filter(|p| p.extension().is_some_and(|ext| ext == "bin"))
                    .map(|p| p.to_string_lossy().to_string())
                    .collect();
                files.sort();
                files
            })
            .unwrap_or_default();
    }

    state.flash.firmware_picker_items = state
        .flash
        .firmware_candidates
        .iter()
        .map(|path| (firmware_picker_label(path), path.clone()))
        .collect();

    if let Some((size, hash)) = loaded_log_details {
        state.log(&t_with_args(
            L10nKey::LogFirmwareLoaded,
            lang,
            &[("path", path), ("size", &size.to_string()), ("hash", &hash)],
        ));
    }
}

pub fn prompt_recovery_wrong_firmware(state: &mut AppState, dialog: &impl FileDialog) {
    if !state.flash.wrong_firmware_path.is_empty() {
        return;
    }
    let lang = state.chrome.resolved_lang;
    state.log(t(L10nKey::LogRecoverSelectWrongFw, lang));
    if let Some(file) = dialog.pick_file_with_title(
        t(L10nKey::DialogTitleWrongFirmware, lang),
        t(L10nKey::DialogFilterFirmware, lang),
        &["bin"],
        None,
    ) {
        state.flash.wrong_firmware_path = file.to_string_lossy().to_string();
        extract_recovery_token_from_wrong_firmware(state);
    }
}

pub fn extract_recovery_token_from_wrong_firmware(state: &mut AppState) {
    if state.flash.wrong_firmware_path.is_empty() {
        return;
    }
    let lang = state.chrome.resolved_lang;
    let path = state.flash.wrong_firmware_path.clone();
    match orchestration::resolve_recovery_token(Some(&path), None) {
        Ok(token) => {
            state.flash.recovery_token = token.clone();
            state.log(&t_with_args(
                L10nKey::LogRecoveryTokenExtracted,
                lang,
                &[("token", &token)],
            ));
        }
        Err(e) => state.log(&log_error(lang, &e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui::ops::testkit::*;

    #[test]
    fn load_firmware_nonexistent() {
        let mut state = AppState::new_no_backend();
        load_firmware(&mut state, "/nonexistent/path/fw.bin");
        assert!(state.flash.firmware_data.is_none());
        assert!(state.flash.firmware_path == "/nonexistent/path/fw.bin");
        assert!(state.runtime.log_text.contains("ERROR"));
    }

    #[test]
    fn load_firmware_rejects_oversized_file() {
        let dir = std::env::temp_dir().join("sdf_flash_test_oversized_fw");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("huge.bin");
        let f = std::fs::File::create(&file).unwrap();
        f.set_len(crate::firmware_db::MAX_FIRMWARE_BYTES + 1)
            .unwrap();
        drop(f);
        let mut state = AppState::new_no_backend();
        load_firmware(&mut state, &file.to_string_lossy());
        let _ = std::fs::remove_dir_all(&dir);
        assert!(state.flash.firmware_data.is_none());
        assert!(state.flash.firmware_resolved.is_none());
        assert!(state.runtime.log_text.contains("too large"));
    }

    #[test]
    fn load_firmware_empty_file() {
        let dir = std::env::temp_dir().join("sdf_flash_test_load_fw");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("empty.bin");
        std::fs::write(&file, b"").unwrap();
        let mut state = AppState::new_no_backend();
        load_firmware(&mut state, &file.to_string_lossy());
        assert!(state.flash.firmware_data.is_none());
        assert!(state.runtime.log_text.contains("empty"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_firmware_valid() {
        let dir = std::env::temp_dir().join("sdf_flash_test_load_fw_valid");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("valid.bin");
        std::fs::write(&file, &[0u8; 1024]).unwrap();
        let mut state = AppState::new_no_backend();
        load_firmware(&mut state, &file.to_string_lossy());
        assert!(state.flash.firmware_data.is_some());
        assert_eq!(state.flash.firmware_data.as_ref().unwrap().len(), 1024);
        assert!(state.runtime.log_text.contains("Loaded firmware"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn extract_recovery_token_from_wrong_firmware_empty_path() {
        let mut state = AppState::new_no_backend();
        state.flash.wrong_firmware_path = String::new();
        extract_recovery_token_from_wrong_firmware(&mut state);
        assert!(state.runtime.log_text.is_empty());
    }

    #[test]
    fn extract_recovery_token_from_wrong_firmware_nonexistent() {
        let mut state = AppState::new_no_backend();
        state.flash.wrong_firmware_path = "/nonexistent/fw.bin".into();
        extract_recovery_token_from_wrong_firmware(&mut state);
        assert!(state.runtime.log_text.contains("ERROR"));
    }

    #[test]
    fn extract_recovery_token_from_wrong_firmware_valid() {
        let dir = std::env::temp_dir().join("sdf_flash_test_extract_token");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("wrong.bin");
        let mut data = vec![0u8; 12_288 + 16];
        data[12_288..12_304].copy_from_slice(b"ABCDEFGHIJKLMNOP");
        std::fs::write(&file, &data).unwrap();

        let mut state = AppState::new_no_backend();
        state.flash.wrong_firmware_path = file.to_string_lossy().to_string();
        extract_recovery_token_from_wrong_firmware(&mut state);
        assert_eq!(state.flash.recovery_token, "ABCDEFGHIJKLMNOP");
        assert!(state.runtime.log_text.contains("Extracted"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn extract_recovery_token_from_wrong_firmware_too_short() {
        let dir = std::env::temp_dir().join("sdf_flash_test_extract_short");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("short.bin");
        std::fs::write(&file, &[0u8; 100]).unwrap();

        let mut state = AppState::new_no_backend();
        state.flash.wrong_firmware_path = file.to_string_lossy().to_string();
        extract_recovery_token_from_wrong_firmware(&mut state);
        assert!(state.runtime.log_text.contains("ERROR"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn prompt_recovery_wrong_firmware_already_set() {
        let mut state = AppState::new_no_backend();
        state.flash.wrong_firmware_path = "/some/path.bin".into();
        prompt_recovery_wrong_firmware(&mut state, &no_dialog());
        assert!(state.runtime.log_text.is_empty());
    }

    #[test]
    fn load_firmware_root_path_no_parent() {
        let mut state = AppState::new_no_backend();
        load_firmware(&mut state, "/");
        assert!(state.flash.firmware_candidates.is_empty());
    }

    #[test]
    fn firmware_picker_label_basename_and_fallback() {
        assert_eq!(firmware_picker_label("/tmp/fw.bin"), "fw.bin");
        assert_eq!(firmware_picker_label(""), "");
        assert_eq!(firmware_picker_label(".."), "..");
    }

    #[test]
    fn load_firmware_populates_candidates() {
        let dir = std::env::temp_dir().join("sdf_flash_test_fw_candidates");
        let _ = std::fs::create_dir_all(&dir);
        std::fs::write(dir.join("a.bin"), &[0u8; 10]).unwrap();
        std::fs::write(dir.join("b.bin"), &[0u8; 20]).unwrap();
        std::fs::write(dir.join("c.txt"), b"not a bin").unwrap();

        let mut state = AppState::new_no_backend();
        load_firmware(&mut state, &dir.join("a.bin").to_string_lossy());
        assert!(state.flash.firmware_data.is_some());
        assert!(state
            .flash
            .firmware_candidates
            .iter()
            .any(|p| p.contains("a.bin")));
        assert!(state
            .flash
            .firmware_candidates
            .iter()
            .any(|p| p.contains("b.bin")));
        assert!(!state
            .flash
            .firmware_candidates
            .iter()
            .any(|p| p.contains("c.txt")));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn prompt_recovery_wrong_firmware_dialog_no_selection() {
        let mut state = AppState::new_no_backend();
        prompt_recovery_wrong_firmware(&mut state, &no_dialog());
        assert!(state.runtime.log_text.contains("Recover"));
        assert!(state.flash.wrong_firmware_path.is_empty());
    }

    #[test]
    fn prompt_recovery_wrong_firmware_dialog_with_selection() {
        let dir = std::env::temp_dir().join("sdf_flash_test_prompt");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("wrong.bin");
        let mut data = vec![0u8; 12_288 + 16];
        data[12_288..12_304].copy_from_slice(b"ABCDEFGHIJKLMNOP");
        std::fs::write(&file, &data).unwrap();

        let mut state = AppState::new_no_backend();
        let dialog = MockDialog::returning_file(&file.to_string_lossy());
        prompt_recovery_wrong_firmware(&mut state, &dialog);
        assert_eq!(state.flash.wrong_firmware_path, file.to_string_lossy());
        assert_eq!(state.flash.recovery_token, "ABCDEFGHIJKLMNOP");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn load_firmware_sets_form_factor_from_sdf_metadata() {
        let dir = std::env::temp_dir().join("sdf_flash_test_load_fw_ff");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("BU40N_fw.bin");
        let firmware = build_sdf0_firmware("HL-DT-ST", "BU40N", "1.03");
        std::fs::write(&file, &firmware).unwrap();
        let mut state = AppState::new_no_backend();
        load_firmware(&mut state, &file.to_string_lossy());
        assert_eq!(
            state.flash.firmware_form_factor,
            crate::platform::DriveFormFactor::Slim
        );
        let resolved = state.flash.firmware_resolved.as_ref().unwrap();
        assert!(resolved.sdf_info.is_some());
        assert_eq!(
            resolved.sdf_info.as_ref().unwrap().model.as_deref(),
            Some("BU40N")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_firmware_sets_form_factor_desktop() {
        let dir = std::env::temp_dir().join("sdf_flash_test_load_fw_desktop");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("WH16NS60_fw.bin");
        let firmware = build_sdf0_firmware("HL-DT-ST", "WH16NS60", "1.02");
        std::fs::write(&file, &firmware).unwrap();
        let mut state = AppState::new_no_backend();
        load_firmware(&mut state, &file.to_string_lossy());
        assert_eq!(
            state.flash.firmware_form_factor,
            crate::platform::DriveFormFactor::Desktop
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_firmware_resets_cross_flash_confirmed() {
        let dir = std::env::temp_dir().join("sdf_flash_test_load_fw_reset");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("fw.bin");
        std::fs::write(&file, &[0u8; 1024]).unwrap();
        let mut state = AppState::new_no_backend();
        state.flash.cross_flash_confirmed = true;
        load_firmware(&mut state, &file.to_string_lossy());
        assert!(!state.flash.cross_flash_confirmed);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_firmware_identifies_known_firmware_by_hash() {
        let dir = std::env::temp_dir().join("sdf_flash_test_known_hash");
        let _ = std::fs::create_dir_all(&dir);
        let mut data = vec![0u8; 40000];
        let boot = b"MT1959 Boot JB8 ";
        data[12288..12288 + boot.len()].copy_from_slice(boot);
        let model = b"BW-16D1HT";
        data[37600..37600 + model.len()].copy_from_slice(model);
        let file = dir.join("renamed_firmware.bin");
        std::fs::write(&file, &data).unwrap();
        let mut state = AppState::new_no_backend();
        load_firmware(&mut state, &file.to_string_lossy());
        assert_eq!(
            state.flash.firmware_form_factor,
            crate::platform::DriveFormFactor::Desktop
        );
        let id = state.flash.firmware_resolved.as_ref().unwrap();
        assert_eq!(
            id.identification.binary_info.pcb_type.as_deref(),
            Some("JB8")
        );
        assert_eq!(
            id.identification.binary_info.model.as_deref(),
            Some("BW-16D1HT")
        );
        assert!(id.identification.known.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_firmware_identifies_slim_by_pcb_type() {
        let dir = std::env::temp_dir().join("sdf_flash_test_slim_pcb");
        let _ = std::fs::create_dir_all(&dir);
        let mut data = vec![0u8; 40000];
        let boot = b"MT1959 Boot BU5 ";
        data[12288..12288 + boot.len()].copy_from_slice(boot);
        let model = b"BU40N";
        data[37900..37900 + model.len()].copy_from_slice(model);
        let file = dir.join("whatever_name.bin");
        std::fs::write(&file, &data).unwrap();
        let mut state = AppState::new_no_backend();
        load_firmware(&mut state, &file.to_string_lossy());
        assert_eq!(
            state.flash.firmware_form_factor,
            crate::platform::DriveFormFactor::Slim
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_firmware_unknown_binary_gets_unknown_form_factor() {
        let dir = std::env::temp_dir().join("sdf_flash_test_unknown_bin");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("mystery.bin");
        std::fs::write(&file, &[0u8; 100]).unwrap();
        let mut state = AppState::new_no_backend();
        load_firmware(&mut state, &file.to_string_lossy());
        assert_eq!(
            state.flash.firmware_form_factor,
            crate::platform::DriveFormFactor::Unknown
        );
        let id = state.flash.firmware_resolved.as_ref().unwrap();
        assert!(id.identification.known.is_none());
        assert!(id.identification.binary_info.pcb_type.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_firmware_resets_encrypted_to_probe_value() {
        let dir = std::env::temp_dir().join("sdf_flash_test_probe_enc");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("HL-DT-ST_BW-16D1HT_3.10.bin");
        std::fs::write(&file, &[0u8; 100]).unwrap();
        let mut state = AppState::new_no_backend();
        state.drive.drive_encrypted_firmware = true;
        state.flash.encrypted_write = false;
        load_firmware(&mut state, &file.to_string_lossy());
        assert!(
            state.flash.encrypted_write,
            "encrypted_write should reset to probe-detected value"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_firmware_detects_encrypted_firmware_file_even_when_drive_not_encrypted() {
        let dir = std::env::temp_dir().join("sdf_flash_test_fw_enc");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("DE_LG_BP50NB40_1.03_MK.bin");
        let mut data = vec![0u8; 1_400_000];
        let date = b"212005070917";
        data[1_370_000..1_370_000 + date.len()].copy_from_slice(date);
        std::fs::write(&file, &data).unwrap();

        let mut state = AppState::new_no_backend();
        state.drive.drive_encrypted_firmware = false;
        state.flash.encrypted_write = false;
        load_firmware(&mut state, &file.to_string_lossy());
        assert!(
            state.flash.encrypted_write,
            "encrypted_write must be true when firmware file is encrypted, even if drive is not"
        );
        assert_eq!(state.flash.firmware_file_encrypted, Some(true));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_firmware_non_encrypted_firmware_file_with_non_encrypted_drive() {
        let dir = std::env::temp_dir().join("sdf_flash_test_fw_nonenc");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("DE_LG_WH16NS60_1.02_MK.bin");
        let mut data = vec![0u8; 1_400_000];
        let date = b"211810291936";
        data[1_370_000..1_370_000 + date.len()].copy_from_slice(date);
        std::fs::write(&file, &data).unwrap();

        let mut state = AppState::new_no_backend();
        state.drive.drive_encrypted_firmware = false;
        load_firmware(&mut state, &file.to_string_lossy());
        assert!(
            !state.flash.encrypted_write,
            "encrypted_write should be false when neither drive nor firmware is encrypted"
        );
        assert_eq!(state.flash.firmware_file_encrypted, Some(false));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_firmware_encrypted_file_and_encrypted_drive() {
        let dir = std::env::temp_dir().join("sdf_flash_test_both_enc");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("DE_LG_BP50NB40_1.03_MK.bin");
        let mut data = vec![0u8; 1_400_000];
        let date = b"212005070917";
        data[1_370_000..1_370_000 + date.len()].copy_from_slice(date);
        std::fs::write(&file, &data).unwrap();

        let mut state = AppState::new_no_backend();
        state.drive.drive_encrypted_firmware = true;
        load_firmware(&mut state, &file.to_string_lossy());
        assert!(state.flash.encrypted_write);
        assert_eq!(state.flash.firmware_file_encrypted, Some(true));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
