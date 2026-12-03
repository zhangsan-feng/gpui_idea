use super::ResolvedDiagnostic;
use crate::{
    data_context::DATA_CONTEXT, domain::language_server::DocumentDiagnostic,
    event_bus::EVENT_BUS,
};
use ropey::{LineType, Rope};
use std::{
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
};
use tokio::sync::watch;

fn line_content_bounds(text: &Rope, line_index: usize) -> Range<usize> {
    let start = text.line_to_byte_idx(line_index, LineType::LF);
    let total_lines = text.len_lines(LineType::LF);
    let raw_end = if line_index + 1 < total_lines {
        text.line_to_byte_idx(line_index + 1, LineType::LF)
    } else {
        text.len()
    };
    let mut end = raw_end;
    for ch in text.slice(start..raw_end).chars_at(raw_end - start).reversed() {
        if matches!(ch, '\r' | '\n') {
            end -= ch.len_utf8();
        } else {
            break;
        }
    }
    start..end
}

fn utf16_position_to_byte(text: &Rope, line: u32, character: u32) -> Option<usize> {
    let total_lines = text.len_lines(LineType::LF);
    if total_lines == 0 {
        return None;
    }
    let line_index = (line as usize).min(total_lines - 1);
    let bounds = line_content_bounds(text, line_index);
    let mut units = 0u32;
    let mut offset = bounds.start;
    for ch in text.slice(bounds.clone()).chars() {
        if units >= character {
            break;
        }
        units = units.saturating_add(ch.len_utf16() as u32);
        offset += ch.len_utf8();
    }
    Some(offset.min(bounds.end))
}

fn ensure_visible_range(text: &Rope, line: u32, mut start: usize, mut end: usize) -> Option<Range<usize>> {
    let total = text.len();
    if total == 0 {
        return None;
    }
    start = start.min(total);
    end = end.min(total);
    if end < start {
        std::mem::swap(&mut start, &mut end);
    }
    if start < end {
        return Some(start..end);
    }
    // Expand empty ranges (e.g. missing semicolon at end of line) by one character
    // so both the wavy underline and hover hit-testing remain reachable.
    let total_lines = text.len_lines(LineType::LF);
    let line_index = (line as usize).min(total_lines.saturating_sub(1));
    let bounds = line_content_bounds(text, line_index);
    if bounds.start < bounds.end {
        if start < bounds.end {
            if let Some(ch) = text.chars_at(start).next() {
                return Some(start..(start + ch.len_utf8()).min(bounds.end));
            }
        }
        let anchor = start.min(bounds.end);
        if anchor > bounds.start {
            if let Some(ch) = text.chars_at(anchor).reversed().next() {
                return Some(anchor.saturating_sub(ch.len_utf8()).max(bounds.start)..anchor);
            }
        }
    }
    None
}

pub(super) fn resolve_ranges(
    text: &Rope,
    diagnostics: &[DocumentDiagnostic],
) -> Vec<ResolvedDiagnostic> {
    if diagnostics.is_empty() || text.len() == 0 {
        return Vec::new();
    }
    let mut resolved = Vec::with_capacity(diagnostics.len());
    for item in diagnostics {
        let Some(start) = utf16_position_to_byte(text, item.start_line, item.start_character)
        else {
            continue;
        };
        let Some(end) = utf16_position_to_byte(text, item.end_line, item.end_character) else {
            continue;
        };
        let Some(range) = ensure_visible_range(text, item.start_line, start, end) else {
            continue;
        };
        resolved.push(ResolvedDiagnostic {
            range,
            diagnostic: item.clone(),
        });
    }
    resolved.sort_by(|left, right| {
        (left.range.start, left.range.end, left.diagnostic.severity).cmp(&(
            right.range.start,
            right.range.end,
            right.diagnostic.severity,
        ))
    });
    resolved
}

pub(super) fn diagnostics_for_path(path: &Path) -> (u64, Arc<[DocumentDiagnostic]>) {
    DATA_CONTEXT.language_servers.diagnostics_for_path(path)
}

pub(super) fn subscribe() -> watch::Receiver<u64> {
    DATA_CONTEXT.language_servers.subscribe_diagnostics()
}

pub(super) fn sync_document(path: PathBuf, text: Rope) {
    EVENT_BUS.lsp_event.change_document(path, text);
}
