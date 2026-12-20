//! Firmware binary content scanning: PCB boot string, embedded drive model,
//! and embedded calendar date stamp, fused into one pass over the image.

use super::db::parse_date_prefix_bytes;
use super::FirmwareBinaryInfo;
use crate::platform::DriveFormFactor;
use std::sync::OnceLock;

/// Extract the PCB type from the boot string at offset 12288.
/// The boot string looks like "MT1959 Boot JB8 " or "MT1959 Boot BU5 ".
fn extract_pcb_type(data: &[u8]) -> Option<String> {
    const BOOT_OFFSET: usize = 12288;
    const BOOT_LEN: usize = 20;
    if data.len() < BOOT_OFFSET + BOOT_LEN {
        return None;
    }
    let slice = &data[BOOT_OFFSET..BOOT_OFFSET + BOOT_LEN];
    let text = std::str::from_utf8(slice).ok()?;
    if !text.starts_with("MT1959 Boot ") {
        return None;
    }
    let pcb = text["MT1959 Boot ".len()..].trim_end_matches([' ', '\0']);
    if pcb.is_empty() {
        return None;
    }
    Some(pcb.to_string())
}

/// Infer form factor from PCB type.
/// JB* = desktop (JB8/JB9 PCB family), BU*/BP* = slim.
fn pcb_to_form_factor(pcb: &str) -> DriveFormFactor {
    if pcb.starts_with("JB") {
        DriveFormFactor::Desktop
    } else if pcb.starts_with("BU") || pcb.starts_with("BP") {
        DriveFormFactor::Slim
    } else {
        DriveFormFactor::Unknown
    }
}

const MODEL_REGION_BYTES: usize = 256 * 1024;

