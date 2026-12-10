use super::super::completion;
use gpui_kit::component::highlighter::LanguageRegistry;
use lsp_types::{CompletionItem, Position, Range};
use std::{borrow::Cow, ops};
use tree_sitter::{Node, Parser, Tree};

pub(in crate::infrastructure::language_server) fn completions(
    text: &str,
    position: Position,
) -> Option<Vec<CompletionItem>> {
    in_tag_completions(text, position).or_else(|| tag_after_type(text, position))
}

fn tag_after_type(text: &str, position: Position) -> Option<Vec<CompletionItem>> {
    let prefix = completion::extract_prefix(text, position)?;
    if prefix.text.is_empty()
        || !"json".starts_with(prefix.text)
        || !completion::line_before(text, prefix.start_byte).ends_with([' ', '\t'])
    {
        return None;
    }
    let rest = &text[prefix.start_byte + prefix.text.len()..];
    let tail = rest.trim_start_matches([' ', '\t']);
    if !tail.is_empty()
        && !tail.starts_with(['\r', '\n', ';', '}'])
        && !tail.starts_with("//")
        && !tail.starts_with("/*")
    {
        return None;
    }

    // Let the Go grammar validate that this token belongs in a field's tag slot.
    let source = format!("{}``{rest}", &text[..prefix.start_byte]);
    let tree = parse_go(&source)?;
    let field = tagged_field(&tree, prefix.start_byte..prefix.start_byte + 2)?;
    // A lone identifier followed by a word can still be a field name and its type.
    field.child_by_field_name("name")?;
    let name = field_name(field, &source)?;
    let names = ordered_names(name, preferred_style(field, &source));
    Some(tag_items(names, prefix.range, "`", "`"))
}

