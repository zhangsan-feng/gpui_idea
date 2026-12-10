use crate::infrastructure::INFRASTRUCTURE;
use anyhow::{Context as _, Result};
use ropey::{LineType, Rope};

pub(crate) fn should_auto_trigger(language: &'static str, text: &Rope, offset: usize) -> bool {
    if offset == 0 || offset > text.len() || !text.is_char_boundary(offset) {
        return false;
    }
    let Some(last) = text.chars_at(offset).reversed().next() else {
        return false;
    };
    if last.is_alphanumeric() || matches!(last, '_' | '.') {
        return true;
    }
    let line = text.byte_to_line_idx(offset, LineType::LF);
    let line_start = text.line_to_byte_idx(line, LineType::LF);
    let line_before = text.slice(line_start..offset).to_string();
    if INFRASTRUCTURE
        .language_servers
        .should_auto_trigger_completion(language, &line_before)
    {
        return true;
    }
    (language == "cpp" && (line_before.ends_with("::") || line_before.ends_with("->")))
        || (language == "c" && line_before.ends_with("->"))
}

pub(crate) fn prepare_insertion(
    item: lsp_types::CompletionItem,
    text: &Rope,
    cursor: usize,
) -> Option<(lsp_types::CompletionItem, Option<std::ops::Range<usize>>)> {
    super::insertion::prepare(item, text, cursor)
}

pub(crate) async fn complete(
    path: std::path::PathBuf,
    text: Rope,
    offset: usize,
    language: &'static str,
    cancelled: tokio::sync::watch::Receiver<bool>,
) -> Result<Vec<super::CompletionCandidate>> {
    if crate::domain::language_server::family(language).is_some() {
        let response =
            super::semantic::complete(path, text.clone(), offset, language, cancelled.clone())
                .await;
        match response {
            Ok(response) => return Ok(response),
            Err(error) => {
                if *cancelled.borrow() || cancelled.has_changed().is_err() {
                    return Err(error);
                }
                tracing::debug!(language, %error, "LSP completion unavailable; using document completions");
            }
        }
    }
    tokio::task::spawn_blocking(move || super::core::collect(&text, offset, language))
        .await
        .context("代码提示后台任务失败")
}
