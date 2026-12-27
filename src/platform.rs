use std::sync::OnceLock;

/// Drive form factor classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriveFormFactor {
    Desktop,
    Slim,
    Unknown,
}

impl DriveFormFactor {
    pub fn label(self) -> &'static str {
        match self {
            Self::Desktop => "desktop",
            Self::Slim => "slim",
            Self::Unknown => "unknown",
        }
    }
}

/// Slim / laptop-style optical drive models (substring match).
pub const SLIM_MODELS: &[&str] = &[
    "BU40N", "BU50N", "BP71N", "WP50NB40", "BP50NB40", "BP55EB40", "BP60NB10", "BU20N", "BU30N",
];

/// Desktop optical drive models (substring match).
pub const DESKTOP_MODELS: &[&str] = &[
    "BW-16D1HT",
    "BW-16D1X-U",
    "BC-12D2HT",
    "BC-12B1ST",
    "BW-12B1ST",
    "WH16NS60",
    "BH16NS60",
    "WH16NS40",
    "BH16NS40",
    "WH14NS40",
    "BH14NS40",
    "BH16NS55",
    "BH16NS50",
    "BH14NS50",
    "BH14NS58",
    "BH16NS58",
    "WH16NS58",
    "UH12NS40",
    "CH12NS40",
    "BH40N",
    "BH50N",
    "BE16NU50",
    "BH14NS48",
    "BH16NS48",
];

const TWO_STEP_MODELS: &[&str] = &["BP50NB40", "WP50NB40", "BP55EB40"];

#[derive(Clone, Copy)]
struct ClassificationEntry {
    pattern: &'static str,
    slim: bool,
}

struct ByteEntry<T> {
    second: u8,
    value: T,
}

struct ByteTable<T> {
    offsets: [usize; 129],
    entries: Vec<ByteEntry<T>>,
    has_first: [bool; 128],
}

impl<T> ByteTable<T> {
    fn entries_for(&self, bytes: &[u8], offset: usize) -> &[ByteEntry<T>] {
        let first = bytes[offset] as usize;
        let entries = &self.entries[self.offsets[first]..self.offsets[first + 1]];
        if entries.is_empty() || offset + 1 >= bytes.len() {
            return &[];
        }
        let second = bytes[offset + 1];
        let lower = entries.partition_point(|entry| entry.second < second);
        let upper = lower + entries[lower..].partition_point(|entry| entry.second == second);
        &entries[lower..upper]
    }
}

struct ModelDispatch {
    classification: ByteTable<ClassificationEntry>,
    two_step: ByteTable<&'static str>,
}

fn build_byte_table<T: Copy>(items: &[(u8, u8, T)]) -> ByteTable<T> {
    let mut counts = [0usize; 128];
    for &(byte, _, _) in items {
        if byte.is_ascii() {
            counts[byte as usize] += 1;
        }
    }

    let mut offsets = [0usize; 129];
    for byte in 0..128 {
        offsets[byte + 1] = offsets[byte] + counts[byte];
    }

    let mut has_first = [false; 128];
    for byte in 0..128 {
        has_first[byte] = counts[byte] != 0;
    }

    let mut entries = Vec::with_capacity(items.len());
    for byte in 0..128 {
        entries.extend(
            items
                .iter()
                .filter(|&&(item_byte, _, _)| item_byte as usize == byte)
                .map(|&(_, second, item)| ByteEntry {
                    second,
                    value: item,
                }),
        );
    }
    for byte in 0..128 {
        entries[offsets[byte]..offsets[byte + 1]].sort_unstable_by_key(|entry| entry.second);
    }

    ByteTable {
        offsets,
        entries,
        has_first,
    }
}

fn model_dispatch() -> &'static ModelDispatch {
    static DISPATCH: OnceLock<ModelDispatch> = OnceLock::new();
    DISPATCH.get_or_init(|| {
        let mut classification = Vec::with_capacity(SLIM_MODELS.len() + DESKTOP_MODELS.len());
        classification.extend(SLIM_MODELS.iter().map(|&pattern| {
            (
                pattern.as_bytes()[0],
                pattern.as_bytes()[1],
                ClassificationEntry {
                    pattern,
                    slim: true,
                },
            )
        }));
        classification.extend(DESKTOP_MODELS.iter().map(|&pattern| {
            (
                pattern.as_bytes()[0],
                pattern.as_bytes()[1],
                ClassificationEntry {
                    pattern,
                    slim: false,
                },
            )
        }));
        let two_step: Vec<_> = TWO_STEP_MODELS
            .iter()
            .map(|&pattern| (pattern.as_bytes()[0], pattern.as_bytes()[1], pattern))
            .collect();
        ModelDispatch {
            classification: build_byte_table(&classification),
            two_step: build_byte_table(&two_step),
        }
    })
}

fn matches_any_at(bytes: &[u8], offset: usize, patterns: &[ByteEntry<&'static str>]) -> bool {
    patterns
        .iter()
        .any(|entry| bytes[offset..].starts_with(entry.value.as_bytes()))
}

fn contains_indexed(model: &str, table: &ByteTable<&'static str>) -> bool {
    let bytes = model.as_bytes();
    bytes.iter().enumerate().any(|(offset, &byte)| {
        byte.is_ascii()
            && table.has_first[byte as usize]
            && matches_any_at(bytes, offset, table.entries_for(bytes, offset))
    })
}

/// All known model substrings used for firmware binary scanning and classification.
pub fn known_models() -> impl Iterator<Item = &'static str> {
    DESKTOP_MODELS.iter().chain(SLIM_MODELS.iter()).copied()
}

