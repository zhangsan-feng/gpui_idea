use super::{DocumentService, OpenedDocument};
use anyhow::Result;
use ropey::Rope;
use std::path::{Path, PathBuf};
use std::sync::Arc;

impl DocumentService {
    pub(crate) async fn last_modified(
        &self,
        path: PathBuf,
    ) -> Result<Option<std::time::SystemTime>> {
        self.last_modified_core(path).await
    }

    pub(crate) async fn format(&self, path: PathBuf) -> Result<Option<(u64, String)>> {
        self.format_core(path).await
    }

    pub(crate) async fn reveal_location(&self, path: PathBuf) -> Result<()> {
        self.reveal_location_core(path).await
    }
    pub(crate) async fn open_image_preview(
        &self,
        path: PathBuf,
    ) -> Result<Arc<crate::domain::image_preview::ImagePreviewDataContextSnapshot>> {
        self.open_image_core(path).await
    }
    pub(crate) async fn refresh_image_preview(
        &self,
        snapshot: Arc<crate::domain::image_preview::ImagePreviewDataContextSnapshot>,
    ) {
        self.refresh_image_core(snapshot).await;
    }
    pub(crate) fn release_image_preview(&self, path: &Path) {
        crate::data_context::DATA_CONTEXT.images.release(path);
    }
    pub fn release_clean(&self, path: &Path) -> bool {
        self.release_clean_core(path)
    }
    pub async fn open(&self, relative: PathBuf) -> Result<OpenedDocument> {
        self.open_core(relative).await
    }
    pub async fn open_external(&self, path: PathBuf) -> Result<OpenedDocument> {
        self.open_external_core(path).await
    }
    pub(crate) async fn reopen_with_encoding(
        &self,
        file: PathBuf,
        codec: &'static encoding_rs::Encoding,
    ) -> Result<OpenedDocument> {
        self.reopen_core(file, codec).await
    }
    pub(crate) async fn save_with_encoding(
        &self,
        path: PathBuf,
        encoding: crate::domain::document::TextEncoding,
    ) -> Result<()> {
        self.save_with_encoding_core(path, false, Some(encoding)).await
    }
    pub async fn save(&self, path: PathBuf) -> Result<()> {
        self.save_core(path, false).await
    }
    pub(crate) async fn save_dirty(&self) -> Result<()> {
        self.save_dirty_core().await
    }
    pub(crate) fn pause_autosave(&self) {
        crate::data_context::DATA_CONTEXT
            .documents
            .set_autosave_paused(true);
    }
    pub(crate) fn resume_autosave(&self) {
        crate::data_context::DATA_CONTEXT
            .documents
            .set_autosave_paused(false);
    }
    pub fn edit(&self, path: &Path, text: Rope) -> Result<()> {
        self.edit_core(path, text, true)
    }
    pub fn attach_editor_buffer(&self, path: &Path, text: Rope, revision: u64) -> Result<()> {
        self.attach_editor_buffer_core(path, text, revision)
    }
}
