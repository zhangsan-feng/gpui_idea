use super::{HoverInfo, HoverSection};
use crate::{data_context::DATA_CONTEXT, infrastructure::INFRASTRUCTURE};
use anyhow::Result;
use lsp_types::{Hover, HoverContents, MarkedString, Position};
use ropey::{LineType, Rope};
use std::{ops::Range, path::PathBuf};
use tokio::sync::watch;

fn identifier_char(ch: char) -> bool {
    ch.is_alphanumeric() || matches!(ch, '_' | '$')
}

fn cancelled(cancel: &watch::Receiver<bool>) -> bool {
    *cancel.borrow() || cancel.has_changed().is_err()
}

pub(super) fn identifier_range_at(text: &Rope, offset: usize) -> Option<Range<usize>> {
    if offset >= text.len() || !text.is_char_boundary(offset) {
        return None;
    }
    let ch = text.chars_at(offset).next()?;
    if !identifier_char(ch) {
        return None;
    }
    let mut start = offset;
    for prev in text.chars_at(offset).reversed().take(256) {
        if identifier_char(prev) {
            start -= prev.len_utf8();
        } else {
            break;
        }
    }
    let mut end = offset;
    for next in text.chars_at(offset).take(256) {
        if identifier_char(next) {
            end += next.len_utf8();
        } else {
            break;
        }
    }
    // Skip pure numeric literals.
    let first = text.chars_at(start).next()?;
    if first.is_numeric() {
        return None;
    }
    (start < end).then_some(start..end)
}

fn byte_offset(text: &Rope, position: Position) -> Option<usize> {
    let lines = text.len_lines(LineType::LF);
    if position.line as usize >= lines {
        return None;
    }
    let start = text.line_to_byte_idx(position.line as usize, LineType::LF);
    let mut units = 0u32;
    let mut offset = start;
    for ch in text.chars_at(start) {
        if units >= position.character {
            break;
        }
        if ch == '\n' || ch == '\r' {
            break;
        }
        units = units.saturating_add(ch.len_utf16() as u32);
        offset += ch.len_utf8();
    }
    Some(offset.min(text.len()))
}

fn normalize_code_language(raw: &str, fallback: &str) -> String {
    let lower = raw.trim().to_ascii_lowercase();
    match lower.as_str() {
        "" => fallback.to_owned(),
        "golang" => "go".to_owned(),
        "rs" => "rust".to_owned(),
        "py" => "python".to_owned(),
        "ts" => "typescript".to_owned(),
        "js" => "javascript".to_owned(),
        "jsx" => "javascript".to_owned(),
        "tsx" => "tsx".to_owned(),
        "c++" => "cpp".to_owned(),
        "yml" => "yaml".to_owned(),
        "md" => "markdown".to_owned(),
        other => other.to_owned(),
    }
}

