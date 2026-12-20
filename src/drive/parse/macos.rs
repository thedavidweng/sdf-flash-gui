//! macOS drive enumeration output parsers (`ioreg`, `drutil`, system_profiler
//! names). Pure functions over captured command output.

use super::{Drive, MAX_OPTICAL_DRIVES};

/// Extract `"Key"="Value"` pairs from an IORegistry property dump block.
fn ioreg_quoted_value(block: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"=");
    let idx = block.find(&needle)?;
    let rest = &block[idx + needle.len()..];
    let rest = rest.trim_start();
    if !rest.starts_with('"') {
        return None;
    }
    let end = rest[1..].find('"')?;
    Some(rest[1..1 + end].to_string())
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
        let region = chunk.get(..500).unwrap_or(chunk);
        let vendor = ioreg_quoted_value(region, "Vendor Name").unwrap_or_default();
        let product = ioreg_quoted_value(region, "Product Name").unwrap_or_default();
        let revision = ioreg_quoted_value(region, "Product Revision Level").unwrap_or_default();
        if vendor.is_empty() && product.is_empty() {
            continue;
        }
        let mut drive = Drive {
            device: String::new(),
            vendor,
            product,
            revision,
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
