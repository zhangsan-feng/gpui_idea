use super::OutdentEdit;
use crate::application::editor::DOCUMENT_TAB_SIZE;
use ropey::{LineType, Rope};
use std::ops::Range;

pub(crate) fn outdent(
    state: &mut gpui_kit::component::input::EditorState,
    window: &mut gpui_kit::Window,
    cx: &mut gpui_kit::Context<gpui_kit::component::input::EditorState>,
) -> bool {
    use gpui_kit::EntityInputHandler as _;

    if !state.is_editable() {
        return false;
    }
    let text = state.text();
    let Some(edit) = outdent_edit(text, state.selected_range()) else {
        return false;
    };
    tracing::debug!(
        removed_bytes = edit.range.len() - edit.replacement.len(),
        "outdenting short or mixed document whitespace"
    );
    let range = text.byte_to_utf16_idx(edit.range.start)..text.byte_to_utf16_idx(edit.range.end);
    let reversed = state.is_selection_reversed();
    state.replace_text_in_range(Some(range), &edit.replacement, window, cx);
    state.set_selected_range_with_direction(edit.selection, reversed, cx);
    true
}

pub(crate) fn select_line_for_cut(
    editor: &mut gpui_kit::component::input::EditorState,
    cx: &mut gpui_kit::Context<gpui_kit::component::input::EditorState>,
) {
    use gpui_kit::component::input::RopeExt as _;

    // Let the component handle existing selections and enforce edit restrictions.
    if !editor.is_editable() || editor.presentation().is_masked() || editor.is_copyable() {
        return;
    }
    let text = editor.text();
    let row = text.offset_to_point(editor.cursor()).row;
    let mut start = text.line_start_offset(row);
    let end = text.line_start_offset(row + 1);
    // Removing the final empty line also removes its preceding line ending.
    if start == end && start > 0 {
        start -= 1;
        if text.slice(..start).chars().reversed().next() == Some('\r') {
            start -= 1;
        }
    }
    if start < end {
        editor.set_selected_range(start..end, cx);
    }
}

pub(crate) fn duplicate_line(
    editor: &mut gpui_kit::component::input::EditorState,
    window: &mut gpui_kit::Window,
    cx: &mut gpui_kit::Context<gpui_kit::component::input::EditorState>,
) {
    use gpui_kit::component::input::RopeExt as _;

    if !editor.is_editable() || editor.presentation().is_masked() {
        return;
    }
    let text = editor.text();
    let cursor = editor.cursor();
    let row = text.offset_to_point(cursor).row;
    let start = text.line_start_offset(row);
    let end = text.line_start_offset(row + 1);
    let line = text.slice(start..end).to_string();
    let (insertion, duplicate_start) = if line.ends_with('\n') {
        (line, end)
    } else {
        // The last line has no terminator; retain the document's line ending.
        let first_line = text.slice(..text.line_start_offset(1)).to_string();
        let newline = if first_line.ends_with("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        (format!("{newline}{line}"), end + newline.len())
    };
    editor.set_selected_range(end..end, cx);
    editor.insert(insertion, window, cx);
    let caret = duplicate_start + cursor.saturating_sub(start);
    editor.set_selected_range(caret..caret, cx);
    tracing::debug!(row, "editor line duplicated");
}

fn outdent_edit(text: &Rope, selection: Range<usize>) -> Option<OutdentEdit> {
    let lines = LineType::LF;
    let first_row = text.byte_to_line_idx(selection.start, lines);
    let last_row = text.byte_to_line_idx(selection.end, lines);
    let mut cuts = Vec::new();
    let mut requires_fallback = false;
    for row in first_row..=last_row {
        let start = text.line_to_byte_idx(row, lines);
        let mut columns = 0;
        let mut bytes = 0;
        let mut only_ascii_spaces = true;
        for ch in text.line(row, lines).chars() {
            let width = match ch {
                '\t' => DOCUMENT_TAB_SIZE - columns,
                ' '
                | '\u{00a0}'
                | '\u{1680}'
                | '\u{2000}'..='\u{200a}'
                | '\u{202f}'
                | '\u{205f}' => 1,
                '\u{3000}' => 2,
                _ => break,
            };
            if columns + width > DOCUMENT_TAB_SIZE {
                break;
            }
            columns += width;
            bytes += ch.len_utf8();
            only_ascii_spaces &= ch == ' ';
            if columns == DOCUMENT_TAB_SIZE {
                break;
            }
        }
        if bytes > 0 {
            requires_fallback |= !only_ascii_spaces || columns < DOCUMENT_TAB_SIZE;
            cuts.push(start..start + bytes);
        }
    }

    if !requires_fallback {
        return None;
    }
    let range = cuts.first()?.start..cuts.last()?.end;
    let map_offset = |offset: usize| {
        offset
            - cuts
                .iter()
                .map(|cut| cut.end.min(offset) - cut.start.min(offset))
                .sum::<usize>()
    };
    let mut replacement = String::new();
    let mut start = range.start;
    for cut in &cuts {
        for chunk in text.slice(start..cut.start).chunks() {
            replacement.push_str(chunk);
        }
        start = cut.end;
    }
    Some(OutdentEdit {
        range,
        replacement,
        selection: map_offset(selection.start)..map_offset(selection.end),
    })
}

#[cfg(windows)]
pub(super) fn normalize_pasted_line_endings(text: &str) -> Option<(String, usize)> {
    let bytes = text.as_bytes();
    let bare_cr = bytes
        .iter()
        .enumerate()
        .filter(|&(index, byte)| *byte == b'\r' && bytes.get(index + 1) != Some(&b'\n'))
        .count();

    // DirectWrite treats standalone CR as a break inside an LF-indexed row.
    // Canonicalize each break before layout, counting CRLF as one break.
    (bare_cr > 0).then(|| (text.replace("\r\n", "\n").replace('\r', "\n"), bare_cr))
}
