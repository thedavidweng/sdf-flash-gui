//! Firmware identification by binary content analysis and known-hash lookup.
//!
//! Firmware files in the wild are often renamed during distribution, so
//! filename-based heuristics are unreliable. This module extracts metadata
//! directly from the firmware binary and matches against a database of
//! known firmware hashes.

mod analyze;
mod db;

pub use db::{
    compare_versions, encrypted_write_required, extract_firmware_date_from_text, sha256_hex,
    FlashDirection, KnownFirmware, ENCRYPTED_FIRMWARE_YEAR_THRESHOLD, KNOWN_FIRMWARES,
};

use crate::platform::DriveFormFactor;
use crate::sdf;
use db::lookup_known_firmware;

/// Upper bound for loading a firmware file into memory. Real MT1959 firmware
/// images are ~2 MiB; anything near this limit is not a firmware file.
pub const MAX_FIRMWARE_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct FirmwareSdfInfo {
    pub model: Option<String>,
}

fn check_firmware_sdf(firmware_data: &[u8]) -> Option<FirmwareSdfInfo> {
    if !firmware_data.starts_with(crate::sdf::SDF0_MAGIC) {
        return None;
    }
    let mut cursor = std::io::Cursor::new(firmware_data);
    let container = sdf::parse_sdf0(&mut cursor).ok()?;
    Some(FirmwareSdfInfo {
        model: container.metadata.model,
    })
}

/// Metadata extracted by scanning the firmware binary content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirmwareBinaryInfo {
    /// PCB type from the boot string at offset 12288 (e.g. "JB8", "BU5", "BUP3").
    pub(crate) pcb_type: Option<String>,
    /// Drive model found embedded in the binary (e.g. "BW-16D1HT", "BU40N").
    pub model: Option<String>,
    /// Form factor inferred from the PCB type.
    pub form_factor: DriveFormFactor,
}

/// Determine whether a firmware binary is encrypted (date ≥ 2020).
///
/// Priority:
/// 1. Known firmware hash lookup (`known.is_encrypted`) — 100% accurate.
/// 2. Binary date extraction — scans the firmware content for an embedded
///    date stamp and checks if the year ≥ 2120.
/// 3. Returns `None` if neither source yields a result (caller should fall
///    back to the drive's current firmware state).
fn resolve_firmware_encrypted(
    id: &FirmwareIdentification,
    date_prefix: Option<u32>,
) -> Option<bool> {
    if let Some(known) = id.known {
        return Some(known.is_encrypted);
    }
    Some(date_prefix? >= ENCRYPTED_FIRMWARE_YEAR_THRESHOLD)
}

/// Combined result of firmware identification.
#[derive(Debug, Clone)]
pub struct FirmwareIdentification {
    /// SHA-256 hash of the firmware binary.
    pub sha256: String,
    /// Known firmware entry if hash matched.
    pub known: Option<&'static KnownFirmware>,
    /// Metadata extracted from binary content analysis.
    pub binary_info: FirmwareBinaryInfo,
}

/// Identify a firmware binary by hash lookup + binary content analysis.
fn identify_firmware(data: &[u8]) -> (FirmwareIdentification, Option<u32>) {
    let sha256 = sha256_hex(data);
    let known = lookup_known_firmware(&sha256);
    let scan = analyze::scan_firmware_binary(data);
    let date_prefix = scan.firmware_date_prefix;
    let binary_info = analyze::binary_info_from_scan(scan);
    (
        FirmwareIdentification {
            sha256,
            known,
            binary_info,
        },
        date_prefix,
    )
}

/// Best-effort form factor determination.
/// Known firmware hash takes priority, then binary PCB type, then SDF0 metadata.
fn resolve_form_factor(id: &FirmwareIdentification) -> DriveFormFactor {
    if let Some(known) = id.known {
        return known.form_factor;
    }
    id.binary_info.form_factor
}

/// Best-effort form factor determination with SDF0 metadata fallback.
/// Priority: known hash > binary PCB type > SDF0 model > Unknown.
fn resolve_form_factor_with_sdf(
    id: &FirmwareIdentification,
    sdf_info: Option<&FirmwareSdfInfo>,
) -> DriveFormFactor {
    let ff = resolve_form_factor(id);
    if ff != DriveFormFactor::Unknown {
        return ff;
    }
    if let Some(model) = sdf_info.and_then(|s| s.model.as_deref()) {
        return crate::platform::classify_drive(model);
    }
    DriveFormFactor::Unknown
}

