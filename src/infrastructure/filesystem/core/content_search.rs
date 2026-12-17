use super::super::directory_filter::DirectoryFilter;
use crate::domain::project::{ContentMatch, ContentSearchDataContextSnapshot, ContentSearchHit};
use anyhow::{Context, Result};
use std::{
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io::Read,
    ops::ControlFlow,
    path::{Path, PathBuf},
    time::Instant,
};
use tokio::sync::watch;

pub(super) const MAX_FILE_BYTES: usize = 2 * 1024 * 1024;
const MAX_VISITED: usize = 100_000;
const MAX_MATCHES: usize = 100;

pub(in crate::infrastructure::filesystem) fn search_content(
    root: PathBuf,
    query: String,
    filter: &DirectoryFilter,
    cancel: &watch::Receiver<()>,
) -> Result<Option<ContentSearchDataContextSnapshot>> {
    if cancel.has_changed().is_err() {
        return Ok(None);
    }
    let mut snapshot = ContentSearchDataContextSnapshot::default();
    if query.is_empty() {
        return Ok(Some(snapshot));
    }
    snapshot.truncated = visit_text_files(&root, filter, Some(cancel), |path, bytes, text| {
        let mut matches = text_matches(text, &query).peekable();
        if matches.peek().is_none() {
            return ControlFlow::Continue(());
        }
        let file_hash = hash_file(bytes);
        for (line, preview, column, offset) in matches {
            let column = preview[..column].chars().count();
            snapshot.matches.push(ContentSearchHit {
                location: ContentMatch {
                    path: path.to_owned(),
                    line,
                    column: column as u32 + 1,
                    preview: preview
                        .chars()
                        .skip(column.saturating_sub(40))
                        .take(180)
                        .collect(),
                },
                offset,
                file_hash,
            });
            if snapshot.matches.len() == MAX_MATCHES {
                return ControlFlow::Break(());
            }
        }
        ControlFlow::Continue(())
    })?;
    if cancel.has_changed().is_err() {
        return Ok(None);
    }
    snapshot.matches.sort_by(|a, b| {
        a.location
            .path
            .cmp(&b.location.path)
            .then(a.offset.cmp(&b.offset))
    });
    Ok(Some(snapshot))
}

pub(super) fn hash_file(bytes: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    hasher.finish()
}

pub(super) fn searchable_text(bytes: &[u8]) -> Option<&str> {
    let text = std::str::from_utf8(bytes).ok()?;
    (!bytes.contains(&0)).then(|| text.strip_prefix('\u{feff}').unwrap_or(text))
}

pub(super) fn text_matches<'a>(
    text: &'a str,
    query: &'a str,
) -> impl Iterator<Item = (u32, &'a str, usize, usize)> {
    let mut offset = 0;
    text.split_inclusive('\n')
        .enumerate()
        .flat_map(move |(index, chunk)| {
            let start = offset;
            offset += chunk.len();
            let line = chunk
                .strip_suffix('\n')
                .map(|line| line.strip_suffix('\r').unwrap_or(line))
                .unwrap_or(chunk);
            line.match_indices(query)
                .map(move |(column, _)| (index as u32 + 1, line, column, start + column))
        })
}

pub(super) fn visit_text_files(
    root: &Path,
    filter: &DirectoryFilter,
    cancel: Option<&watch::Receiver<()>>,
    mut visit: impl FnMut(&Path, &[u8], &str) -> ControlFlow<()>,
) -> Result<bool> {
    let started = Instant::now();
    let root = root.canonicalize().context("项目目录不可访问")?;
    let app_paths = crate::infrastructure::paths::get();
    let app_directories = [app_paths.data.clone(), app_paths.tools.join("managed")]
        .map(|path| path.canonicalize().ok());
    let mut pending = vec![root.clone()];
    let mut visited = 0;
    let mut files_read = 0;
    let mut bytes = Vec::new();
    while let Some(directory) = pending.pop() {
        if cancel.is_some_and(|cancel| cancel.has_changed().is_err()) {
            return Ok(false);
        }
        let entries = match fs::read_dir(&directory) {
            Ok(entries) => entries,
            Err(error) => {
                tracing::warn!(path = %directory.display(), %error, "content search directory skipped");
                continue;
            }
        };
        for entry in entries {
            if cancel.is_some_and(|cancel| cancel.has_changed().is_err()) {
                return Ok(false);
            }
            if visited == MAX_VISITED {
                return Ok(true);
            }
            visited += 1;
            let Ok(entry) = entry else { continue };
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            if super::path::is_link(&metadata) {
                continue;
            }
            if metadata.is_dir() {
                let name = entry.file_name();
                if filter.matches_name(&name)
                    || matches!(
                        name.to_str(),
                        Some(
                            ".git"
                                | "target"
                                | "node_modules"
                                | "dist"
                                | "build"
                                | "artifacts"
                                | "logs"
                                | ".codex"
                                | ".agents"
                                | ".venv"
                                | "venv"
                                | "__pycache__"
                                | ".gpui-run"
                        )
                    )
                {
                    continue;
                }
                let path = entry.path();
                if !app_directories
                    .iter()
                    .flatten()
                    .any(|ignored| ignored == &path)
                {
                    pending.push(path);
                }
                continue;
            }
            if !metadata.is_file() || metadata.len() > MAX_FILE_BYTES as u64 {
                continue;
            }
            let path = entry.path();
            bytes.clear();
            files_read += 1;
            let result = fs::File::open(&path)
                .and_then(|file| file.take(MAX_FILE_BYTES as u64 + 1).read_to_end(&mut bytes));
            if result.is_err() || bytes.len() > MAX_FILE_BYTES {
                continue;
            }
            let Some(text) = searchable_text(&bytes) else {
                continue;
            };
            if visit(path.strip_prefix(&root)?, &bytes, text).is_break() {
                return Ok(true);
            }
        }
    }
    tracing::debug!(
        visited,
        files_read,
        elapsed_ms = started.elapsed().as_millis(),
        "content scan completed"
    );
    Ok(false)
}
