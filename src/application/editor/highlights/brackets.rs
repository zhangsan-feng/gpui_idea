use anyhow::Result;
use gpui_kit::component::highlighter::LanguageRegistry;
use ropey::Rope;
use std::{
    ops::Range,
    path::{Path, PathBuf},
};
use tokio::sync::watch;
use tree_sitter::Parser;

const MAX_TREE_SITTER_BYTES: usize = 512 * 1024;

#[derive(Clone, Copy)]
struct Bracket {
    open: u8,
    close: u8,
    is_open: bool,
}

fn cancelled(cancel: &watch::Receiver<bool>) -> bool {
    *cancel.borrow() || cancel.has_changed().is_err()
}

fn bracket_info(byte: u8) -> Option<Bracket> {
    match byte {
        b'{' => Some(Bracket {
            open: b'{',
            close: b'}',
            is_open: true,
        }),
        b'}' => Some(Bracket {
            open: b'{',
            close: b'}',
            is_open: false,
        }),
        b'(' => Some(Bracket {
            open: b'(',
            close: b')',
            is_open: true,
        }),
        b')' => Some(Bracket {
            open: b'(',
            close: b')',
            is_open: false,
        }),
        b'[' => Some(Bracket {
            open: b'[',
            close: b']',
            is_open: true,
        }),
        b']' => Some(Bracket {
            open: b'[',
            close: b']',
            is_open: false,
        }),
        _ => None,
    }
}

fn is_bracket_char(ch: char) -> bool {
    matches!(ch, '{' | '}' | '(' | ')' | '[' | ']')
}

fn clamp_visible(text: &Rope, visible: &Range<usize>) -> Option<Range<usize>> {
    if visible.start >= visible.end
        || visible.end > text.len()
        || !text.is_char_boundary(visible.start)
        || !text.is_char_boundary(visible.end)
    {
        return None;
    }
    Some(visible.clone())
}

fn filter_in_visible(candidates: [Option<usize>; 2], visible: &Range<usize>) -> [Option<usize>; 2] {
    let first = candidates[0].filter(|pos| visible.contains(pos));
    let second = candidates[1].filter(|pos| visible.contains(pos));
    match (first, second) {
        (Some(a), b) => [Some(a), b],
        (None, Some(b)) => [Some(b), None],
        (None, None) => [None, None],
    }
}

fn candidate_offsets(
    text: &Rope,
    selection: &Range<usize>,
    cursor: usize,
    visible: &Range<usize>,
) -> [Option<usize>; 2] {
    if clamp_visible(text, visible).is_none()
        || selection.start > text.len()
        || selection.end > text.len()
        || cursor > text.len()
        || !text.is_char_boundary(selection.start)
        || !text.is_char_boundary(selection.end)
        || !text.is_char_boundary(cursor)
    {
        return [None, None];
    }
    let candidates = if !selection.is_empty() {
        if selection.end - selection.start == 1
            && text
                .chars_at(selection.start)
                .next()
                .is_some_and(is_bracket_char)
        {
            [Some(selection.start), None]
        } else {
            [None, None]
        }
    } else {
        let before = text
            .chars_at(cursor)
            .reversed()
            .next()
            .filter(|&ch| is_bracket_char(ch))
            .map(|ch| (cursor - ch.len_utf8(), ch));
        let at = text
            .chars_at(cursor)
            .next()
            .filter(|&ch| is_bracket_char(ch))
            .map(|ch| (cursor, ch));
        match (before, at) {
            (Some((b_pos, _)), Some((a_pos, _))) => [Some(b_pos), Some(a_pos)],
            (Some((pos, _)), None) | (None, Some((pos, _))) => [Some(pos), None],
            (None, None) => [None, None],
        }
    };
    filter_in_visible(candidates, visible)
}

pub(super) fn has_candidate(
    text: &Rope,
    selection: &Range<usize>,
    cursor: usize,
    visible: &Range<usize>,
) -> bool {
    candidate_offsets(text, selection, cursor, visible)[0].is_some()
}