/// Best-effort model determination.
/// Known firmware hash takes priority, then binary content, then SDF0 metadata.
fn resolve_model(id: &FirmwareIdentification) -> Option<String> {
    id.known
        .map(|k| k.model.to_string())
        .or_else(|| id.binary_info.model.clone())
}

/// Best-effort model determination with SDF0 metadata fallback.
fn resolve_model_with_sdf(
    id: &FirmwareIdentification,
    sdf_info: Option<&FirmwareSdfInfo>,
) -> Option<String> {
    resolve_model(id).or_else(|| sdf_info.and_then(|sdf| sdf.model.clone()))
}

/// Full result of firmware identification: hash lookup, binary analysis,
/// SDF0 metadata, and the resolved form factor / model / encryption status.
///
/// Produced by [`identify`], the single deep entry point that runs the whole
/// identification cascade (known hash → binary PCB → SDF0 metadata → date).
/// Callers store this struct and read its fields instead of orchestrating
/// the four `resolve_*` functions themselves.
#[derive(Debug, Clone)]
pub struct ResolvedFirmware {
    pub identification: FirmwareIdentification,
    pub sdf_info: Option<FirmwareSdfInfo>,
    pub form_factor: DriveFormFactor,
    pub model: Option<String>,
    pub encrypted: Option<bool>,
}