fn model_tables() -> &'static (Vec<&'static str>, Vec<Vec<usize>>) {
    static TABLES: OnceLock<(Vec<&'static str>, Vec<Vec<usize>>)> = OnceLock::new();
    TABLES.get_or_init(|| {
        let models: Vec<&'static str> = crate::platform::known_models().collect();
        let mut table: Vec<Vec<usize>> = vec![Vec::new(); 256];
        for (idx, model) in models.iter().enumerate() {
            if let Some(&first) = model.as_bytes().first() {
                table[first as usize].push(idx);
            }
        }
        (models, table)
    })
}

/// Result of the single-pass firmware binary scan.
pub(crate) struct FirmwareScan {
    pub pcb_type: Option<String>,
    pub model: Option<String>,
    pub firmware_date_prefix: Option<u32>,
}

/// Scan the firmware image once, extracting the embedded model (first 256
/// KiB, keyed on a first-byte dispatch table) and the first plausible
/// calendar date stamp in the same pass. Model priority follows the
/// `known_models()` order: a lower-index model wins wherever it appears.
pub(crate) fn scan_firmware_binary(data: &[u8]) -> FirmwareScan {
    let pcb_type = extract_pcb_type(data);
    let (models, table) = model_tables();
    let region_end = data.len().min(MODEL_REGION_BYTES);
    let mut best_idx: Option<usize> = None;
    let mut date_prefix: Option<u32> = None;
    let mut run_start = 0usize;
    let mut run_len = 0usize;
    let len = data.len();
    let mut i = 0usize;
    while i < region_end {
        let b = data[i];
        if best_idx != Some(0) {
            for &idx in &table[b as usize] {
                if best_idx.is_some_and(|best| idx >= best) {
                    break;
                }
                let m = models[idx].as_bytes();
                if i + m.len() <= region_end && data[i..i + m.len()] == *m {
                    best_idx = Some(idx);
                    break;
                }
            }
        }
        if b.is_ascii_digit() {
            if run_len == 0 {
                run_start = i;
            }
            run_len += 1;
        } else {
            if date_prefix.is_none() && (10..=12).contains(&run_len) {
                date_prefix = parse_date_prefix_bytes(&data[run_start..run_start + run_len]);
            }
            run_len = 0;
        }
        i += 1;
    }
    if date_prefix.is_none() {
        const DIGIT_HI_NIBBLE: u64 = 0x3030303030303030;
        const NIBBLE_MASK: u64 = 0xF0F0F0F0F0F0F0F0;
        const ONES: u64 = 0x0101010101010101;
        const HIGH_BITS: u64 = 0x8080808080808080;
        while i < len {
            if run_len == 0 && i + 8 <= len {
                let word = u64::from_le_bytes(data[i..i + 8].try_into().unwrap());
                let masked = (word ^ DIGIT_HI_NIBBLE) & NIBBLE_MASK;
                let has_nibble3 = (masked.wrapping_sub(ONES) & !masked & HIGH_BITS) != 0;
                if !has_nibble3 {
                    i += 8;
                    continue;
                }
            }
            let b = data[i];
            if b.is_ascii_digit() {
                if run_len == 0 {
                    run_start = i;
                }
                run_len += 1;
            } else {
                if (10..=12).contains(&run_len) {
                    if let Some(prefix) =
                        parse_date_prefix_bytes(&data[run_start..run_start + run_len])
                    {
                        date_prefix = Some(prefix);
                        break;
                    }
                }
                run_len = 0;
            }
            i += 1;
        }
    }
    if date_prefix.is_none() && (10..=12).contains(&run_len) {
        date_prefix = parse_date_prefix_bytes(&data[run_start..run_start + run_len]);
    }
    FirmwareScan {
        pcb_type,
        model: best_idx.map(|idx| models[idx].to_string()),
        firmware_date_prefix: date_prefix,
    }
}

/// Search for a known drive model name in the firmware binary.
/// Uses byte-level matching so it works on non-UTF-8 binary data.
#[cfg(test)]
fn extract_model(data: &[u8]) -> Option<String> {
    scan_firmware_binary(data).model
}

/// Extract a firmware date stamp from the binary content.
///
/// MakeMKV embeds a 12-digit ASCII calendar stamp (`YYMMDDHHMMSS`, e.g.
/// `212005070917` = 2020-05-07 09:17) inside the firmware image. This scans
/// the binary for the first plausible date sequence and returns the 4-digit
/// year prefix (e.g. `2120`).
#[cfg(test)]
fn extract_firmware_date_from_binary(data: &[u8]) -> Option<u32> {
    scan_firmware_binary(data).firmware_date_prefix
}

pub(crate) fn binary_info_from_scan(scan: FirmwareScan) -> FirmwareBinaryInfo {
    let form_factor = scan
        .pcb_type
        .as_deref()
        .map(pcb_to_form_factor)
        .unwrap_or(DriveFormFactor::Unknown);
    FirmwareBinaryInfo {
        pcb_type: scan.pcb_type,
        model: scan.model,
        form_factor,
    }
}

/// Analyze a firmware binary to extract metadata without relying on filename.
#[cfg(test)]
fn analyze_firmware_binary(data: &[u8]) -> FirmwareBinaryInfo {
    binary_info_from_scan(scan_firmware_binary(data))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_pcb_type_desktop() {
        let mut data = vec![0u8; 12310];
        let boot = b"MT1959 Boot JB8 ";
        data[12288..12288 + boot.len()].copy_from_slice(boot);
        let pcb = extract_pcb_type(&data);
        assert_eq!(pcb.as_deref(), Some("JB8"));
    }
    #[test]
    fn extract_pcb_type_slim() {
        let mut data = vec![0u8; 12310];
        let boot = b"MT1959 Boot BU5 ";
        data[12288..12288 + boot.len()].copy_from_slice(boot);
        let pcb = extract_pcb_type(&data);
        assert_eq!(pcb.as_deref(), Some("BU5"));
    }
    #[test]
    fn extract_pcb_type_slim_bup3() {
        let mut data = vec![0u8; 12310];
        let boot = b"MT1959 Boot BUP3";
        data[12288..12288 + boot.len()].copy_from_slice(boot);
        let pcb = extract_pcb_type(&data);
        assert_eq!(pcb.as_deref(), Some("BUP3"));
    }
    #[test]
    fn extract_pcb_type_data_too_short() {
        let data = vec![0u8; 100];
        assert!(extract_pcb_type(&data).is_none());
    }
    #[test]
    fn extract_pcb_type_boundary_length_12307() {
        let data = vec![0u8; 12307];
        assert!(extract_pcb_type(&data).is_none());
    }
    #[test]
    fn extract_pcb_type_boundary_length_12308() {
        let mut data = vec![0u8; 12308];
        let boot = b"MT1959 Boot JB8 ";
        data[12288..12288 + boot.len()].copy_from_slice(boot);
        assert_eq!(extract_pcb_type(&data).as_deref(), Some("JB8"));
    }
    #[test]
    fn extract_pcb_type_no_boot_string() {
        let data = vec![0u8; 13000];
        assert!(extract_pcb_type(&data).is_none());
    }
    #[test]
    fn pcb_to_form_factor_jb_is_desktop() {
        assert_eq!(pcb_to_form_factor("JB8"), DriveFormFactor::Desktop);
        assert_eq!(pcb_to_form_factor("JBC6"), DriveFormFactor::Desktop);
    }
    #[test]
    fn pcb_to_form_factor_bu_bp_is_slim() {
        assert_eq!(pcb_to_form_factor("BU5"), DriveFormFactor::Slim);
        assert_eq!(pcb_to_form_factor("BUP3"), DriveFormFactor::Slim);
        assert_eq!(pcb_to_form_factor("BUP5"), DriveFormFactor::Slim);
        assert_eq!(pcb_to_form_factor("BP52"), DriveFormFactor::Slim);
    }
    #[test]
    fn pcb_to_form_factor_unknown() {
        assert_eq!(pcb_to_form_factor("XX1"), DriveFormFactor::Unknown);
    }
    #[test]
    fn extract_model_finds_bw16d1ht() {
        let mut data = vec![0u8; 40000];
        let model = b"ASUS    BW-16D1HT       BOOT";
        data[37600..37600 + model.len()].copy_from_slice(model);
        let found = extract_model(&data);
        assert_eq!(found.as_deref(), Some("BW-16D1HT"));
    }
    #[test]
    fn extract_model_finds_bu40n() {
        let mut data = vec![0u8; 40000];
        let model = b"HL-DT-STBD-RE BU40N     BOOT";
        data[37900..37900 + model.len()].copy_from_slice(model);
        let found = extract_model(&data);
        assert_eq!(found.as_deref(), Some("BU40N"));
    }
    #[test]
    fn extract_model_not_found() {
        let data = vec![0u8; 40000];
        assert!(extract_model(&data).is_none());
    }
    #[test]
    fn extract_model_works_on_non_utf8_binary() {
        let mut data = vec![0xFFu8; 40000];
        let model = b"BW-16D1HT";
        data[37600..37600 + model.len()].copy_from_slice(model);
        let found = extract_model(&data);
        assert_eq!(found.as_deref(), Some("BW-16D1HT"));
    }
    #[test]
    fn extract_model_works_with_mixed_binary_data() {
        let mut data = vec![0u8; 40000];
        for i in 0..30000 {
            data[i] = 0x80 + (i % 100) as u8;
        }
        let model = b"BU40N";
        data[37900..37900 + model.len()].copy_from_slice(model);
        let found = extract_model(&data);
        assert_eq!(found.as_deref(), Some("BU40N"));
    }
    #[test]
    fn analyze_firmware_binary_desktop() {
        let mut data = vec![0u8; 40000];
        let boot = b"MT1959 Boot JB8 ";
        data[12288..12288 + boot.len()].copy_from_slice(boot);
        let model = b"BW-16D1HT";
        data[37600..37600 + model.len()].copy_from_slice(model);
        let info = analyze_firmware_binary(&data);
        assert_eq!(info.pcb_type.as_deref(), Some("JB8"));
        assert_eq!(info.model.as_deref(), Some("BW-16D1HT"));
        assert_eq!(info.form_factor, DriveFormFactor::Desktop);
    }
    #[test]
    fn analyze_firmware_binary_slim() {
        let mut data = vec![0u8; 40000];
        let boot = b"MT1959 Boot BU5 ";
        data[12288..12288 + boot.len()].copy_from_slice(boot);
        let model = b"BU40N";
        data[37900..37900 + model.len()].copy_from_slice(model);
        let info = analyze_firmware_binary(&data);
        assert_eq!(info.pcb_type.as_deref(), Some("BU5"));
        assert_eq!(info.model.as_deref(), Some("BU40N"));
        assert_eq!(info.form_factor, DriveFormFactor::Slim);
    }
    #[test]
    fn analyze_firmware_binary_empty_data() {
        let info = analyze_firmware_binary(&[]);
        assert!(info.pcb_type.is_none());
        assert!(info.model.is_none());
        assert_eq!(info.form_factor, DriveFormFactor::Unknown);
    }
    #[test]
    fn extract_pcb_type_empty_after_trim() {
        let mut data = vec![0u8; 12310];
        let boot = b"MT1959 Boot     ";
        data[12288..12288 + boot.len()].copy_from_slice(boot);
        assert!(extract_pcb_type(&data).is_none());
    }
    #[test]
    fn extract_firmware_date_finds_encrypted_date() {
        let mut data = vec![0u8; 1_400_000];
        let date = b"212005070917";
        data[1_370_000..1_370_000 + date.len()].copy_from_slice(date);
        let prefix = extract_firmware_date_from_binary(&data);
        assert_eq!(prefix, Some(2120));
    }
    #[test]
    fn extract_firmware_date_finds_non_encrypted_date() {
        let mut data = vec![0u8; 1_400_000];
        let date = b"211810291936";
        data[1_370_000..1_370_000 + date.len()].copy_from_slice(date);
        let prefix = extract_firmware_date_from_binary(&data);
        assert_eq!(prefix, Some(2118));
    }
    #[test]
    fn extract_firmware_date_finds_10_digit_stamp() {
        let mut data = vec![0u8; 100_000];
        let date = b"2120050709";
        data[50_000..50_000 + date.len()].copy_from_slice(date);
        let prefix = extract_firmware_date_from_binary(&data);
        assert_eq!(prefix, Some(2120));
    }
    #[test]
    fn extract_firmware_date_none_when_no_date() {
        let data = vec![0u8; 100_000];
        assert!(extract_firmware_date_from_binary(&data).is_none());
    }
    #[test]
    fn extract_firmware_date_none_for_short_digit_runs() {
        let mut data = vec![0u8; 1000];
        let digits = b"212005070";
        data[100..100 + digits.len()].copy_from_slice(digits);
        assert!(extract_firmware_date_from_binary(&data).is_none());
    }
    #[test]
    fn extract_firmware_date_rejects_invalid_month() {
        let mut data = vec![0u8; 100_000];
        let date = b"212013070917";
        data[50_000..50_000 + date.len()].copy_from_slice(date);
        assert!(extract_firmware_date_from_binary(&data).is_none());
    }
    #[test]
    fn extract_firmware_date_rejects_invalid_day() {
        let mut data = vec![0u8; 100_000];
        let date = b"212005320917";
        data[50_000..50_000 + date.len()].copy_from_slice(date);
        assert!(extract_firmware_date_from_binary(&data).is_none());
    }
    #[test]
    fn extract_firmware_date_rejects_year_out_of_range() {
        let mut data = vec![0u8; 100_000];
        let date = b"199005070917";
        data[50_000..50_000 + date.len()].copy_from_slice(date);
        assert!(extract_firmware_date_from_binary(&data).is_none());
    }
    #[test]
    fn extract_firmware_date_skips_short_digit_runs_finds_real_date() {
        let mut data = vec![0u8; 100_000];
        data[100..105].copy_from_slice(b"12345");
        let date = b"211810291936";
        data[50_000..50_000 + date.len()].copy_from_slice(date);
        let prefix = extract_firmware_date_from_binary(&data);
        assert_eq!(prefix, Some(2118));
    }
    #[test]
    fn extract_firmware_date_empty_data() {
        assert!(extract_firmware_date_from_binary(&[]).is_none());
    }
    #[test]
    fn extract_model_earlier_model_wins_regardless_of_position() {
        let mut data = vec![0u8; 4096];
        data[100..105].copy_from_slice(b"BH40N");
        data[200..209].copy_from_slice(b"BW-16D1HT");
        assert_eq!(extract_model(&data), Some("BW-16D1HT".to_string()));
    }
    #[test]
    fn extract_model_single_match_at_region_end() {
        let mut data = vec![0u8; 256 * 1024];
        let pos = 256 * 1024 - 5;
        data[pos..pos + 5].copy_from_slice(b"BU40N");
        assert_eq!(extract_model(&data), Some("BU40N".to_string()));
    }
    #[test]
    fn extract_model_truncated_match_at_end_is_not_found() {
        let mut data = vec![0u8; 100];
        data[97..100].copy_from_slice(b"BU4");
        assert_eq!(extract_model(&data), None);
    }
    #[test]
    fn parse_date_prefix_bytes_valid() {
        assert_eq!(parse_date_prefix_bytes(b"212005070917"), Some(2120));
        assert_eq!(parse_date_prefix_bytes(b"21181029"), Some(2118));
    }
    #[test]
    fn parse_date_prefix_bytes_rejects_invalid() {
        assert_eq!(parse_date_prefix_bytes(b"212013070917"), None);
        assert_eq!(parse_date_prefix_bytes(b"212005320917"), None);
        assert_eq!(parse_date_prefix_bytes(b"199905070917"), None);
    }
}
