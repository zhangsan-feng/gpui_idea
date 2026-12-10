use super::CompletionCandidate;
use crate::{data_context::DATA_CONTEXT, infrastructure::INFRASTRUCTURE};
use anyhow::Result;
use lsp_types::{CompletionResponse, CompletionTextEdit, Position, Range};
use ropey::{LineType, Rope};
use std::path::PathBuf;
use tokio::sync::watch;

pub(super) async fn complete(
    path: PathBuf,
    text: Rope,
    offset: usize,
    language: &'static str,
    cancelled: watch::Receiver<bool>,
) -> Result<Vec<CompletionCandidate>> {
    let snapshots = DATA_CONTEXT.documents.snapshots();
    let current = path.clone();
    let language = crate::domain::language_server::language_for_path(&path).unwrap_or(language);
    let (text, source, position, prefix, overlays) =
        tokio::task::spawn_blocking(move || -> Result<_> {
            anyhow::ensure!(
                offset <= text.len() && text.is_char_boundary(offset),
                "补全位置无效"
            );
            let line = text.byte_to_line_idx(offset, LineType::LF);
            let start = text.line_to_byte_idx(line, LineType::LF);
            let position = Position::new(
                line as u32,
                text.slice(start..offset)
                    .chars()
                    .map(char::len_utf16)
                    .sum::<usize>() as u32,
            );
            let prefix: String = text
                .chars_at(offset)
                .reversed()
                .take_while(|ch| ch.is_alphanumeric() || *ch == '_')
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            let overlays = snapshots
                .into_iter()
                .filter(|snapshot| {
                    snapshot.path != current
                        && snapshot.save_error.is_none()
                        && snapshot.path.is_file()
                        && crate::domain::language_server::language_for_path(&snapshot.path)
                            .and_then(crate::domain::language_server::family)
                            == crate::domain::language_server::family(language)
                })
                .map(|snapshot| (snapshot.path.clone(), snapshot.text.to_string()))
                .collect();
            let source = text.to_string();
            Ok((text, source, position, prefix, overlays))
        })
        .await??;
    let (response, resolver) = INFRASTRUCTURE
        .language_servers
        .completions(
            DATA_CONTEXT.project_root().to_owned(),
            path,
            source,
            position,
            language,
            overlays,
            cancelled,
        )
        .await?;
    // The editor consumes scalar columns; LSP negotiated UTF-16. Convert every
    // returned edit against the exact snapshot used for this request.
    tokio::task::spawn_blocking(move || {
        let mut items = match response {
            CompletionResponse::Array(items) => items,
            CompletionResponse::List(list) => list.items,
        };
        let received = items.len();
        let prefix_bytes = prefix.len();
        let prefix = prefix.to_lowercase();
        items.retain(|item| {
            if item.insert_text_format == Some(lsp_types::InsertTextFormat::SNIPPET) {
                let source = match &item.text_edit {
                    Some(CompletionTextEdit::Edit(edit)) => &edit.new_text,
                    Some(CompletionTextEdit::InsertAndReplace(edit)) => &edit.new_text,
                    None => item.insert_text.as_ref().unwrap_or(&item.label),
                };
                let Some(_) = super::snippet::parse(source) else {
                    return false;
                };
            }
            let candidate = item
                .filter_text
                .as_deref()
                .unwrap_or(&item.label)
                .to_lowercase();
            let mut chars = candidate.chars();
            prefix
                .chars()
                .all(|ch| chars.by_ref().any(|next| next == ch))
        });
        items.sort_by(|a, b| {
            let rank = |item: &lsp_types::CompletionItem| {
                !item
                    .filter_text
                    .as_deref()
                    .unwrap_or(&item.label)
                    .to_lowercase()
                    .starts_with(&prefix)
            };
            (
                rank(a),
                a.sort_text.as_deref().unwrap_or(&a.label),
                &a.label,
            )
                .cmp(&(
                    rank(b),
                    b.sort_text.as_deref().unwrap_or(&b.label),
                    &b.label,
                ))
        });
        items.truncate(100);
        let items: Vec<_> = items
            .into_iter()
            .filter_map(|mut item| {
                // Resolve with the original server item before editor column conversion.
                let resolution = resolver
                    .as_ref()
                    .filter(|_| {
                        item.data.is_some()
                            && item
                                .additional_text_edits
                                .as_ref()
                                .is_none_or(Vec::is_empty)
                    })
                    .map(|resolver| (resolver.clone(), item.clone()));
                if let Some(edits) = &mut item.additional_text_edits
                    && !edits
                        .iter_mut()
                        .all(|edit| convert_range(&text, &mut edit.range))
                {
                    return None;
                }
                let valid = match &mut item.text_edit {
                    Some(CompletionTextEdit::Edit(edit)) => convert_range(&text, &mut edit.range),
                    Some(CompletionTextEdit::InsertAndReplace(edit)) => {
                        convert_range(&text, &mut edit.insert)
                            && convert_range(&text, &mut edit.replace)
                    }
                    None => {
                        let start = offset - prefix_bytes;
                        let scalar = |byte| {
                            let line = text.byte_to_line_idx(byte, LineType::LF);
                            let start = text.line_to_byte_idx(line, LineType::LF);
                            Position::new(
                                line as u32,
                                text.slice(start..byte).chars().count() as u32,
                            )
                        };
                        item.text_edit = Some(CompletionTextEdit::Edit(lsp_types::TextEdit {
                            range: Range::new(scalar(start), scalar(offset)),
                            new_text: item
                                .insert_text
                                .clone()
                                .unwrap_or_else(|| item.label.clone()),
                        }));
                        true
                    }
                };
                valid.then_some(CompletionCandidate { item, resolution })
            })
            .collect();
        tracing::debug!(
            language,
            received,
            count = items.len(),
            auto_imports = items
                .iter()
                .filter(|item| item
                    .item
                    .additional_text_edits
                    .as_ref()
                    .is_some_and(|edits| !edits.is_empty()))
                .count(),
            "semantic code completions collected"
        );
        Ok(items)
    })
    .await?
}

impl CompletionCandidate {
    pub(crate) async fn resolve(
        mut self,
        text: Rope,
        cancelled: watch::Receiver<bool>,
    ) -> Result<lsp_types::CompletionItem> {
        if let Some((resolver, original)) = self.resolution.take() {
            let mut resolved = resolver.resolve(original, cancelled).await?;
            if let Some(edits) = &mut resolved.additional_text_edits {
                anyhow::ensure!(
                    edits
                        .iter_mut()
                        .all(|edit| convert_range(&text, &mut edit.range)),
                    "语言服务返回了无效的补全编辑范围"
                );
            }
            self.item.additional_text_edits = resolved.additional_text_edits;
            if resolved.documentation.is_some() {
                self.item.documentation = resolved.documentation;
            }
        }
        Ok(self.item)
    }
}

fn convert_range(text: &Rope, range: &mut Range) -> bool {
    for position in [&mut range.start, &mut range.end] {
        let line = position.line as usize;
        if line > text.byte_to_line_idx(text.len(), LineType::LF) {
            return false;
        }
        let start = text.line_to_byte_idx(line, LineType::LF);
        let mut units = 0;
        let mut scalars = 0;
        for ch in text.chars_at(start).take_while(|ch| *ch != '\n') {
            if units + ch.len_utf16() > position.character as usize {
                break;
            }
            units += ch.len_utf16();
            scalars += 1;
        }
        if units != position.character as usize {
            return false;
        }
        *position = Position::new(line as u32, scalars);
    }
    range.start <= range.end
}
