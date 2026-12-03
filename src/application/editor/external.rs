use super::{LinkScope, core};
use anyhow::{Context, Result};
use ropey::Rope;
use std::ops::Range;

pub(crate) async fn web_link_at_offset(
    buffer: Rope,
    offset: usize,
    is_markdown: bool,
) -> Result<Option<String>> {
    tokio::task::spawn_blocking(move || {
        let target = core::web_link_at_offset(&buffer, offset, is_markdown);
        tracing::debug!(
            offset,
            found = target.is_some(),
            "Editor web link lookup completed"
        );
        target
    })
    .await
    .context("网页链接解析任务失败")
}

pub(crate) async fn web_link_spans(buffer: Rope, scope: LinkScope) -> Result<Vec<Range<usize>>> {
    tokio::task::spawn_blocking(move || core::web_link_spans(&buffer, scope))
        .await
        .context("网页链接范围解析任务失败")
}