fn grammar_for_path(path: &Path) -> Option<&'static str> {
    if path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case("CMakeLists.txt"))
    {
        return Some("cmake");
    }
    match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "c" | "h" => Some("c"),
        "cpp" | "cc" | "cxx" | "c++" | "hpp" | "hh" | "hxx" | "ipp" | "tpp" | "ixx" => Some("cpp"),
        "cmake" => Some("cmake"),
        "rs" => Some("rust"),
        "py" | "pyw" | "pyi" => Some("python"),
        "php" | "phtml" | "php3" | "php4" | "php5" | "php7" | "php8" | "phps" => Some("php"),
        "go" => Some("go"),
        "java" => Some("java"),
        "js" | "mjs" | "cjs" | "jsx" => Some("javascript"),
        "ts" | "mts" | "cts" => Some("typescript"),
        "tsx" => Some("tsx"),
        "toml" => Some("toml"),
        "yaml" | "yml" => Some("yaml"),
        "md" | "markdown" | "mdown" | "mkd" => Some("markdown"),
        "html" | "htm" => Some("html"),
        "css" => Some("css"),
        "json" => Some("json"),
        _ => None,
    }
}

fn is_comment_kind(kind: &str) -> bool {
    kind.contains("comment")
}

fn is_atomic_non_code_kind(kind: &str) -> bool {
    matches!(
        kind,
        "char_literal"
            | "character_literal"
            | "rune_literal"
            | "raw_string_literal"
            | "regex"
            | "regex_pattern"
            | "escape_sequence"
            | "string_content"
            | "string_fragment"
            | "interpreted_string_literal_content"
            | "encapsed_string_content"
            | "heredoc_body"
            | "nowdoc_body"
            | "double_quote_scalar"
            | "single_quote_scalar"
            | "string_value"
    )
}

fn is_non_code_leaf_kind(kind: &str) -> bool {
    if matches!(kind, "string_start" | "string_end") {
        return false;
    }
    kind.contains("string")
        || kind.contains("char")
        || kind.contains("rune")
        || kind.contains("regex")
        || kind.contains("escape")
}

fn collect_non_code_ranges(
    path: &Path,
    source: &str,
    cancel: &watch::Receiver<bool>,
) -> Vec<Range<usize>> {
    if source.len() > MAX_TREE_SITTER_BYTES || cancelled(cancel) {
        return Vec::new();
    }
    let Some(grammar_name) = grammar_for_path(path) else {
        return Vec::new();
    };
    let Some(grammar) = LanguageRegistry::singleton()
        .language(grammar_name)
        .and_then(|config| config.language)
    else {
        return Vec::new();
    };
    let mut parser = Parser::new();
    if parser.set_language(&grammar).is_err() {
        return Vec::new();
    }
    let Some(tree) = parser.parse(source, None) else {
        return Vec::new();
    };
    let mut ranges: Vec<Range<usize>> = Vec::new();
    let mut cursor = tree.walk();
    let mut visited = 0usize;
    loop {
        visited += 1;
        if visited % 2048 == 0 && cancelled(cancel) {
            return Vec::new();
        }
        let node = cursor.node();
        let kind = node.kind();
        let range = node.byte_range();
        let skip_children = if is_comment_kind(kind) || is_atomic_non_code_kind(kind) {
            push_merged(&mut ranges, range);
            true
        } else if node.child_count() == 0 && node.is_named() && is_non_code_leaf_kind(kind) {
            push_merged(&mut ranges, range);
            true
        } else {
            false
        };
        if !skip_children && cursor.goto_first_child() {
            continue;
        }
        loop {
            if cursor.goto_next_sibling() {
                break;
            }
            if !cursor.goto_parent() {
                return ranges;
            }
        }
    }
}