fn in_tag_completions(text: &str, position: Position) -> Option<Vec<CompletionItem>> {
    let cursor = completion::byte_offset(text, position)?;
    let line_start = text[..cursor].rfind('\n').map_or(0, |index| index + 1);
    let opening = line_start + text[line_start..cursor].rfind('`')?;
    let start = opening + 1;
    let line_end = cursor
        + text[cursor..]
            .find(['\r', '\n'])
            .unwrap_or(text.len() - cursor);
    let closing = text[cursor..line_end].find('`').map(|index| cursor + index);
    let end = closing.unwrap_or(line_end);
    let source = if closing.is_some() {
        Cow::Borrowed(text)
    } else {
        // Give the parser a complete literal even when only its opening backtick exists.
        let mut source = String::with_capacity(text.len() + 1);
        source.push_str(&text[..end]);
        source.push('`');
        source.push_str(&text[end..]);
        Cow::Owned(source)
    };
    let tree = parse_go(&source)?;
    let field = tagged_field(&tree, opening..end + 1)?;
    let name = field_name(field, &source)?;
    let names = || ordered_names(name, preferred_style(field, &source));
    let tag = &text[start..end];
    let caret = cursor - start;
    let edit_range = |range: ops::Range<usize>| {
        let column = |byte| text[line_start..start + byte].encode_utf16().count() as u32;
        Range::new(
            Position::new(position.line, column(range.start)),
            Position::new(position.line, column(range.end)),
        )
    };
    let backtick = |edit_end| {
        if closing.is_none() && edit_end == tag.len() {
            "`"
        } else {
            ""
        }
    };

    let entries = entries(tag);
    let active = entries.iter().find(|entry| {
        (entry.key.start..=entry.key.end).contains(&caret)
            || entry
                .value
                .as_ref()
                .is_some_and(|value| value.contains(&caret) || caret == value.end)
            || (entry.value.is_none() && (entry.key.end..=entry.end).contains(&caret))
    });
    if let Some(entry) = active
        && let Some(value) = &entry.value
        && caret >= value.start
    {
        if &tag[entry.key.clone()] != "json" {
            return None;
        }
        let before = &tag[value.start..caret];
        let after = &tag[caret..value.end];
        let start = before
            .rfind(',')
            .map_or(value.start, |index| value.start + index + 1);
        let end = after.find(',').map_or(value.end, |index| caret + index);
        let finish_tag = closing.is_none() && end == value.end && entry.end == tag.len();
        let edit_end = if finish_tag { entry.end } else { end };
        let range = edit_range(start..edit_end);
        let quote = if end == value.end && (!entry.closed || finish_tag) {
            "\""
        } else {
            ""
        };
        let suffix = if finish_tag { "`" } else { "" };
        if start != value.start {
            let used = tag[value.start..start - 1]
                .split(',')
                .skip(1)
                .chain(tag[end..value.end].split(',').skip(1));
            return Some(
                ["omitempty", "omitzero", "string"]
                    .into_iter()
                    .filter(|option| !used.clone().any(|existing| existing == *option))
                    .enumerate()
                    .map(|(rank, option)| {
                        completion::snippet_item(
                            option,
                            option,
                            "JSON 标签选项",
                            &format!("0{rank}"),
                            range,
                            &format!("{option}$0{quote}{suffix}"),
                        )
                    })
                    .collect(),
            );
        }
        return Some(
            names()
                .into_iter()
                .chain(["-".to_owned()])
                .enumerate()
                .map(|(rank, name)| {
                    completion::snippet_item(
                        &name,
                        &name,
                        "JSON 字段名",
                        &format!("0{rank}"),
                        range,
                        &format!("{name}$0{quote}{suffix}"),
                    )
                })
                .collect(),
        );
    }

    if entries.iter().any(|entry| {
        &tag[entry.key.clone()] == "json" && active.is_none_or(|active| active.key != entry.key)
    }) {
        return Some(Vec::new());
    }
    let Some(range) = active
        .map(|entry| entry.key.clone())
        .or_else(|| (caret == 0 || tag[..caret].ends_with(' ')).then_some(caret..caret))
    else {
        return Some(Vec::new());
    };
    if !"json".starts_with(&tag[range.start..caret.min(range.end)]) {
        return None;
    }
    if active.is_some_and(|entry| entry.value.is_some()) {
        return Some(vec![completion::keyword_item(
            "json",
            "JSON 标签键",
            "0",
            edit_range(range),
        )]);
    }
    let end = active.map_or(range.end, |entry| entry.end);
    Some(tag_items(
        names(),
        edit_range(range.start..end),
        "",
        backtick(end),
    ))
}

fn parse_go(source: &str) -> Option<Tree> {
    let grammar = LanguageRegistry::singleton().language("go")?.language?;
    let mut parser = Parser::new();
    parser.set_language(&grammar).ok()?;
    parser.parse(source.as_bytes(), None)
}

fn tagged_field(tree: &Tree, tag: ops::Range<usize>) -> Option<Node<'_>> {
    let mut node = tree
        .root_node()
        .named_descendant_for_byte_range(tag.start, tag.start + 1)?;
    while node.kind() != "raw_string_literal" {
        node = node.parent()?;
    }
    let field = node.parent()?;
    (node.byte_range() == tag
        && field.kind() == "field_declaration"
        && field.child_by_field_name("tag") == Some(node))
    .then_some(field)
}

fn tag_items(
    names: Vec<String>,
    range: Range,
    opening: &str,
    closing: &str,
) -> Vec<CompletionItem> {
    names
        .into_iter()
        .enumerate()
        .map(|(rank, name)| {
            completion::snippet_item(
                &format!("{opening}json:\"{name}\"{closing}"),
                "json",
                "JSON 字段标签",
                &format!("0{rank}"),
                range,
                &format!("{opening}json:\"{name}$0\"{closing}"),
            )
        })
        .collect()
}

struct Entry {
    key: ops::Range<usize>,
    value: Option<ops::Range<usize>>,
    end: usize,
    closed: bool,
}

