use anyhow::Result;
use ropey::Rope;
use std::{ops::Range, path::PathBuf};

pub(crate) async fn resolve(
    path: PathBuf,
    text: Rope,
    selection: Range<usize>,
    cursor: usize,
    cancelled: tokio::sync::watch::Receiver<bool>,
) -> Result<Vec<Range<usize>>> {
    super::core::resolve(path, text, selection, cursor, cancelled).await
}

pub(crate) fn has_bracket_candidate(
    text: &Rope,
    selection: &Range<usize>,
    cursor: usize,
    visible: &Range<usize>,
) -> bool {
    super::brackets::has_candidate(text, selection, cursor, visible)
}

pub(crate) async fn resolve_brackets(
    path: PathBuf,
    text: Rope,
    selection: Range<usize>,
    cursor: usize,
    visible: Range<usize>,
    cancelled: tokio::sync::watch::Receiver<bool>,
) -> Result<Option<[Range<usize>; 2]>> {
    super::brackets::resolve(path, text, selection, cursor, visible, cancelled).await
}
