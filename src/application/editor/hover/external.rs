use super::{HoverInfo, core};
use anyhow::Result;
use ropey::Rope;
use std::{ops::Range, path::PathBuf};
use tokio::sync::watch;

pub(crate) fn identifier_range_at(text: &Rope, offset: usize) -> Option<Range<usize>> {
    core::identifier_range_at(text, offset)
}

pub(crate) async fn resolve(
    path: PathBuf,
    text: Rope,
    offset: usize,
    cancel: watch::Receiver<bool>,
) -> Result<Option<HoverInfo>> {
    core::resolve(path, text, offset, cancel).await
}