fn entries(tag: &str) -> Vec<Entry> {
    let mut entries = Vec::new();
    let mut offset = 0;
    while offset < tag.len() {
        offset += tag[offset..].len() - tag[offset..].trim_start_matches(' ').len();
        if offset == tag.len() {
            break;
        }
        let key_start = offset;
        let key_end = offset + tag[offset..].find([' ', ':']).unwrap_or(tag.len() - offset);
        offset = key_end;
        let mut value = None;
        let mut closed = false;
        if let Some(rest) = tag[offset..].strip_prefix(":\"") {
            let value_start = offset + 2;
            let mut escaped = false;
            let quote = rest.char_indices().find_map(|(index, ch)| {
                if std::mem::take(&mut escaped) {
                    return None;
                }
                escaped = ch == '\\';
                (ch == '"').then_some(index)
            });
            let value_end = value_start + quote.unwrap_or(rest.len());
            closed = quote.is_some();
            offset = value_end + usize::from(closed);
            value = Some(value_start..value_end);
        } else if tag[offset..].starts_with(':') {
            offset += 1;
        }
        entries.push(Entry {
            key: key_start..key_end,
            value,
            end: offset,
            closed,
        });
    }
    entries
}

fn field_name<'a>(field: Node<'_>, source: &'a str) -> Option<&'a str> {
    let node = if let Some(name) = field.child_by_field_name("name") {
        name
    } else {
        let mut typ = field.child_by_field_name("type")?;
        if typ.kind() == "generic_type" {
            typ = typ.child_by_field_name("type")?;
        }
        typ.child_by_field_name("name").unwrap_or(typ)
    };
    source.get(node.byte_range())
}

fn preferred_style(field: Node<'_>, source: &str) -> usize {
    let mut scores = [0; 4];
    if let Some(fields) = field.parent() {
        for sibling in fields
            .named_children(&mut fields.walk())
            .filter(|node| *node != field)
        {
            let Some(raw) = sibling.child_by_field_name("tag") else {
                continue;
            };
            let Some(raw) = source[raw.byte_range()]
                .strip_prefix('`')
                .and_then(|tag| tag.strip_suffix('`'))
            else {
                continue;
            };
            let Some(value) = entries(raw)
                .into_iter()
                .find(|entry| entry.closed && &raw[entry.key.clone()] == "json")
                .and_then(|entry| entry.value)
            else {
                continue;
            };
            if let (Some(name), Some(value)) =
                (field_name(sibling, source), raw[value].split(',').next())
            {
                for (index, candidate) in field_names(name).iter().enumerate() {
                    scores[index] += usize::from(candidate == value);
                }
            }
        }
    }
    (0..scores.len())
        .max_by_key(|&index| (scores[index], std::cmp::Reverse(index)))
        .unwrap_or(0)
}

fn ordered_names(name: &str, preferred: usize) -> Vec<String> {
    let mut variants = field_names(name);
    variants[..=preferred].rotate_right(1);
    let mut names = Vec::with_capacity(variants.len());
    for candidate in variants {
        if !names.contains(&candidate) {
            names.push(candidate);
        }
    }
    names
}

fn field_names(name: &str) -> [String; 4] {
    let mut parts = Vec::new();
    // Keep an initialism together, but split its last capital from the next word (HTTPServer).
    for chunk in name.split('_').filter(|chunk| !chunk.is_empty()) {
        let mut start = 0;
        let mut previous = None::<char>;
        let mut chars = chunk.char_indices().peekable();
        while let Some((index, ch)) = chars.next() {
            if ch.is_uppercase()
                && previous.is_some_and(|p| {
                    p.is_lowercase()
                        || p.is_numeric()
                        || chars.peek().is_some_and(|(_, next)| next.is_lowercase())
                })
            {
                parts.push(chunk[start..index].to_lowercase());
                start = index;
            }
            previous = Some(ch);
        }
        parts.push(chunk[start..].to_lowercase());
    }
    let mut camel = String::new();
    for part in parts.iter().skip(1) {
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            camel.extend(first.to_uppercase());
            camel.push_str(chars.as_str());
        }
    }
    let lower_camel = format!("{}{camel}", parts.first().map_or("", String::as_str));
    [
        lower_camel,
        parts.join("_"),
        name.to_owned(),
        parts.join("-"),
    ]
}