/// Identify a firmware binary in one deep call.
///
/// Runs the full cascade: SHA-256 hash lookup, binary content analysis
/// (PCB type + embedded model), SDF0 metadata parse, form-factor resolution
/// (known hash → binary PCB → SDF0 model), model resolution, and encryption
/// detection (known `is_encrypted` → binary date stamp ≥ 2120).
///
/// This is the single source of truth for firmware properties per ADR 0001.
/// The GUI and CLI should call this instead of threading the four `resolve_*`
/// functions themselves.
pub fn identify(data: &[u8]) -> ResolvedFirmware {
    let sdf_info = check_firmware_sdf(data);
    let (identification, date_prefix) = identify_firmware(data);
    let form_factor = resolve_form_factor_with_sdf(&identification, sdf_info.as_ref());
    let model = resolve_model_with_sdf(&identification, sdf_info.as_ref());
    let encrypted = resolve_firmware_encrypted(&identification, date_prefix);
    ResolvedFirmware {
        identification,
        sdf_info,
        form_factor,
        model,
        encrypted,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_firmware_sdf_non_sdf_data() {
        let mut data = vec![0u8; 100];
        data[0..4].copy_from_slice(&[0x85, 0x4a, 0xc0, 0x75]);
        assert!(check_firmware_sdf(&data).is_none());
    }
    #[test]
    fn check_firmware_sdf_valid_sdf0() {
        let mut data = Vec::new();
        data.extend_from_slice(b"SDF0");
        data.extend_from_slice(&1u32.to_be_bytes());
        data.extend_from_slice(&24u32.to_be_bytes());
        data.extend_from_slice(&24u32.to_be_bytes());
        data.extend_from_slice(&0u32.to_be_bytes());
        let metadata = b"Vendor\0TestVendor\0Model\0TestModel\0";
        let payload_offset = 24 + metadata.len() as u32;
        data.extend_from_slice(&payload_offset.to_be_bytes());
        data.extend_from_slice(metadata);

        let info = check_firmware_sdf(&data).unwrap();
        assert_eq!(info.model.as_deref(), Some("TestModel"));
    }
    #[test]
    fn check_firmware_sdf_padded_metadata_region() {
        let metadata = b"Vendor\0TestVendor\0Model\0TestModel\0";
        let payload_offset = 256u32;
        let mut data = Vec::new();
        data.extend_from_slice(b"SDF0");
        data.extend_from_slice(&1u32.to_be_bytes());
        data.extend_from_slice(&24u32.to_be_bytes());
        data.extend_from_slice(&24u32.to_be_bytes());
        data.extend_from_slice(&0u32.to_be_bytes());
        data.extend_from_slice(&payload_offset.to_be_bytes());
        data.extend_from_slice(metadata);
        data.resize(payload_offset as usize, 0xAA);
        data.extend(vec![0u8; 64]);

        let info = check_firmware_sdf(&data).unwrap();
        assert_eq!(info.model.as_deref(), Some("TestModel"));
    }
    #[test]
    fn resolve_form_factor_known_takes_priority() {
        let id = FirmwareIdentification {
            sha256: "83ea24bb07b8a7a451bba1856d1db18b7f54b1823b9d148e213f25daf2e0a1d2".to_string(),
            known: lookup_known_firmware(
                "83ea24bb07b8a7a451bba1856d1db18b7f54b1823b9d148e213f25daf2e0a1d2",
            ),
            binary_info: FirmwareBinaryInfo {
                pcb_type: Some("BU5".to_string()),
                model: Some("BU40N".to_string()),
                form_factor: DriveFormFactor::Slim,
            },
        };
        assert_eq!(resolve_form_factor(&id), DriveFormFactor::Desktop);
    }
    #[test]
    fn resolve_form_factor_falls_back_to_binary() {
        let id = FirmwareIdentification {
            sha256: "unknown".to_string(),
            known: None,
            binary_info: FirmwareBinaryInfo {
                pcb_type: Some("JB8".to_string()),
                model: None,
                form_factor: DriveFormFactor::Desktop,
            },
        };
        assert_eq!(resolve_form_factor(&id), DriveFormFactor::Desktop);
    }
    #[test]
    fn resolve_form_factor_unknown_when_no_info() {
        let id = FirmwareIdentification {
            sha256: "unknown".to_string(),
            known: None,
            binary_info: FirmwareBinaryInfo {
                pcb_type: None,
                model: None,
                form_factor: DriveFormFactor::Unknown,
            },
        };
        assert_eq!(resolve_form_factor(&id), DriveFormFactor::Unknown);
    }
    #[test]
    fn resolve_model_known_takes_priority() {
        let id = FirmwareIdentification {
            sha256: "83ea24bb07b8a7a451bba1856d1db18b7f54b1823b9d148e213f25daf2e0a1d2".to_string(),
            known: lookup_known_firmware(
                "83ea24bb07b8a7a451bba1856d1db18b7f54b1823b9d148e213f25daf2e0a1d2",
            ),
            binary_info: FirmwareBinaryInfo {
                pcb_type: Some("JB8".to_string()),
                model: Some("WRONG".to_string()),
                form_factor: DriveFormFactor::Desktop,
            },
        };
        assert_eq!(resolve_model(&id).as_deref(), Some("BW-16D1HT"));
    }
    #[test]
    fn identify_firmware_unknown_binary() {
        let data = vec![0u8; 100];
        let (id, _) = identify_firmware(&data);
        assert!(id.known.is_none());
        assert_eq!(id.binary_info.form_factor, DriveFormFactor::Unknown);
        assert!(!id.sha256.is_empty());
    }
    #[test]
    fn identify_unknown_binary_returns_unknown_form_factor_and_no_encryption() {
        let data = vec![0u8; 100];
        let resolved = identify(&data);
        assert!(resolved.identification.known.is_none());
        assert_eq!(resolved.form_factor, DriveFormFactor::Unknown);
        assert!(resolved.model.is_none());
        assert!(resolved.encrypted.is_none());
        assert!(resolved.sdf_info.is_none());
    }
    #[test]
    fn identify_desktop_firmware_resolves_form_factor_and_model_from_binary() {
        let mut data = vec![0u8; 40000];
        let boot = b"MT1959 Boot JB8 ";
        data[12288..12288 + boot.len()].copy_from_slice(boot);
        let model = b"BW-16D1HT";
        data[37600..37600 + model.len()].copy_from_slice(model);
        let resolved = identify(&data);
        assert_eq!(resolved.form_factor, DriveFormFactor::Desktop);
        assert_eq!(resolved.model.as_deref(), Some("BW-16D1HT"));
    }
    #[test]
    fn identify_slim_firmware_resolves_form_factor_and_model_from_binary() {
        let mut data = vec![0u8; 40000];
        let boot = b"MT1959 Boot BU5 ";
        data[12288..12288 + boot.len()].copy_from_slice(boot);
        let model = b"BU40N";
        data[37900..37900 + model.len()].copy_from_slice(model);
        let resolved = identify(&data);
        assert_eq!(resolved.form_factor, DriveFormFactor::Slim);
        assert_eq!(resolved.model.as_deref(), Some("BU40N"));
    }
    #[test]
    fn identify_encrypted_firmware_from_binary_date() {
        let mut data = vec![0u8; 100_000];
        let date = b"212005070917";
        data[50_000..50_000 + date.len()].copy_from_slice(date);
        let resolved = identify(&data);
        assert_eq!(resolved.encrypted, Some(true));
    }
    #[test]
    fn identify_non_encrypted_firmware_from_binary_date() {
        let mut data = vec![0u8; 100_000];
        let date = b"211810291936";
        data[50_000..50_000 + date.len()].copy_from_slice(date);
        let resolved = identify(&data);
        assert_eq!(resolved.encrypted, Some(false));
    }
    #[test]
    fn identify_uses_sdf_metadata_when_binary_pcb_absent() {
        let mut data = Vec::new();
        data.extend_from_slice(b"SDF0");
        data.extend_from_slice(&1u32.to_be_bytes());
        data.extend_from_slice(&24u32.to_be_bytes());
        data.extend_from_slice(&24u32.to_be_bytes());
        data.extend_from_slice(&0u32.to_be_bytes());
        let metadata = b"Vendor\0HL-DT-ST\0Model\0BU40N\0";
        let payload_offset = 24 + metadata.len() as u32;
        data.extend_from_slice(&payload_offset.to_be_bytes());
        data.extend_from_slice(metadata);
        data.resize(payload_offset as usize, 0xAA);
        data.extend(vec![0u8; 64]);
        let resolved = identify(&data);
        assert_eq!(resolved.form_factor, DriveFormFactor::Slim);
        assert_eq!(resolved.model.as_deref(), Some("BU40N"));
        assert!(resolved.sdf_info.is_some());
    }
    #[test]
    fn resolve_form_factor_with_sdf_fallback() {
        let id = FirmwareIdentification {
            sha256: "unknown".to_string(),
            known: None,
            binary_info: FirmwareBinaryInfo {
                pcb_type: None,
                model: None,
                form_factor: DriveFormFactor::Unknown,
            },
        };
        let sdf = FirmwareSdfInfo {
            model: Some("BU40N".to_string()),
        };
        assert_eq!(
            resolve_form_factor_with_sdf(&id, Some(&sdf)),
            DriveFormFactor::Slim
        );
    }
    #[test]
    fn resolve_form_factor_with_sdf_no_model() {
        let id = FirmwareIdentification {
            sha256: "unknown".to_string(),
            known: None,
            binary_info: FirmwareBinaryInfo {
                pcb_type: None,
                model: None,
                form_factor: DriveFormFactor::Unknown,
            },
        };
        let sdf = FirmwareSdfInfo { model: None };
        assert_eq!(
            resolve_form_factor_with_sdf(&id, Some(&sdf)),
            DriveFormFactor::Unknown
        );
    }
    #[test]
    fn resolve_form_factor_with_sdf_none_info() {
        let id = FirmwareIdentification {
            sha256: "unknown".to_string(),
            known: None,
            binary_info: FirmwareBinaryInfo {
                pcb_type: None,
                model: None,
                form_factor: DriveFormFactor::Unknown,
            },
        };
        assert_eq!(
            resolve_form_factor_with_sdf(&id, None),
            DriveFormFactor::Unknown
        );
    }
    #[test]
    fn resolve_model_binary_fallback() {
        let id = FirmwareIdentification {
            sha256: "unknown".to_string(),
            known: None,
            binary_info: FirmwareBinaryInfo {
                pcb_type: Some("JB8".to_string()),
                model: Some("BW-16D1HT".to_string()),
                form_factor: DriveFormFactor::Desktop,
            },
        };
        assert_eq!(resolve_model(&id).as_deref(), Some("BW-16D1HT"));
    }
    #[test]
    fn resolve_model_no_info() {
        let id = FirmwareIdentification {
            sha256: "unknown".to_string(),
            known: None,
            binary_info: FirmwareBinaryInfo {
                pcb_type: None,
                model: None,
                form_factor: DriveFormFactor::Unknown,
            },
        };
        assert!(resolve_model(&id).is_none());
    }
    #[test]
    fn resolve_model_with_sdf_known_takes_priority() {
        let id = FirmwareIdentification {
            sha256: "83ea24bb07b8a7a451bba1856d1db18b7f54b1823b9d148e213f25daf2e0a1d2".to_string(),
            known: lookup_known_firmware(
                "83ea24bb07b8a7a451bba1856d1db18b7f54b1823b9d148e213f25daf2e0a1d2",
            ),
            binary_info: FirmwareBinaryInfo {
                pcb_type: Some("JB8".to_string()),
                model: Some("WRONG".to_string()),
                form_factor: DriveFormFactor::Desktop,
            },
        };
        let sdf = FirmwareSdfInfo {
            model: Some("ALSO_WRONG".to_string()),
        };
        assert_eq!(
            resolve_model_with_sdf(&id, Some(&sdf)).as_deref(),
            Some("BW-16D1HT")
        );
    }
    #[test]
    fn resolve_model_with_sdf_binary_fallback() {
        let id = FirmwareIdentification {
            sha256: "unknown".to_string(),
            known: None,
            binary_info: FirmwareBinaryInfo {
                pcb_type: Some("JB8".to_string()),
                model: Some("BW-16D1HT".to_string()),
                form_factor: DriveFormFactor::Desktop,
            },
        };
        let sdf = FirmwareSdfInfo {
            model: Some("SHOULD_NOT_USE".to_string()),
        };
        assert_eq!(
            resolve_model_with_sdf(&id, Some(&sdf)).as_deref(),
            Some("BW-16D1HT")
        );
    }
    #[test]
    fn resolve_model_with_sdf_sdf_fallback() {
        let id = FirmwareIdentification {
            sha256: "unknown".to_string(),
            known: None,
            binary_info: FirmwareBinaryInfo {
                pcb_type: None,
                model: None,
                form_factor: DriveFormFactor::Unknown,
            },
        };
        let sdf = FirmwareSdfInfo {
            model: Some("BU40N".to_string()),
        };
        assert_eq!(
            resolve_model_with_sdf(&id, Some(&sdf)).as_deref(),
            Some("BU40N")
        );
    }
    #[test]
    fn resolve_model_with_sdf_no_info() {
        let id = FirmwareIdentification {
            sha256: "unknown".to_string(),
            known: None,
            binary_info: FirmwareBinaryInfo {
                pcb_type: None,
                model: None,
                form_factor: DriveFormFactor::Unknown,
            },
        };
        assert!(resolve_model_with_sdf(&id, None).is_none());
    }
    #[test]
    fn resolve_model_with_sdf_sdf_no_model() {
        let id = FirmwareIdentification {
            sha256: "unknown".to_string(),
            known: None,
            binary_info: FirmwareBinaryInfo {
                pcb_type: None,
                model: None,
                form_factor: DriveFormFactor::Unknown,
            },
        };
        let sdf = FirmwareSdfInfo { model: None };
        assert!(resolve_model_with_sdf(&id, Some(&sdf)).is_none());
    }
    #[test]
    fn resolve_firmware_encrypted_known_encrypted() {
        let hash = "e04aaf44157fbbec5e3c0cbf1a9ba99c81d2aeba7d420c7ece654dc515d503ff";
        let id = FirmwareIdentification {
            sha256: hash.to_string(),
            known: lookup_known_firmware(hash),
            binary_info: FirmwareBinaryInfo {
                pcb_type: None,
                model: None,
                form_factor: DriveFormFactor::Unknown,
            },
        };
        assert_eq!(resolve_firmware_encrypted(&id, None), Some(true));
    }
    #[test]
    fn resolve_firmware_encrypted_known_non_encrypted() {
        let hash = "c5e351d25f647599185b117f569a98c42c1fc54f6bc07d21410677afa6372510";
        let id = FirmwareIdentification {
            sha256: hash.to_string(),
            known: lookup_known_firmware(hash),
            binary_info: FirmwareBinaryInfo {
                pcb_type: None,
                model: None,
                form_factor: DriveFormFactor::Unknown,
            },
        };
        assert_eq!(resolve_firmware_encrypted(&id, None), Some(false));
    }
    #[test]
    fn resolve_firmware_encrypted_unknown_falls_back_to_binary_encrypted() {
        let id = FirmwareIdentification {
            sha256: "unknown".to_string(),
            known: None,
            binary_info: FirmwareBinaryInfo {
                pcb_type: None,
                model: None,
                form_factor: DriveFormFactor::Unknown,
            },
        };
        assert_eq!(resolve_firmware_encrypted(&id, Some(2120)), Some(true));
    }
    #[test]
    fn resolve_firmware_encrypted_unknown_falls_back_to_binary_non_encrypted() {
        let id = FirmwareIdentification {
            sha256: "unknown".to_string(),
            known: None,
            binary_info: FirmwareBinaryInfo {
                pcb_type: None,
                model: None,
                form_factor: DriveFormFactor::Unknown,
            },
        };
        assert_eq!(resolve_firmware_encrypted(&id, Some(2118)), Some(false));
    }
    #[test]
    fn resolve_firmware_encrypted_unknown_no_date_returns_none() {
        let id = FirmwareIdentification {
            sha256: "unknown".to_string(),
            known: None,
            binary_info: FirmwareBinaryInfo {
                pcb_type: None,
                model: None,
                form_factor: DriveFormFactor::Unknown,
            },
        };
        assert!(resolve_firmware_encrypted(&id, None).is_none());
    }
    #[test]
    fn check_firmware_sdf_fast_path_rejects_non_sdf0() {
        assert!(check_firmware_sdf(b"not an sdf file at all").is_none());
    }
}
