use super::{DocumentService, OpenedDocument};
use crate::application::APPLICATION;
use crate::domain::document::TextEncoding;
use crate::{data_context::DATA_CONTEXT, infrastructure::INFRASTRUCTURE};

use anyhow::{Result, bail};
use std::{
    path::{Component, Path, PathBuf},
    sync::Arc,
};

impl DocumentService {
    pub(super) async fn save_dirty_core(&self) -> Result<()> {
        loop {
            if DATA_CONTEXT.documents.autosave_paused() {
                return Ok(());
            }
            for document in DATA_CONTEXT.documents.dirty_documents() {
                if document.saving || document.save_error.is_some() {
                    continue;
                }
                if let Err(error) = self.save_core(document.path.clone(), true).await {
                    tracing::error!(path = %document.path.display(), %error, "automatic document save failed");
                }
            }
            if DATA_CONTEXT.documents.autosave_paused()
                || !DATA_CONTEXT
                    .documents
                    .dirty_documents()
                    .iter()
                    .any(|doc| doc.save_error.is_none())
            {
                return Ok(());
            }
            // A slow save can finish after the next edit's timer fired; retry new revisions.
            INFRASTRUCTURE
                .timer
                .delay("document-autosave-retry", std::time::Duration::from_secs(3))
                .await?;
        }
    }

    pub(super) fn release_clean_core(&self, path: &Path) -> bool {
        let released = DATA_CONTEXT.documents.release_clean(path);
        if released {
            crate::event_bus::EVENT_BUS
                .lsp_event
                .close_document(path.to_owned());
        }
        released
    }

    pub(super) fn edit_core(&self, path: &Path, text: ropey::Rope, changed: bool) -> Result<()> {
        DATA_CONTEXT.documents.edit(path, text, changed)
    }

    pub(super) fn attach_editor_buffer_core(
        &self,
        path: &Path,
        text: ropey::Rope,
        revision: u64,
    ) -> Result<()> {
        DATA_CONTEXT.documents.attach_buffer(path, text, revision)
    }

