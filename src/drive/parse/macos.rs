//! macOS drive enumeration output parsers (`ioreg`, `drutil`, system_profiler
//! names). Pure functions over captured command output.

use super::{Drive, MAX_OPTICAL_DRIVES};

/// Extract `"Key"="Value"` pairs from an IORegistry property dump block.
fn ioreg_quoted_value<'a>(block: &'a str, key: &str) -> Option<&'a str> {
    let key_bytes = key.as_bytes();
    let pattern_len = key_bytes.len() + 3;
    let value_start = block
        .as_bytes()
        .windows(pattern_len)
        .position(|window| {
            window[0] == b'"'
                && window[key_bytes.len() + 1] == b'"'
                && window[key_bytes.len() + 2] == b'='
                && &window[1..=key_bytes.len()] == key_bytes
        })
        .map(|idx| idx + pattern_len)?;
    let rest = block[value_start..].trim_start();
    if !rest.starts_with('"') {
        return None;
    }
    let end = rest[1..].find('"')?;
    Some(&rest[1..1 + end])
}

fn utf8_prefix(text: &str, max_bytes: usize) -> &str {
    if text.len() <= max_bytes {
        return text;
    }
    let mut end = max_bytes;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// Parse `ioreg -r -c <Class> -l` for Device Characteristics (Vendor/Product/Rev).
///
/// MakeMKV/sdftool open these services via IOSCSITaskDeviceInterface; the true
/// `/IOBDServices/<hash>` path is supplied by backend `-l`. OS enum uses
/// BuildDriveId as a stable selectable id (works with `sdftool -d`).
pub(crate) fn parse_ioreg_optical_services(output: &str, service_class: &str) -> Vec<Drive> {
    let mut drives = Vec::new();
    for chunk in output.split("Device Characteristics") {
        if chunk.len() == output.len() {
            continue;
        }
        let region = utf8_prefix(chunk, 500);
        let vendor = ioreg_quoted_value(region, "Vendor Name").unwrap_or_default();
        let product = ioreg_quoted_value(region, "Product Name").unwrap_or_default();
        let revision = ioreg_quoted_value(region, "Product Revision Level").unwrap_or_default();
        if vendor.is_empty() && product.is_empty() {
            continue;
        }
        let mut drive = Drive {
            device: String::new(),
            vendor: vendor.to_string(),
            product: product.to_string(),
            revision: revision.to_string(),
            ..Default::default()
        };
        drive.device = format!("/{service_class}/{}", drive.build_drive_id());
        drives.push(drive);
        if drives.len() >= MAX_OPTICAL_DRIVES {
            break;
        }
    }
    drives
}

/// Parse `drutil list` stdout into drives.
///
/// Example:
/// ```text
///    Vendor   Product           Rev   Bus       SupportLevel
/// 1  HL-DT-ST BD-RE BU50N       GE03  USB       Unsupported
/// ```
///
/// Device paths from drutil are 1-based indices (not MakeMKV `/IOBDServices/…`
/// paths). Prefer backend `-l` when a tool is configured so flash/probe get
/// the path sdftool actually accepts.
pub(crate) fn parse_drutil_list(output: &str) -> Vec<Drive> {
    let mut drives = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with("Vendor") {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let index = parts.next().unwrap_or("");
        if index.is_empty() || !index.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let Some(vendor) = parts.next() else {
            continue;
        };
        let rest: Vec<&str> = parts.collect();
        let bus_idx = rest.iter().position(|t| {
            matches!(
                *t,
                "USB" | "ATAPI" | "FireWire" | "SCSI" | "SATA" | "Thunderbolt"
            )
        });
        let Some(bus_i) = bus_idx else {
            continue;
        };
        if bus_i == 0 {
            continue;
        }
        let rev_i = bus_i - 1;
        let product = rest[..rev_i].join(" ");
        let revision = rest[rev_i].to_string();
        if product.is_empty() {
            continue;
        }
        drives.push(Drive {
            device: format!("drutil:{index}"),
            vendor: vendor.to_string(),
            product,
            revision,
            ..Default::default()
        });
    }
    drives
}

pub(crate) fn parse_vendor_product(name: &str) -> (String, String) {
    match name.split_once('_').or_else(|| name.split_once(' ')) {
        Some((v, p)) => (v.to_string(), p.to_string()),
        None => (String::new(), name.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf8_prefix_backs_off_to_char_boundary() {
        let mut text = "x".repeat(499);
        text.push('é');
        text.push_str("after");
        assert_eq!(utf8_prefix(&text, 500).len(), 499);
        assert_eq!(utf8_prefix(&text, 501).len(), 501);
    }

    #[test]
    fn ioreg_quoted_value_finds_keys_without_allocation_pattern() {
        let block = r#""Vendor Name"="HL-DT-ST" "Product Name"="BU40N""#;
        assert_eq!(ioreg_quoted_value(block, "Vendor Name"), Some("HL-DT-ST"));
        assert_eq!(ioreg_quoted_value(block, "Product Name"), Some("BU40N"));
        assert_eq!(ioreg_quoted_value(block, "Missing"), None);
    }
}