fn push_merged(ranges: &mut Vec<Range<usize>>, range: Range<usize>) {
    if range.is_empty() {
        return;
    }
    if let Some(last) = ranges.last_mut()
        && range.start <= last.end
    {
        last.end = last.end.max(range.end);
        return;
    }
    ranges.push(range);
}

fn scan_match(
    bytes: &[u8],
    pos: usize,
    bounds: Range<usize>,
    ignored: &[Range<usize>],
    cancel: &watch::Receiver<bool>,
) -> Option<[Range<usize>; 2]> {
    let bracket = bracket_info(*bytes.get(pos)?)?;
    if bracket.is_open {
        let mut depth = 1usize;
        let mut i = pos + 1;
        let mut skip_idx = ignored.partition_point(|range| range.end <= i);
        while i < bounds.end {
            if i % 4096 == 0 && cancelled(cancel) {
                return None;
            }
            while skip_idx < ignored.len() && ignored[skip_idx].end <= i {
                skip_idx += 1;
            }
            if let Some(skip) = ignored.get(skip_idx)
                && i >= skip.start
                && i < skip.end
            {
                i = skip.end;
                skip_idx += 1;
                continue;
            }
            let byte = bytes[i];
            if byte == bracket.open {
                depth += 1;
            } else if byte == bracket.close {
                depth -= 1;
                if depth == 0 {
                    return Some([pos..pos + 1, i..i + 1]);
                }
            }
            i += 1;
        }
    } else {
        let mut depth = 1usize;
        let mut i = pos;
        let mut skip_idx = ignored.partition_point(|range| range.start < pos);
        while i > bounds.start {
            i -= 1;
            if i % 4096 == 0 && cancelled(cancel) {
                return None;
            }
            while skip_idx > 0 && ignored[skip_idx - 1].start > i {
                skip_idx -= 1;
            }
            if skip_idx > 0 {
                let skip = &ignored[skip_idx - 1];
                if i >= skip.start && i < skip.end {
                    i = skip.start;
                    skip_idx -= 1;
                    continue;
                }
            }
            let byte = bytes[i];
            if byte == bracket.close {
                depth += 1;
            } else if byte == bracket.open {
                depth -= 1;
                if depth == 0 {
                    return Some([i..i + 1, pos..pos + 1]);
                }
            }
        }
    }
    None
}

fn match_at(
    bytes: &[u8],
    pos: usize,
    ignored: &[Range<usize>],
    cancel: &watch::Receiver<bool>,
) -> Option<[Range<usize>; 2]> {
    let idx = ignored.partition_point(|range| range.end <= pos);
    if let Some(span) = ignored.get(idx).filter(|range| range.start <= pos) {
        return scan_match(bytes, pos, span.clone(), &[], cancel);
    }
    scan_match(bytes, pos, 0..bytes.len(), ignored, cancel)
}

pub(super) async fn resolve(
    path: PathBuf,
    text: Rope,
    selection: Range<usize>,
    cursor: usize,
    visible: Range<usize>,
    cancel: watch::Receiver<bool>,
) -> Result<Option<[Range<usize>; 2]>> {
    if cancelled(&cancel) {
        return Ok(None);
    }
    let Some(visible) = clamp_visible(&text, &visible) else {
        return Ok(None);
    };
    let candidates = candidate_offsets(&text, &selection, cursor, &visible);
    if candidates[0].is_none() {
        return Ok(None);
    }
    Ok(tokio::task::spawn_blocking(move || {
        if cancelled(&cancel) {
            return None;
        }
        let base = visible.start;
        let source = text.slice(visible).to_string();
        let ignored = collect_non_code_ranges(&path, &source, &cancel);
        if cancelled(&cancel) {
            return None;
        }
        let bytes = source.as_bytes();
        for pos in candidates.into_iter().flatten() {
            let local_pos = pos - base;
            if let Some([open, close]) = match_at(bytes, local_pos, &ignored, &cancel) {
                return Some([
                    base + open.start..base + open.end,
                    base + close.start..base + close.end,
                ]);
            }
        }
        None
    })
    .await?)
}