    pub(super) fn resolve(&self, relative: &Path) -> Result<PathBuf> {
        if relative.as_os_str().is_empty()
            || relative
                .components()
                .any(|part| !matches!(part, Component::Normal(_)))
        {
            bail!("无效的项目文件路径");
        }
        Ok(DATA_CONTEXT.require_project_root()?.join(relative))
    }
    pub(super) async fn open_core(&self, relative: PathBuf) -> Result<OpenedDocument> {
        let path = self.resolve(&relative)?;
        let opened = self
            .open_at_root(DATA_CONTEXT.project_root().to_owned(), path)
            .await?;
        APPLICATION.project.schedule_file_run_refresh();
        Ok(opened)
    }
    pub(super) async fn open_external_core(&self, path: PathBuf) -> Result<OpenedDocument> {
        let root = Self::external_root(&path)?;
        tracing::info!(file = %path.display(), "standalone file open requested");
        self.open_at_root(root, path).await
    }
    fn external_root(path: &Path) -> Result<PathBuf> {
        if !path.is_absolute()
            || path
                .components()
                .any(|part| matches!(part, Component::ParentDir))
        {
            bail!("拖入的文件必须具有有效的绝对路径");
        }
        let root = path
            .parent()
            .ok_or_else(|| anyhow::anyhow!("文件没有父目录"))?
            .to_owned();
        Ok(root)
    }
    async fn open_at_root(&self, root: PathBuf, path: PathBuf) -> Result<OpenedDocument> {
        if let Some(snapshot) = DATA_CONTEXT.documents.snapshot(&path) {
            let buffer = snapshot.text.clone();
            let initial_text = tokio::task::spawn_blocking(move || buffer.to_string()).await?;
            crate::event_bus::EVENT_BUS
                .lsp_event
                .open_document(snapshot.clone());
            return Ok(OpenedDocument {
                snapshot,
                initial_text,
            });
        }
        let loaded = INFRASTRUCTURE.filesystem.read_document(root, path).await?;
        let snapshot = DATA_CONTEXT.documents.insert(loaded.document);
        crate::event_bus::EVENT_BUS
            .lsp_event
            .open_document(snapshot.clone());
        Ok(OpenedDocument {
            snapshot,
            initial_text: loaded.initial_text,
        })
    }
    pub(super) async fn reopen_core(
        &self,
        file: PathBuf,
        codec: &'static encoding_rs::Encoding,
    ) -> Result<OpenedDocument> {
        let (path, root) = if file.is_absolute() {
            let root = Self::external_root(&file)?;
            (file, root)
        } else {
            (self.resolve(&file)?, DATA_CONTEXT.require_project_root()?.to_owned())
        };
        let _refresh = APPLICATION.file_watch.lock_refresh().await;
        let expected = DATA_CONTEXT.documents.snapshot(&path);
        if expected.as_ref().is_some_and(|doc| doc.dirty() || doc.saving) {
            bail!("请先保存修改，再以其他编码重新打开");
        }
        let root = expected.as_ref().map_or(root, |doc| doc.scope_root.clone());
        let loaded = INFRASTRUCTURE
            .filesystem
            .read_document_with_encoding(root, path, Some(codec))
            .await?;
        let snapshot = DATA_CONTEXT
            .documents
            .replace_for_encoding(expected.as_ref(), loaded.document)?;
        let lsp = &crate::event_bus::EVENT_BUS.lsp_event;
        if expected.is_some() {
            lsp.change_document(snapshot.path.clone(), snapshot.text.clone());
        } else {
            lsp.open_document(snapshot.clone());
        }
        Ok(OpenedDocument {
            snapshot,
            initial_text: loaded.initial_text,
        })
    }
    pub(super) async fn save_core(&self, path: PathBuf, automatic: bool) -> Result<()> {
        self.save_with_encoding_core(path, automatic, None).await
    }
    pub(super) async fn save_with_encoding_core(
        &self,
        path: PathBuf,
        automatic: bool,
        encoding: Option<TextEncoding>,
    ) -> Result<()> {
        let current = DATA_CONTEXT
            .documents
            .snapshot(&path)
            .ok_or_else(|| anyhow::anyhow!("文件尚未打开"))?;
        let should_save = |doc: &crate::domain::document::DocumentDataContextSnapshot| {
            doc.dirty() || encoding.is_some_and(|target| target != doc.format.encoding)
        };
        if !should_save(&current) {
            tracing::debug!(file = %path.display(), "document save skipped: content unchanged");
            return Ok(());
        }
        let formatted = if encoding.is_none() {
            self.format_before_save(&path, automatic).await
        } else {
            None
        };
        let _refresh = APPLICATION.file_watch.lock_refresh().await;
        let current = DATA_CONTEXT
            .documents
            .snapshot(&path)
            .ok_or_else(|| anyhow::anyhow!("文件尚未打开"))?;
        if !should_save(&current) {
            return Ok(());
        }
        let relative = path.strip_prefix(&current.scope_root)?.to_owned();
        let change = INFRASTRUCTURE
            .filesystem
            .begin_gui_file_change(current.scope_root.clone(), vec![relative])
            .await?;
        let Some(snapshot) = DATA_CONTEXT
            .documents
            .begin_save(&path, automatic, formatted, encoding)?
        else {
            change.finish(Ok(()))?;
            return Ok(());
        };
        let revision = snapshot.revision;
        let started = std::time::Instant::now();
        let mut elevated = false;
        let mut save_result = crate::event_bus::EVENT_BUS
            .timer_event
            .save_file(Arc::clone(&snapshot))
            .await;
        if let Err(error) = &save_result {
            if INFRASTRUCTURE.filesystem.can_elevate_save(&path, error) {
                tracing::info!(
                    file = %path.display(),
                    revision,
                    automatic,
                    "document save denied; retrying automatically with administrator privileges"
                );
                elevated = true;
                save_result = crate::event_bus::EVENT_BUS
                    .timer_event
                    .save_file_elevated(Arc::clone(&snapshot))
                    .await;
            }
        }
        let result = change.finish(save_result);
        let error = result.as_ref().err().map(|error| format!("{error:#}"));
        DATA_CONTEXT
            .documents
            .finish_save(&snapshot, result)?;
        tracing::info!(file = %path.display(), encoding = snapshot.format.encoding.label(), revision, elevated, elapsed_ms = started.elapsed().as_millis(), success = error.is_none(), "document save completed");
        if let Some(error) = error {
            bail!(error);
        }
        crate::event_bus::EVENT_BUS
            .lsp_event
            .save_document(Arc::clone(&snapshot));
        // Local native events are excluded; update already loaded statistics here.
        if !DATA_CONTEXT.project.statistics().scanned_at.is_empty() {
            if let Err(error) = APPLICATION.project.statistics().await {
                tracing::warn!(%error, "document saved but project statistics refresh failed");
            }
        }
        Ok(())
    }
}
