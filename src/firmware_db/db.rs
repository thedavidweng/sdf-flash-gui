//! Known-firmware hash database, hashing, version comparison, and date-token
//! text extraction.

use crate::platform::DriveFormFactor;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::OnceLock;

const HEX_LOWER: &[u8; 16] = b"0123456789abcdef";

pub fn sha256_hex(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    let mut out = String::with_capacity(64);
    for &b in digest.iter() {
        out.push(HEX_LOWER[(b >> 4) as usize] as char);
        out.push(HEX_LOWER[(b & 0x0f) as usize] as char);
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FlashDirection {
    Upgrade,
    Downgrade,
    Same,
}

const VERSION_STACK_SEGMENTS: usize = 8;

enum VersionSegments {
    Stack([u32; VERSION_STACK_SEGMENTS], usize),
    Heap(Vec<u32>),
}

impl VersionSegments {
    fn as_slice(&self) -> &[u32] {
        match self {
            Self::Stack(segments, len) => &segments[..*len],
            Self::Heap(segments) => segments,
        }
    }
}

fn parse_version_segments(version: &str) -> Option<VersionSegments> {
    let mut stack = [0; VERSION_STACK_SEGMENTS];
    let mut len = 0;
    let mut parts = version.split(['.', '-']);
    loop {
        let Some(part) = parts.next() else {
            return Some(VersionSegments::Stack(stack, len));
        };
        let value = part.parse::<u32>().ok()?;
        if len == VERSION_STACK_SEGMENTS {
            let mut heap = Vec::with_capacity(VERSION_STACK_SEGMENTS * 2);
            heap.extend_from_slice(&stack);
            heap.push(value);
            for part in parts {
                heap.push(part.parse::<u32>().ok()?);
            }
            return Some(VersionSegments::Heap(heap));
        }
        stack[len] = value;
        len += 1;
    }
}

pub fn compare_versions(current: &str, target: &str) -> FlashDirection {
    if current == target {
        return FlashDirection::Same;
    }
    let (Some(current_parts), Some(target_parts)) = (
        parse_version_segments(current),
        parse_version_segments(target),
    ) else {
        if current < target {
            return FlashDirection::Upgrade;
        }
        return FlashDirection::Downgrade;
    };
    let current_parts = current_parts.as_slice();
    let target_parts = target_parts.as_slice();
    for index in 0..current_parts.len().max(target_parts.len()) {
        let current_value = current_parts.get(index).copied().unwrap_or(0);
        let target_value = target_parts.get(index).copied().unwrap_or(0);
        match current_value.cmp(&target_value) {
            std::cmp::Ordering::Less => return FlashDirection::Upgrade,
            std::cmp::Ordering::Greater => return FlashDirection::Downgrade,
            std::cmp::Ordering::Equal => {}
        }
    }
    FlashDirection::Same
}

/// Information about a known firmware, keyed by SHA-256 hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownFirmware {
    pub sha256: &'static str,
    pub model: &'static str,
    pub version: &'static str,
    pub form_factor: DriveFormFactor,
    /// Whether this firmware image itself is encrypted (date ≥ 2020).
    /// Encrypted firmware requires `rawflash enc` regardless of the
    /// drive's current firmware state.
    pub is_encrypted: bool,
}

/// Database of known firmware hashes from the "All You Need Firmware Pack"
/// (MartyMcNuts) and other verified sources.
pub static KNOWN_FIRMWARES: &[KnownFirmware] = &[
    // === Internal Desktop Drives ===
    KnownFirmware {
        sha256: "6c003aa1e75170f02746e08c8df9df5e31c7f935dde93d0174eff1be2f1fa823",
        model: "BC-12D2HT",
        version: "3.11-MK",
        form_factor: DriveFormFactor::Desktop,
        is_encrypted: false, // date 2119-02-27
    },
    KnownFirmware {
        sha256: "83ea24bb07b8a7a451bba1856d1db18b7f54b1823b9d148e213f25daf2e0a1d2",
        model: "BW-16D1HT",
        version: "3.02",
        form_factor: DriveFormFactor::Desktop,
        is_encrypted: false, // date 2117-11-24
    },
    KnownFirmware {
        sha256: "e04ed8f38ce9e85804bc0709a9321dc43f3e468ce0c0c3bc027a1c9805556f14",
        model: "BW-16D1HT",
        version: "3.10-MK",
        form_factor: DriveFormFactor::Desktop,
        is_encrypted: false, // date 2119-01-04
    },
    KnownFirmware {
        sha256: "bdfd6f290ba8172d4c46d8c822013255043f4ad30deb8604608fa0397bddb648",
        model: "BH16NS55",
        version: "1.02",
        form_factor: DriveFormFactor::Desktop,
        is_encrypted: false, // date 2115-12-11
    },
    KnownFirmware {
        sha256: "648a16d024eea31ef4901f3ac2180cbfffeda1161d70f9096335d8a6097445bc",
        model: "WH14NS40",
        version: "1.02",
        form_factor: DriveFormFactor::Desktop,
        is_encrypted: false, // date 2115-12-11
    },
    KnownFirmware {
        sha256: "87790f053877e3e1bdd22969d70a7b1b6ed36624bb474bfcdee6526ac6e227c0",
        model: "WH16NS40",
        version: "1.02",
        form_factor: DriveFormFactor::Desktop,
        is_encrypted: false, // date 2117-03-10
    },
    KnownFirmware {
        sha256: "d133893209392b74cb0c3c1225cc4c0e8b1d927f1f671261ecc82525405e47e0",
        model: "WH16NS60",
        version: "1.00",
        form_factor: DriveFormFactor::Desktop,
        is_encrypted: false, // date 2117-04-25
    },
    KnownFirmware {
        sha256: "c5e351d25f647599185b117f569a98c42c1fc54f6bc07d21410677afa6372510",
        model: "WH16NS60",
        version: "1.02-MK",
        form_factor: DriveFormFactor::Desktop,
        is_encrypted: false, // date 2118-10-29
    },
    // === Slim External Drives ===
    KnownFirmware {
        sha256: "3559077e3c032451137967d4f81f3e8777f8bfbf8245e68ac4732eb5cec5f404",
        model: "BU40N",
        version: "1.03-MK",
        form_factor: DriveFormFactor::Slim,
        is_encrypted: false, // date 2119-05-14 (Buffalo BRUHD-PU3 BN12-MK)
    },
    KnownFirmware {
        sha256: "58203b539de096786cde232ee3b0ef3fe824b20d7768a96b30f6a96bdac77bfb",
        model: "BU40N",
        version: "1.00",
        form_factor: DriveFormFactor::Slim,
        is_encrypted: false, // date 2117-05-30 (Buffalo BRUHD-PU3 BU10)
    },
    KnownFirmware {
        sha256: "f98acee01998afb043d9cfaa0c519e7e0799824a58e565789b2c3ca735204231",
        model: "BU40N",
        version: "1.03-MK",
        form_factor: DriveFormFactor::Slim,
        is_encrypted: false, // date 2119-02-23 (Buffalo BRUHD-PU3 BU12-MK)
    },
    KnownFirmware {
        sha256: "e04aaf44157fbbec5e3c0cbf1a9ba99c81d2aeba7d420c7ece654dc515d503ff",
        model: "BP50NB40",
        version: "1.03-MK",
        form_factor: DriveFormFactor::Slim,
        is_encrypted: true, // date 2120-05-07
    },
    KnownFirmware {
        sha256: "04f879f0bf676ede526f7d07f20f5c949caac7e00dbb1b2620d0c1601780d29a",
        model: "BP60NB10",
        version: "1.00-MK",
        form_factor: DriveFormFactor::Slim,
        is_encrypted: false, // date 2117-11-21
    },
    KnownFirmware {
        sha256: "cd10fc7396a2cdc77f3b49df6fa553dabc48ac5261584fc5d62cf8a866310fce",
        model: "BP60NB10",
        version: "1.02-MK",
        form_factor: DriveFormFactor::Slim,
        is_encrypted: true, // date 2120-05-07
    },
    KnownFirmware {
        sha256: "1227f133eb1c5315d955bb9d9cfcaf84381772a1edfef56b39ad3439b92ca4c0",
        model: "BP60NB10",
        version: "1.02-MK",
        form_factor: DriveFormFactor::Slim,
        is_encrypted: true, // date 2121-07-08 (NB12 variant)
    },
    KnownFirmware {
        sha256: "221ad35b7edd402353e125841893ce651064e8fc6b90368fe84ff19a85a506f4",
        model: "BU40N",
        version: "1.00",
        form_factor: DriveFormFactor::Slim,
        is_encrypted: false, // date 2116-12-20
    },
    KnownFirmware {
        sha256: "64900e8d69212f5d729b9dfa45ef0f317378db8c8b48083a7cb99831235b5d57",
        model: "BU40N",
        version: "1.03-MK",
        form_factor: DriveFormFactor::Slim,
        is_encrypted: false, // date 2118-10-24
    },
    KnownFirmware {
        sha256: "592e8d22d98aea9c1162c9f010fe2df29b31f6320d539336a699a78ea3af9191",
        model: "WP50NB40",
        version: "1.03-MK",
        form_factor: DriveFormFactor::Slim,
        is_encrypted: true, // date 2120-05-07
    },
];

/// Year threshold for encrypted firmware (matches MakeMKV forum guide:
/// "Firmware with a date in 2020 or later is encrypted").
pub const ENCRYPTED_FIRMWARE_YEAR_THRESHOLD: u32 = 2120;

/// Validate 8–12 ASCII digit bytes as a firmware date and return the
/// 4-digit year prefix. The caller guarantees the input is 8–12 ASCII digits.
pub(crate) fn parse_date_prefix_bytes(digits: &[u8]) -> Option<u32> {
    if digits.len() < 8 {
        return None;
    }
    let value = |from: usize, to: usize| -> u32 {
        digits[from..to]
            .iter()
            .fold(0u32, |acc, &b| acc * 10 + u32::from(b - b'0'))
    };
    let year = value(0, 4);
    let month = value(4, 6);
    let day = value(6, 8);
    if !(2000..=2199).contains(&year) {
        return None;
    }
    if !(1..=12).contains(&month) {
        return None;
    }
    if !(1..=31).contains(&day) {
        return None;
    }
    Some(year)
}

/// Validate an 8–12 digit string as a firmware date and return the 4-digit
/// year prefix. The caller guarantees the input is 8–12 ASCII digits.
fn parse_date_prefix(s: &str) -> Option<u32> {
    parse_date_prefix_bytes(s.as_bytes())
}

/// Extract a firmware date stamp from free text (drive label or `--info`
/// output) and return the 4-digit year prefix.
///
/// Scans alphanumeric-delimited tokens for a calendar stamp (`21200507` /
/// `2120050709` / `212005070917`), validated like the binary scan — serial
/// numbers and version tokens do not match.
pub fn extract_firmware_date_from_text(text: &str) -> Option<u32> {
    text.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|token| matches!(token.len(), 8 | 10..=12))
        .filter(|token| token.bytes().all(|b| b.is_ascii_digit()))
        .find_map(parse_date_prefix)
}

