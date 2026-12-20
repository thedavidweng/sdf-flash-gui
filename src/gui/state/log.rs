use crate::i18n::{t, L10nKey};

use super::AppState;

use std::collections::VecDeque;
use std::ops::Range;

/// Maximum rows exposed through [`crate::gui::state::OperationRuntime::log_line`].
pub(super) const LOG_MAX_LINES: usize = 500;

impl AppState {
    pub fn log(&mut self, msg: &str) {
        if self.runtime.log_text.is_empty() && msg.is_empty() {
            return;
        }
        let old_len = self.runtime.log_text.len();
        let msg_start = if old_len == 0 {
            0
        } else {
            let last_byte = self.runtime.log_text.as_bytes()[old_len - 1];
            self.runtime.log_text.push('\n');
            if last_byte == b'\n' {
                self.runtime.log_line_offsets.push_back(old_len..old_len);
            } else if last_byte == b'\r' {
                if let Some(last_line) = self.runtime.log_line_offsets.back_mut() {
                    last_line.end -= 1;
                }
            }
            old_len + 1
        };
        self.runtime.log_text.push_str(msg);
        push_line_ranges(&mut self.runtime.log_line_offsets, msg, msg_start);
        self.trim_log();
    }

    fn trim_log(&mut self) {
        let line_count = self.runtime.log_line_offsets.len();
        if line_count <= LOG_MAX_LINES - usize::from(self.runtime.log_truncation_marker.is_some()) {
            return;
        }
        if self.runtime.log_truncation_marker.is_none()
            || self.runtime.log_truncation_lang != Some(self.chrome.resolved_lang)
        {
            self.runtime.log_truncation_marker =
                Some(t(L10nKey::LogTruncated, self.chrome.resolved_lang).to_string());
            self.runtime.log_truncation_lang = Some(self.chrome.resolved_lang);
        }
        let retained_lines = LOG_MAX_LINES - 1;
        let drop_lines = line_count - retained_lines;
        if drop_lines == 0 {
            return;
        }
        for _ in 0..drop_lines {
            self.runtime.log_line_offsets.pop_front();
        }
        let hidden_bytes = self
            .runtime
            .log_line_offsets
            .front()
            .map(|range| range.start)
            .unwrap_or(self.runtime.log_text.len());
        let visible_bytes = self.runtime.log_text.len() - hidden_bytes;
        if hidden_bytes > visible_bytes / 4 {
            self.runtime.log_text.replace_range(..hidden_bytes, "");
            for range in &mut self.runtime.log_line_offsets {
                range.start -= hidden_bytes;
                range.end -= hidden_bytes;
            }
        }
    }
}

fn push_line_ranges(offsets: &mut VecDeque<Range<usize>>, msg: &str, base: usize) {
    let mut line_start = 0;
    for (newline_idx, _) in msg.match_indices('\n') {
        let line_end = if newline_idx > 0 && msg.as_bytes()[newline_idx - 1] == b'\r' {
            newline_idx - 1
        } else {
            newline_idx
        };
        offsets.push_back(base + line_start..base + line_end);
        line_start = newline_idx + 1;
    }
    if line_start < msg.len() {
        offsets.push_back(base + line_start..base + msg.len());
    }
}
