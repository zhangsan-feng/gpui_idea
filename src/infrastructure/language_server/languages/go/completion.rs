use super::super::{CompletionContext, CompletionSupport, completion};
use lsp_types::{CompletionItem, CompletionItemKind};

pub(super) const SUPPORT: Option<CompletionSupport> = Some(CompletionSupport {
    supplement: Some(supplement),
    auto_trigger: Some(auto_trigger),
});

fn auto_trigger(line_before: &str) -> bool {
    if let Some((before_tag, tag)) = line_before.rsplit_once('`')
        && before_tag.bytes().filter(|&byte| byte == b'`').count() % 2 == 0
    {
        return tag.is_empty() || tag.ends_with(['"', ',', ':', ' ', '-', '_']);
    }
    if let Some(before_quote) = line_before.strip_suffix('"') {
        let earlier_quotes = before_quote.chars().filter(|ch| *ch == '"').count();
        return earlier_quotes % 2 == 0;
    }
    line_before.ends_with('/')
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BlockKind {
    Switch,
    Func,
    TypeBody,
    Other,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LastToken<'a> {
    None,
    Dot,
    ColonEq,
    Arrow,
    OtherOp,
    Symbol(char),
    Word(&'a str),
}

struct GoContext<'a> {
    block_stack: Vec<BlockKind>,
    paren_depth: usize,
    last_token: LastToken<'a>,
}

fn supplement(context: &CompletionContext<'_>, items: &mut Vec<CompletionItem>) {
    let Some(prefix) = completion::extract_prefix(context.text, context.position) else {
        return;
    };
    if prefix.text.is_empty() {
        return;
    }
    let wants_case = "case".starts_with(prefix.text);
    let wants_func = "func".starts_with(prefix.text);
    if !wants_case && !wants_func {
        return;
    }
    let Some(go_ctx) = scan_context(&context.text[..prefix.start_byte]) else {
        return;
    };
    if go_ctx.last_token == LastToken::Dot {
        return;
    }
    let line_before = completion::line_before(context.text, prefix.start_byte).trim();

    if wants_case
        && go_ctx.paren_depth == 0
        && go_ctx.block_stack.last() == Some(&BlockKind::Switch)
        && (line_before.is_empty() || line_before.ends_with('{'))
        && !completion::has_item(items, "case", CompletionItemKind::KEYWORD)
    {
        items.push(completion::keyword_item(
            "case",
            "关键字",
            "0",
            prefix.range,
        ));
    }

    if wants_func {
        if go_ctx.block_stack.is_empty()
            && go_ctx.paren_depth == 0
            && line_before.is_empty()
            && !items.iter().any(|item| item.label == "func () {}")
        {
            items.push(completion::snippet_item(
                "func () {}",
                "func",
                "函数声明",
                "0",
                prefix.range,
                "func $1() {\n\t$0\n}",
            ));
        } else if go_ctx.block_stack.contains(&BlockKind::Func)
            && go_ctx.block_stack.last() != Some(&BlockKind::TypeBody)
            && allows_func_literal(line_before, go_ctx.last_token)
            && !items.iter().any(|item| item.label.starts_with("func("))
        {
            let sort_text = if prefix.text.len() >= 2 { "0" } else { "00009" };
            items.push(completion::snippet_item(
                "func() {}",
                "func",
                "匿名函数",
                sort_text,
                prefix.range,
                "func() {\n\t$0\n}",
            ));
        }
    }
}

fn allows_func_literal(line_before: &str, last_token: LastToken<'_>) -> bool {
    line_before.is_empty()
        || matches!(
            last_token,
            LastToken::ColonEq
                | LastToken::Arrow
                | LastToken::Symbol('{' | ';' | '(' | ',' | ':' | '[' | '=')
                | LastToken::Word("go" | "defer" | "return" | "case")
        )
}

fn scan_context(source: &str) -> Option<GoContext<'_>> {
    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut block_stack = Vec::new();
    let mut pending: Vec<Option<BlockKind>> = vec![None];
    let mut last_token = LastToken::None;

    while i < len {
        match bytes[i] {
            b'/' if i + 1 < len && bytes[i + 1] == b'/' => {
                i += 2;
                let Some(end) = source[i..].find('\n') else {
                    return None;
                };
                i += end;
            }
            b'/' if i + 1 < len && bytes[i + 1] == b'*' => {
                i += 2;
                let Some(end) = source[i..].find("*/") else {
                    return None;
                };
                i += end + 2;
            }
            b'"' => {
                i += 1;
                let mut closed = false;
                while i < len {
                    match bytes[i] {
                        b'\\' => i = (i + 2).min(len),
                        b'"' => {
                            i += 1;
                            closed = true;
                            break;
                        }
                        b'\n' => {
                            i += 1;
                            closed = true;
                            break;
                        }
                        _ => i += 1,
                    }
                }
                if !closed {
                    return None;
                }
                last_token = LastToken::OtherOp;
            }
            b'`' => {
                i += 1;
                let Some(end) = source[i..].find('`') else {
                    return None;
                };
                i += end + 1;
                last_token = LastToken::OtherOp;
            }
            b'\'' => {
                i += 1;
                let mut closed = false;
                while i < len {
                    match bytes[i] {
                        b'\\' => i = (i + 2).min(len),
                        b'\'' => {
                            i += 1;
                            closed = true;
                            break;
                        }
                        b'\n' => {
                            i += 1;
                            closed = true;
                            break;
                        }
                        _ => i += 1,
                    }
                }
                if !closed {
                    return None;
                }
                last_token = LastToken::OtherOp;
            }
            b'\n' => {
                if pending.len() == 1
                    && matches!(pending[0], Some(BlockKind::Func | BlockKind::TypeBody))
                {
                    pending[0] = None;
                }
                i += 1;
            }
            b' ' | b'\t' | b'\r' => {
                i += 1;
            }
            b'(' | b'[' => {
                let ch = bytes[i] as char;
                pending.push(None);
                last_token = LastToken::Symbol(ch);
                i += 1;
            }
            b')' | b']' => {
                let ch = bytes[i] as char;
                if pending.len() > 1 {
                    pending.pop();
                }
                last_token = LastToken::Symbol(ch);
                i += 1;
            }
            b'{' => {
                let kind = pending
                    .last_mut()
                    .and_then(Option::take)
                    .unwrap_or(BlockKind::Other);
                block_stack.push(kind);
                last_token = LastToken::Symbol('{');
                i += 1;
            }
            b'}' => {
                block_stack.pop();
                if let Some(slot) = pending.last_mut() {
                    *slot = None;
                }
                last_token = LastToken::Symbol('}');
                i += 1;
            }
            b';' => {
                if let Some(slot) = pending.last_mut() {
                    if !matches!(*slot, Some(BlockKind::Switch | BlockKind::Other)) {
                        *slot = None;
                    }
                }
                last_token = LastToken::Symbol(';');
                i += 1;
            }
            b'.' => {
                last_token = LastToken::Dot;
                i += 1;
            }
            b':' if i + 1 < len && bytes[i + 1] == b'=' => {
                last_token = LastToken::ColonEq;
                i += 2;
            }
            b'<' if i + 1 < len && bytes[i + 1] == b'-' => {
                last_token = LastToken::Arrow;
                i += 2;
            }
            b'=' | b'!' | b'<' | b'>' if i + 1 < len && bytes[i + 1] == b'=' => {
                last_token = LastToken::OtherOp;
                i += 2;
            }
            b',' | b':' | b'=' => {
                last_token = LastToken::Symbol(bytes[i] as char);
                i += 1;
            }
            _ => {
                let ch = source[i..].chars().next()?;
                if ch.is_alphabetic() || ch == '_' {
                    let start = i;
                    i += ch.len_utf8();
                    while i < len {
                        let next = source[i..].chars().next()?;
                        if next.is_alphanumeric() || next == '_' {
                            i += next.len_utf8();
                        } else {
                            break;
                        }
                    }
                    let word = &source[start..i];
                    if last_token != LastToken::Dot {
                        if let Some(slot) = pending.last_mut() {
                            match word {
                                "switch" | "select" => *slot = Some(BlockKind::Switch),
                                "func" => *slot = Some(BlockKind::Func),
                                "struct" | "interface" => *slot = Some(BlockKind::TypeBody),
                                "if" | "for" | "else" => *slot = Some(BlockKind::Other),
                                _ => {}
                            }
                        }
                    }
                    last_token = LastToken::Word(word);
                } else {
                    last_token = LastToken::OtherOp;
                    i += ch.len_utf8();
                }
            }
        }
    }

    Some(GoContext {
        block_stack,
        paren_depth: pending.len().saturating_sub(1),
        last_token,
    })
}