fn strip_markdown_links(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            let next = bytes[i + 1] as char;
            if matches!(next, '\\' | '`' | '*' | '_' | '[' | ']' | '(' | ')' | '#') {
                out.push(next);
                i += 2;
                continue;
            }
        }
        if bytes[i] == b'[' {
            if let Some(close_bracket) = line[i + 1..].find(']') {
                let label_end = i + 1 + close_bracket;
                if bytes.get(label_end + 1) == Some(&b'(') {
                    if let Some(close_paren) = line[label_end + 2..].find(')') {
                        let label = &line[i + 1..label_end];
                        let url = &line[label_end + 2..label_end + 2 + close_paren];
                        // Omit gopls's external pkg.go.dev footer link noise.
                        if !url.contains("pkg.go.dev") {
                            out.push_str(&label.replace('`', ""));
                        }
                        i = label_end + 2 + close_paren + 1;
                        continue;
                    }
                }
            }
        }
        let ch = line[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn parse_markdown(markdown: &str, fallback_lang: &str, sections: &mut Vec<HoverSection>) {
    let mut in_code = false;
    let mut code_lang = String::new();
    let mut code_lines: Vec<String> = Vec::new();
    let mut text_lines: Vec<String> = Vec::new();

    let flush_text = |text_lines: &mut Vec<String>, sections: &mut Vec<HoverSection>| {
        let joined = text_lines.join("\n").trim().to_owned();
        text_lines.clear();
        if !joined.is_empty() {
            sections.push(HoverSection::Text(joined));
        }
    };

    for raw_line in markdown.lines() {
        let trimmed = raw_line.trim();
        if let Some(fence) = trimmed.strip_prefix("```") {
            if in_code {
                let code = code_lines.join("\n").trim_end().to_owned();
                code_lines.clear();
                if !code.is_empty() {
                    sections.push(HoverSection::Code {
                        language: normalize_code_language(&code_lang, fallback_lang),
                        code,
                    });
                }
                in_code = false;
                code_lang.clear();
            } else {
                flush_text(&mut text_lines, sections);
                in_code = true;
                code_lang = fence.trim().to_owned();
            }
            continue;
        }
        if in_code {
            code_lines.push(raw_line.to_owned());
            continue;
        }
        if matches!(trimmed, "---" | "***" | "___") {
            flush_text(&mut text_lines, sections);
            if !sections.is_empty() && !matches!(sections.last(), Some(HoverSection::Divider)) {
                sections.push(HoverSection::Divider);
            }
            continue;
        }
        let cleaned = strip_markdown_links(raw_line);
        let cleaned_trimmed = cleaned.trim();
        if cleaned_trimmed.is_empty() {
            if !text_lines.is_empty() && !text_lines.last().is_some_and(String::is_empty) {
                text_lines.push(String::new());
            }
            continue;
        }
        text_lines.push(cleaned_trimmed.to_owned());
    }

    if in_code {
        let code = code_lines.join("\n").trim_end().to_owned();
        if !code.is_empty() {
            sections.push(HoverSection::Code {
                language: normalize_code_language(&code_lang, fallback_lang),
                code,
            });
        }
    } else {
        flush_text(&mut text_lines, sections);
    }

    while matches!(sections.last(), Some(HoverSection::Divider)) {
        sections.pop();
    }
}

fn parse_hover_contents(contents: &HoverContents, fallback_lang: &str) -> Vec<HoverSection> {
    let mut sections = Vec::new();
    match contents {
        HoverContents::Scalar(scalar) => match scalar {
            MarkedString::String(text) => parse_markdown(text, fallback_lang, &mut sections),
            MarkedString::LanguageString(ls) => {
                let code = ls.value.trim_end().to_owned();
                if !code.is_empty() {
                    sections.push(HoverSection::Code {
                        language: normalize_code_language(&ls.language, fallback_lang),
                        code,
                    });
                }
            }
        },
        HoverContents::Markup(markup) => {
            parse_markdown(&markup.value, fallback_lang, &mut sections);
        }
        HoverContents::Array(items) => {
            for item in items {
                match item {
                    MarkedString::String(text) => {
                        parse_markdown(text, fallback_lang, &mut sections)
                    }
                    MarkedString::LanguageString(ls) => {
                        let code = ls.value.trim_end().to_owned();
                        if !code.is_empty() {
                            sections.push(HoverSection::Code {
                                language: normalize_code_language(&ls.language, fallback_lang),
                                code,
                            });
                        }
                    }
                }
            }
        }
    }
    sections
}

fn primary_code_signature(sections: &[HoverSection]) -> Option<&str> {
    sections.iter().find_map(|section| match section {
        HoverSection::Code { code, .. } => Some(code.as_str()),
        _ => None,
    })
}

fn build_sections(primary: &Hover, type_hover: Option<&Hover>, fallback_lang: &str) -> Vec<HoverSection> {
    let mut sections = parse_hover_contents(&primary.contents, fallback_lang);
    if let Some(type_hover) = type_hover {
        let type_sections = parse_hover_contents(&type_hover.contents, fallback_lang);
        let same = primary_code_signature(&sections) == primary_code_signature(&type_sections);
        let has_struct_body = type_sections.iter().any(|section| match section {
            HoverSection::Code { code, .. } => code.contains('{') || code.lines().count() > 1,
            _ => false,
        });
        if !same && has_struct_body {
            if !sections.is_empty() && !matches!(sections.last(), Some(HoverSection::Divider)) {
                sections.push(HoverSection::Divider);
            }
            sections.extend(type_sections);
        }
    }
    sections
}

pub(super) async fn resolve(
    path: PathBuf,
    text: Rope,
    offset: usize,
    cancel: watch::Receiver<bool>,
) -> Result<Option<HoverInfo>> {
    if cancelled(&cancel) || !DATA_CONTEXT.has_project() {
        return Ok(None);
    }
    let Some(language) = crate::domain::language_server::language_for_path(&path) else {
        return Ok(None);
    };
    let Some(word_range) = identifier_range_at(&text, offset) else {
        return Ok(None);
    };
    let buffer = text.clone();
    let (position, source) = tokio::task::spawn_blocking(move || {
        let line = buffer.byte_to_line_idx(offset, LineType::LF);
        let start = buffer.line_to_byte_idx(line, LineType::LF);
        let units = buffer
            .slice(start..offset)
            .chars()
            .map(char::len_utf16)
            .sum::<usize>();
        (Position::new(line as u32, units as u32), buffer.to_string())
    })
    .await?;
    if cancelled(&cancel) {
        return Ok(None);
    }
    let Some((primary, type_hover)) = INFRASTRUCTURE
        .language_servers
        .hover(
            DATA_CONTEXT.project_root().to_owned(),
            path,
            source,
            position,
            language,
            cancel.clone(),
        )
        .await?
    else {
        return Ok(None);
    };
    if cancelled(&cancel) {
        return Ok(None);
    }
    let sections = build_sections(&primary, type_hover.as_ref(), language);
    if sections.is_empty() {
        return Ok(None);
    }
    let range = primary
        .range
        .and_then(|range| {
            let start = byte_offset(&text, range.start)?;
            let end = byte_offset(&text, range.end)?;
            (start < end).then_some(start..end)
        })
        .unwrap_or(word_range);
    Ok(Some(HoverInfo { range, sections }))
}
