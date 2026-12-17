use super::{
    content_search::{MAX_FILE_BYTES, hash_file, searchable_text, text_matches, visit_text_files},
    read_file, write_file,
};
use crate::{
    domain::project::{ContentReplace, ContentReplaceOutcome},
    infrastructure::filesystem::directory_filter::DirectoryFilter,
};
use anyhow::{Context, Result, ensure};
use std::{ops::ControlFlow, path::Path};

const MAX_OUTPUT_BYTES: usize = 32 * 1024 * 1024;

pub(in crate::infrastructure::filesystem) fn replace_content(
    root: &Path,
    edit: ContentReplace,
    filter: &DirectoryFilter,
    can_write: impl Fn(&Path) -> bool,
) -> Result<ContentReplaceOutcome> {
    let mut outcome = ContentReplaceOutcome::default();
    if let Some(target) = &edit.target {
        let path = &target.location.path;
        let bytes = read_file(root, path, MAX_FILE_BYTES)?;
        ensure!(
            target.file_hash == hash_file(&bytes),
            "文件内容已变化，请根据最新搜索结果重试"
        );
        let text = searchable_text(&bytes).context("目标文件无法作为 UTF-8 文本替换")?;
        let offsets = std::iter::once(target.offset);
        outcome.replacements =
            replace_in_file(root, path, &bytes, text, &edit, offsets, &can_write)?;
        outcome.changed_paths.push(path.clone());
        return Ok(outcome);
    }
    outcome.truncated = visit_text_files(root, filter, None, |path, bytes, text| {
        let mut offsets = text_matches(text, &edit.query)
            .map(|(_, _, _, offset)| offset)
            .peekable();
        if offsets.peek().is_none() {
            return ControlFlow::Continue(());
        }
        match replace_in_file(root, path, bytes, text, &edit, offsets, &can_write) {
            Ok(count) => {
                outcome.replacements += count;
                outcome.changed_paths.push(path.to_owned());
            }
            Err(error) => {
                tracing::warn!(path = %path.display(), %error, "content replace skipped file");
                outcome.skipped += 1;
                outcome
                    .first_error
                    .get_or_insert_with(|| format!("{}：{error:#}", path.display()));
            }
        }
        ControlFlow::Continue(())
    })?;
    Ok(outcome)
}

fn replace_in_file(
    root: &Path,
    path: &Path,
    bytes: &[u8],
    text: &str,
    edit: &ContentReplace,
    offsets: impl Iterator<Item = usize>,
    can_write: &impl Fn(&Path) -> bool,
) -> Result<usize> {
    let bom_len = bytes.len() - text.len();
    let mut replaced = Vec::with_capacity(bytes.len());
    replaced.extend_from_slice(&bytes[..bom_len]);
    let mut count = 0;
    let mut cursor = 0;
    for offset in offsets {
        ensure!(
            text.get(offset..)
                .is_some_and(|tail| tail.starts_with(&edit.query)),
            "匹配位置已变化，请重新搜索"
        );
        let end = offset + edit.query.len();
        ensure!(
            replaced.len() + offset - cursor + edit.replacement.len() + text.len() - end
                <= MAX_OUTPUT_BYTES,
            "替换后的文件超过大小上限"
        );
        replaced.extend_from_slice(&text.as_bytes()[cursor..offset]);
        replaced.extend_from_slice(edit.replacement.as_bytes());
        cursor = end;
        count += 1;
    }
    replaced.extend_from_slice(&text.as_bytes()[cursor..]);
    ensure!(can_write(&root.join(path)), "文件有未保存的修改或正在保存");
    write_file(root, path, &replaced, bytes)?;
    tracing::debug!(path = %path.display(), count, "content replaced");
    Ok(count)
}
