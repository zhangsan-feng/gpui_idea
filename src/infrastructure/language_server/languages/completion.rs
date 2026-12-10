use lsp_types::{
    CompletionItem, CompletionItemKind, CompletionTextEdit, InsertTextFormat, Position, Range,
    TextEdit,
};

pub(super) struct CompletionPrefix<'a> {
    pub text: &'a str,
    pub start_byte: usize,
    pub range: Range,
}

pub(super) fn extract_prefix<'a>(
    text: &'a str,
    position: Position,
) -> Option<CompletionPrefix<'a>> {
    let cursor = byte_offset(text, position)?;
    let line_start = text[..cursor].rfind('\n').map_or(0, |index| index + 1);
    let mut start_byte = cursor;
    for (index, ch) in text[line_start..cursor].char_indices().rev() {
        if is_identifier_char(ch) {
            start_byte = line_start + index;
        } else {
            break;
        }
    }
    let prefix = &text[start_byte..cursor];
    let prefix_utf16: u32 = prefix.chars().map(|ch| ch.len_utf16() as u32).sum();
    let range = Range::new(
        Position::new(
            position.line,
            position.character.saturating_sub(prefix_utf16),
        ),
        position,
    );
    Some(CompletionPrefix {
        text: prefix,
        start_byte,
        range,
    })
}

pub(super) fn line_before(text: &str, byte: usize) -> &str {
    let line_start = text[..byte].rfind('\n').map_or(0, |index| index + 1);
    &text[line_start..byte]
}

pub(super) fn has_item(items: &[CompletionItem], label: &str, kind: CompletionItemKind) -> bool {
    items
        .iter()
        .any(|item| item.label == label && item.kind == Some(kind))
}

pub(super) fn keyword_item(
    label: &str,
    detail: &str,
    sort_text: &str,
    range: Range,
) -> CompletionItem {
    CompletionItem {
        label: label.into(),
        kind: Some(CompletionItemKind::KEYWORD),
        detail: Some(detail.into()),
        sort_text: Some(sort_text.into()),
        filter_text: Some(label.into()),
        insert_text_format: Some(InsertTextFormat::PLAIN_TEXT),
        text_edit: Some(CompletionTextEdit::Edit(TextEdit {
            range,
            new_text: label.into(),
        })),
        ..Default::default()
    }
}

pub(super) fn snippet_item(
    label: &str,
    filter_text: &str,
    detail: &str,
    sort_text: &str,
    range: Range,
    new_text: &str,
) -> CompletionItem {
    CompletionItem {
        label: label.into(),
        kind: Some(CompletionItemKind::SNIPPET),
        detail: Some(detail.into()),
        sort_text: Some(sort_text.into()),
        filter_text: Some(filter_text.into()),
        insert_text_format: Some(InsertTextFormat::SNIPPET),
        text_edit: Some(CompletionTextEdit::Edit(TextEdit {
            range,
            new_text: new_text.into(),
        })),
        ..Default::default()
    }
}

pub(super) fn byte_offset(text: &str, position: Position) -> Option<usize> {
    let mut line_start = 0;
    for _ in 0..position.line {
        let next = text[line_start..].find('\n')?;
        line_start += next + 1;
    }
    let line_end = text[line_start..]
        .find('\n')
        .map_or(text.len(), |offset| line_start + offset);
    let line = text[line_start..line_end].trim_end_matches('\r');
    let mut utf16 = 0u32;
    let mut byte = 0usize;
    for ch in line.chars() {
        if utf16 >= position.character {
            break;
        }
        utf16 += ch.len_utf16() as u32;
        byte += ch.len_utf8();
    }
    Some(line_start + byte)
}

fn is_identifier_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}
