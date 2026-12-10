use super::{ALL, Download, Language, MANAGED};
use crate::infrastructure::language_server::managed::InstallContext;
use anyhow::{Context, Result};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

pub(in crate::infrastructure::language_server) fn get(family: &str) -> Result<&'static Language> {
    ALL.iter()
        .find(|language| language.family == family)
        .with_context(|| format!("不支持的语言服务：{family}"))
}

pub(in crate::infrastructure::language_server) fn managed()
-> impl Iterator<Item = &'static Language> {
    MANAGED.iter()
}

pub(in crate::infrastructure::language_server) fn configuration(section: &str) -> Value {
    if section.is_empty() {
        return settings();
    }
    ALL.iter()
        .find(|language| language.sections.contains(&section))
        .map(|language| (language.configuration)(section))
        .unwrap_or(Value::Null)
}

pub(in crate::infrastructure::language_server) fn initialization_options(
    family: &str,
    root: &Path,
) -> Value {
    get(family)
        .map(|language| (language.initialization_options)(root))
        .unwrap_or_else(|_| json!({}))
}

pub(in crate::infrastructure::language_server) fn settings() -> Value {
    let mut settings = serde_json::Map::new();
    for language in ALL {
        for section in language.sections {
            // Rust settings are supplied as initialization options; nested sections
            // are served only in response to workspace/configuration requests.
            if *section != "rust-analyzer" && !section.contains('.') {
                settings.insert((*section).into(), (language.configuration)(section));
            }
        }
    }
    Value::Object(settings)
}

fn download(server: &str) -> Result<&'static Download> {
    managed()
        .find(|language| language.key == server)
        .and_then(|language| language.download.as_ref())
        .with_context(|| format!("未知服务器：{server}"))
}

pub(in crate::infrastructure::language_server) fn latest_release(
    server: &str,
    context: &InstallContext,
) -> Result<String> {
    (download(server)?.latest)(context)
}

pub(in crate::infrastructure::language_server) fn download_release(
    server: &str,
    stage: &Path,
    version: &str,
    context: &InstallContext,
) -> Result<(String, PathBuf)> {
    (download(server)?.release)(stage, version, context)
}

pub(in crate::infrastructure::language_server) fn has_completion_supplement(family: &str) -> bool {
    get(family).ok().is_some_and(|language| {
        language
            .completion
            .as_ref()
            .is_some_and(|support| support.supplement.is_some())
    })
}

pub(in crate::infrastructure::language_server) fn should_auto_trigger_completion(
    family: &str,
    line_before: &str,
) -> bool {
    get(family).ok().is_some_and(|language| {
        language
            .completion
            .as_ref()
            .and_then(|support| support.auto_trigger)
            .is_some_and(|trigger| trigger(line_before))
    })
}

pub(in crate::infrastructure::language_server) fn supplement_completions(
    family: &str,
    text: &str,
    position: lsp_types::Position,
    language: &'static str,
    response: &mut lsp_types::CompletionResponse,
) {
    let Ok(spec) = get(family) else {
        return;
    };
    let Some(supplement) = spec
        .completion
        .as_ref()
        .and_then(|support| support.supplement)
    else {
        return;
    };
    let context = super::CompletionContext {
        text,
        position,
        language,
    };
    let items = match response {
        lsp_types::CompletionResponse::Array(items) => items,
        lsp_types::CompletionResponse::List(list) => &mut list.items,
    };
    let before = items.len();
    supplement(&context, items);
    let added = items.len().saturating_sub(before);
    if added > 0 {
        tracing::debug!(
            family,
            language,
            added,
            total = items.len(),
            "language server supplemental completions added"
        );
    }
}

impl Language {
    pub(in crate::infrastructure::language_server) fn supports_file(&self, path: &Path) -> bool {
        path.extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| {
                self.file_extensions
                    .iter()
                    .any(|supported| extension.eq_ignore_ascii_case(supported))
            })
    }
}