/// Whether a firmware write must use `rawflash enc` mode: either the drive's
/// current firmware or the firmware file being written is encrypted.
pub fn encrypted_write_required(
    drive_encrypted_firmware: bool,
    firmware_file_encrypted: Option<bool>,
) -> bool {
    drive_encrypted_firmware || firmware_file_encrypted.unwrap_or(false)
}

struct KnownFirmwareIndex {
    buckets: [Vec<&'static KnownFirmware>; 256],
}

fn hex_digit_value(byte: u8) -> Option<usize> {
    match byte {
        b'0'..=b'9' => Some(usize::from(byte - b'0')),
        b'a'..=b'f' => Some(usize::from(byte - b'a') + 10),
        _ => None,
    }
}

fn sha256_first_byte(sha256: &str) -> Option<usize> {
    let bytes = sha256.as_bytes();
    let high = hex_digit_value(*bytes.first()?)?;
    let low = hex_digit_value(*bytes.get(1)?)?;
    Some(high * 16 + low)
}

fn known_firmware_index() -> &'static KnownFirmwareIndex {
    static INDEX: OnceLock<KnownFirmwareIndex> = OnceLock::new();
    INDEX.get_or_init(|| {
        let mut buckets: [Vec<&'static KnownFirmware>; 256] = std::array::from_fn(|_| Vec::new());
        for firmware in KNOWN_FIRMWARES {
            if let Some(prefix) = sha256_first_byte(firmware.sha256) {
                buckets[prefix].push(firmware);
            }
        }
        KnownFirmwareIndex { buckets }
    })
}

/// Look up a firmware by its SHA-256 hash in the known database.
pub(crate) fn lookup_known_firmware(sha256: &str) -> Option<&'static KnownFirmware> {
    let prefix = sha256_first_byte(sha256)?;
    known_firmware_index().buckets[prefix]
        .iter()
        .copied()
        .find(|firmware| firmware.sha256 == sha256)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_hex_known_input() {
        let hash = sha256_hex(b"");
        assert_eq!(
            hash,
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }
    #[test]
    fn sha256_hex_hello() {
        let hash = sha256_hex(b"hello");
        assert_eq!(
            hash,
            "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
        );
    }
    #[test]
    fn compare_versions_upgrade() {
        assert_eq!(compare_versions("1.03", "1.04"), FlashDirection::Upgrade);
        assert_eq!(compare_versions("1.0", "2.0"), FlashDirection::Upgrade);
    }
    #[test]
    fn compare_versions_downgrade() {
        assert_eq!(compare_versions("1.04", "1.03"), FlashDirection::Downgrade);
        assert_eq!(compare_versions("2.0", "1.0"), FlashDirection::Downgrade);
    }
    #[test]
    fn compare_versions_same() {
        assert_eq!(compare_versions("1.03", "1.03"), FlashDirection::Same);
        assert_eq!(compare_versions("1.0.0", "1.0.0"), FlashDirection::Same);
    }
    #[test]
    fn compare_versions_same_numeric_different_text() {
        assert_eq!(compare_versions("1.0", "1.00"), FlashDirection::Same);
    }
    #[test]
    fn compare_versions_different_lengths() {
        assert_eq!(compare_versions("1.0", "1.0.1"), FlashDirection::Upgrade);
        assert_eq!(compare_versions("1.0.1", "1.0"), FlashDirection::Downgrade);
    }
    #[test]
    fn compare_versions_non_numeric_fallback() {
        assert_eq!(compare_versions("abc", "def"), FlashDirection::Upgrade);
        assert_eq!(compare_versions("def", "abc"), FlashDirection::Downgrade);
    }
    #[test]
    fn compare_versions_mixed_numeric_non_numeric() {
        assert_eq!(compare_versions("1.0", "abc"), FlashDirection::Upgrade);
    }
    #[test]
    fn known_firmware_database_has_entries() {
        assert!(!KNOWN_FIRMWARES.is_empty());
        assert!(KNOWN_FIRMWARES.len() >= 18);
    }
    #[test]
    fn known_firmware_hashes_are_unique() {
        let mut hashes: Vec<_> = KNOWN_FIRMWARES.iter().map(|f| f.sha256).collect();
        hashes.sort();
        let len_before = hashes.len();
        hashes.dedup();
        assert_eq!(hashes.len(), len_before, "duplicate SHA-256 in database");
    }
    #[test]
    fn lookup_known_firmware_finds_match() {
        let fw = lookup_known_firmware(
            "83ea24bb07b8a7a451bba1856d1db18b7f54b1823b9d148e213f25daf2e0a1d2",
        );
        assert!(fw.is_some());
        let fw = fw.unwrap();
        assert_eq!(fw.model, "BW-16D1HT");
        assert_eq!(fw.version, "3.02");
        assert_eq!(fw.form_factor, DriveFormFactor::Desktop);
    }
    #[test]
    fn lookup_known_firmware_unknown_hash() {
        let fw = lookup_known_firmware(
            "0000000000000000000000000000000000000000000000000000000000000000",
        );
        assert!(fw.is_none());
    }
    #[test]
    fn extract_date_from_text_twelve_digit_label_token() {
        assert_eq!(
            extract_firmware_date_from_text("H: HL-DT-ST_BD-RE_BU40N_1.03_212005070917_SIK04NAG"),
            Some(2120)
        );
    }
    #[test]
    fn extract_date_from_text_eight_digit_token() {
        assert_eq!(
            extract_firmware_date_from_text("BU40N_21200507"),
            Some(2120)
        );
    }
    #[test]
    fn extract_date_from_text_own_line_in_info_output() {
        assert_eq!(
            extract_firmware_date_from_text("Drive platform: MT1959\n21210101\nmore"),
            Some(2121)
        );
    }
    #[test]
    fn extract_date_from_text_skips_serial_and_invalid_tokens() {
        assert_eq!(
            extract_firmware_date_from_text("BU40N_123456789_212005070917"),
            Some(2120)
        );
        assert_eq!(extract_firmware_date_from_text("BU40N_99991399"), None);
        assert_eq!(extract_firmware_date_from_text("BU40N_no_date"), None);
        assert_eq!(extract_firmware_date_from_text("BU40N_12"), None);
        assert_eq!(extract_firmware_date_from_text(""), None);
    }
    #[test]
    fn encrypted_write_required_when_either_side_encrypted() {
        assert!(!encrypted_write_required(false, None));
        assert!(!encrypted_write_required(false, Some(false)));
        assert!(encrypted_write_required(true, None));
        assert!(encrypted_write_required(true, Some(false)));
        assert!(encrypted_write_required(false, Some(true)));
        assert!(encrypted_write_required(true, Some(true)));
    }
    #[test]
    fn known_firmware_encrypted_flags_are_set() {
        let encrypted: Vec<_> = KNOWN_FIRMWARES
            .iter()
            .filter(|f| f.is_encrypted)
            .map(|f| (f.model, f.version))
            .collect();
        assert_eq!(encrypted.len(), 4);
        assert!(encrypted
            .iter()
            .all(|(m, _)| m.starts_with("BP") || m.starts_with("WP")));
    }
    #[test]
    fn known_firmware_non_encrypted_flags_are_false() {
        let non_encrypted = KNOWN_FIRMWARES.iter().filter(|f| !f.is_encrypted).count();
        assert_eq!(non_encrypted, 14);
    }
    #[test]
    fn sha256_hex_is_lowercase_64_chars() {
        let hash = sha256_hex(b"firmware");
        assert_eq!(hash.len(), 64);
        assert!(hash
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
    }
    #[test]
    fn compare_versions_overflowing_numeric_segment_falls_back_to_string() {
        assert_eq!(
            compare_versions("99999999999.0", "1.0"),
            FlashDirection::Downgrade
        );
    }
    #[test]
    fn compare_versions_numeric_order_beyond_eight_segments() {
        assert_eq!(
            compare_versions("1.0.0.0.0.0.0.0.10", "1.0.0.0.0.0.0.0.9"),
            FlashDirection::Downgrade
        );
        assert_eq!(
            compare_versions("1.0.0.0.0.0.0.0.9", "1.0.0.0.0.0.0.0.10"),
            FlashDirection::Upgrade
        );
    }
    #[test]
    fn compare_versions_non_numeric_after_eight_segments_falls_back_to_string() {
        assert_eq!(
            compare_versions("1.0.0.0.0.0.0.0.x", "1.0.0.0.0.0.0.0.9"),
            FlashDirection::Downgrade
        );
        assert_eq!(
            compare_versions("1.0.0.0.0.0.0.0.9", "1.0.0.0.0.0.0.0.x"),
            FlashDirection::Upgrade
        );
    }
    #[test]
    fn lookup_known_firmware_finds_every_database_entry() {
        for expected in KNOWN_FIRMWARES {
            let found = lookup_known_firmware(expected.sha256).unwrap();
            assert_eq!(found.sha256, expected.sha256);
            assert_eq!(found.model, expected.model);
        }
    }
}
