use super::{LoadedFile, core};
use crate::domain::document::DocumentDataContextSnapshot;
use anyhow::{Context, Result};
use std::{path::PathBuf, sync::Arc};

pub async fn read(
    root: PathBuf,
    path: PathBuf,
    encoding_override: Option<&'static encoding_rs::Encoding>,
) -> Result<LoadedFile> {
    tokio::task::spawn_blocking(move || core::read(&root, &path, encoding_override))
        .await
        .context("读取任务中止")?
}
pub async fn save(root: PathBuf, document: Arc<DocumentDataContextSnapshot>) -> Result<Arc<[u8]>> {
    tokio::task::spawn_blocking(move || core::save(&root, &document))
        .await
        .context("保存任务中止")?
}
pub async fn save_elevated(
    root: PathBuf,
    document: Arc<DocumentDataContextSnapshot>,
) -> Result<Arc<[u8]>> {
    tokio::task::spawn_blocking(move || core::save_elevated(&root, &document))
        .await
        .context("管理员保存任务中止")?
}
