use crate::i18n::{t, L10nKey, Language};
use crate::process::OperationControl;

use std::collections::VecDeque;
use std::ops::Range;
use std::sync::Arc;

use eframe::egui;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopDialog {
    None,
    ConfirmStop,
    ConfirmForceKill,
}

pub struct OperationRuntime {
    status_text_cache: StatusTextCache,
    pub status_message: String,
    pub progress: f32,
    pub progress_indeterminate: bool,
    pub busy: bool,
    pub probing: bool,
    /// Backing storage for [`Self::log_line`] rows; trimmed bytes are compacted in batches.
    pub log_text: String,
    pub(super) log_line_offsets: VecDeque<Range<usize>>,
    pub(super) log_truncation_marker: Option<String>,
    pub(super) log_truncation_lang: Option<Language>,
    pub stop_dialog: StopDialog,
    pub active_operation: Option<Arc<OperationControl>>,
    pub probe_control: Option<Arc<OperationControl>>,
    /// Drive index for the in-flight auto-probe (if any).
    pub probing_drive: Option<usize>,
    /// User declined force-kill; keep the UI locked until the backend exits.
    pub waiting_for_backend_stop: bool,
}

impl Default for OperationRuntime {
    fn default() -> Self {
        Self {
            status_text_cache: StatusTextCache::default(),
            status_message: t(L10nKey::StatusReady, Language::English).to_string(),
            progress: 0.0,
            progress_indeterminate: false,
            busy: false,
            probing: false,
            log_text: String::new(),
            log_line_offsets: VecDeque::new(),
            log_truncation_marker: None,
            log_truncation_lang: None,
            stop_dialog: StopDialog::None,
            active_operation: None,
            probe_control: None,
            probing_drive: None,
            waiting_for_backend_stop: false,
        }
    }
}

impl OperationRuntime {
    pub fn log_line_count(&self) -> usize {
        self.log_line_offsets.len() + usize::from(self.log_truncation_marker.is_some())
    }

    pub fn log_line(&self, idx: usize) -> Option<&str> {
        if let Some(marker) = &self.log_truncation_marker {
            if idx == 0 {
                return Some(marker);
            }
            return self
                .log_line_offsets
                .get(idx - 1)
                .map(|range| &self.log_text[range.clone()]);
        }
        self.log_line_offsets
            .get(idx)
            .map(|range| &self.log_text[range.clone()])
    }

    pub fn status_widget_text(&mut self) -> egui::WidgetText {
        self.status_text_cache.get(&self.status_message)
    }
}

#[derive(Debug, Default)]
pub struct StatusTextCache {
    source: String,
    rendered: Option<egui::WidgetText>,
}

impl StatusTextCache {
    pub fn get(&mut self, status: &str) -> egui::WidgetText {
        let trimmed = status.trim_end_matches('…');
        if self.rendered.is_none() || self.source != trimmed {
            self.source.clear();
            self.source.push_str(trimmed);
            self.rendered = Some(egui::WidgetText::from(egui::RichText::new(format!(
                "{trimmed}…"
            ))));
        }
        self.rendered.clone().unwrap_or_default()
    }
}

#[derive(Debug, Default)]
pub struct ShortcutHintCache {
    entries: Vec<ShortcutHintEntry>,
}

#[derive(Debug)]
struct ShortcutHintEntry {
    base: String,
    mac: String,
    other: String,
    extra: Option<String>,
    rendered: egui::WidgetText,
}

impl ShortcutHintCache {
    pub fn get(
        &mut self,
        base: &str,
        mac: &str,
        other: &str,
        extra: Option<&str>,
    ) -> egui::WidgetText {
        let idx = self
            .entries
            .iter()
            .position(|entry| {
                entry.base == base
                    && entry.mac == mac
                    && entry.other == other
                    && entry.extra.as_deref() == extra
            })
            .unwrap_or_else(|| {
                let combo = if cfg!(target_os = "macos") {
                    mac
                } else {
                    other
                };
                let text = match extra {
                    Some(extra) => format!("{base} ({combo})\n{extra}"),
                    None => format!("{base} ({combo})"),
                };
                self.entries.push(ShortcutHintEntry {
                    base: base.to_string(),
                    mac: mac.to_string(),
                    other: other.to_string(),
                    extra: extra.map(str::to_string),
                    rendered: egui::WidgetText::from(egui::RichText::new(text)),
                });
                self.entries.len() - 1
            });
        self.entries[idx].rendered.clone()
    }
}