/// Classify a drive from its product/model name.
pub fn classify_drive(model: &str) -> DriveFormFactor {
    let dispatch = model_dispatch();
    let bytes = model.as_bytes();
    let mut desktop = false;
    for (offset, &byte) in bytes.iter().enumerate() {
        if !byte.is_ascii() || !dispatch.classification.has_first[byte as usize] {
            continue;
        }
        for entry in dispatch.classification.entries_for(bytes, offset) {
            if bytes[offset..].starts_with(entry.value.pattern.as_bytes()) {
                if entry.value.slim {
                    return DriveFormFactor::Slim;
                }
                desktop = true;
            }
        }
    }
    if desktop {
        DriveFormFactor::Desktop
    } else {
        DriveFormFactor::Unknown
    }
}

/// Check if a drive model needs two-step flashing.
pub fn needs_two_step_flash(model: &str) -> bool {
    contains_indexed(model, &model_dispatch().two_step)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_drive_desktop_models() {
        assert_eq!(classify_drive("BW-16D1HT"), DriveFormFactor::Desktop);
        assert_eq!(
            classify_drive("HL-DT-ST BW-16D1HT"),
            DriveFormFactor::Desktop
        );
        assert_eq!(classify_drive("WH16NS60"), DriveFormFactor::Desktop);
        assert_eq!(classify_drive("BH16NS60"), DriveFormFactor::Desktop);
        assert_eq!(classify_drive("WH16NS40"), DriveFormFactor::Desktop);
        assert_eq!(classify_drive("BH14NS40"), DriveFormFactor::Desktop);
        assert_eq!(classify_drive("BH16NS55"), DriveFormFactor::Desktop);
        assert_eq!(classify_drive("BC-12D2HT"), DriveFormFactor::Desktop);
        assert_eq!(classify_drive("BW-16D1X-U"), DriveFormFactor::Desktop);
        assert_eq!(classify_drive("BH14NS48"), DriveFormFactor::Desktop);
        assert_eq!(classify_drive("BH16NS48"), DriveFormFactor::Desktop);
    }

    #[test]
    fn classify_drive_slim_models() {
        assert_eq!(classify_drive("BU40N"), DriveFormFactor::Slim);
        assert_eq!(classify_drive("BD-RE BU40N"), DriveFormFactor::Slim);
        assert_eq!(classify_drive("BU50N"), DriveFormFactor::Slim);
        assert_eq!(classify_drive("BP71N"), DriveFormFactor::Slim);
        assert_eq!(classify_drive("WP50NB40"), DriveFormFactor::Slim);
        assert_eq!(classify_drive("BP50NB40"), DriveFormFactor::Slim);
        assert_eq!(classify_drive("BP55EB40"), DriveFormFactor::Slim);
        assert_eq!(classify_drive("BP60NB10"), DriveFormFactor::Slim);
        assert_eq!(classify_drive("BU20N"), DriveFormFactor::Slim);
        assert_eq!(classify_drive("BU30N"), DriveFormFactor::Slim);
    }

    #[test]
    fn classify_drive_unknown_model() {
        assert_eq!(classify_drive("UNKNOWN-DRIVE"), DriveFormFactor::Unknown);
        assert_eq!(classify_drive(""), DriveFormFactor::Unknown);
        assert_eq!(classify_drive("SomeRandomDrive"), DriveFormFactor::Unknown);
    }

    #[test]
    fn classify_drive_slim_checked_before_desktop() {
        assert_eq!(classify_drive("BU40N"), DriveFormFactor::Slim);
        assert_eq!(
            classify_drive("BW-16D1HT enclosure with BU40N"),
            DriveFormFactor::Slim
        );
        assert_eq!(
            classify_drive("BU40N enclosure with BW-16D1HT"),
            DriveFormFactor::Slim
        );
    }

    #[test]
    fn needs_two_step_flash_matching_models() {
        assert!(needs_two_step_flash("BP50NB40"));
        assert!(needs_two_step_flash("WP50NB40"));
        assert!(needs_two_step_flash("BP55EB40"));
        assert!(needs_two_step_flash("HL-DT-ST BP50NB40"));
        assert!(needs_two_step_flash("BP50NB40-NB50"));
    }

    #[test]
    fn needs_two_step_flash_non_matching() {
        assert!(!needs_two_step_flash("BU40N"));
        assert!(!needs_two_step_flash("WH16NS60"));
        assert!(!needs_two_step_flash(""));
        assert!(!needs_two_step_flash("BW-16D1HT"));
    }

    #[test]
    fn form_factor_label() {
        assert_eq!(DriveFormFactor::Desktop.label(), "desktop");
        assert_eq!(DriveFormFactor::Slim.label(), "slim");
        assert_eq!(DriveFormFactor::Unknown.label(), "unknown");
    }

    #[test]
    fn known_models_covers_classification_tables() {
        let models: Vec<_> = known_models().collect();
        assert_eq!(models.len(), DESKTOP_MODELS.len() + SLIM_MODELS.len());
        for m in DESKTOP_MODELS {
            assert!(models.contains(m), "missing desktop model {m}");
        }
        for m in SLIM_MODELS {
            assert!(models.contains(m), "missing slim model {m}");
        }
        assert_eq!(classify_drive("BW-16D1X-U"), DriveFormFactor::Desktop);
    }
}
