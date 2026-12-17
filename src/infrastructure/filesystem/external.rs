use super::{FileBlockEdit, FileMetadata, FileSystem, LineEdit, core};
use anyhow::{Context, Result};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

impl FileSystem {
    pub(crate) async fn create_temporary_file(&self, directory: PathBuf) -> Result<PathBuf> {
        core::run("create_temporary_file", directory.clone(), move || {
            core::create_temporary_file(&directory)
        })
        .await
    }

    pub(crate) async fn resolve_directory(
        &self,
        root: PathBuf,
        relative: PathBuf,
    ) -> Result<PathBuf> {
        core::run("resolve_directory", relative.clone(), move || {
            core::path::resolve_directory(&root, &relative)
        })
        .await
    }
    pub(crate) async fn validate_entry_batch(
        &self,
        root: PathBuf,
        sources: Vec<PathBuf>,
        target: Option<PathBuf>,
    ) -> Result<()> {
        core::run("validate_entry_batch", PathBuf::new(), move || {
            core::validate_entry_batch(&root, &sources, target.as_deref())
        })
        .await
    }
    pub(crate) async fn search_content(
        &self,
        root: PathBuf,
        query: String,
        cancel: tokio::sync::watch::Receiver<()>,
    ) -> Result<Option<crate::domain::project::ContentSearchDataContextSnapshot>> {
        let filter = self.directory_filter();
        core::run("content_search", PathBuf::new(), move || {
            core::search_content(root, query, &filter, &cancel)
        })
        .await
    }
    pub(crate) async fn replace_content(
        &self,
        root: PathBuf,
        edit: crate::domain::project::ContentReplace,
        can_write: impl Fn(&Path) -> bool + Send + 'static,
    ) -> Result<crate::domain::project::ContentReplaceOutcome> {
        let filter = self.directory_filter();
        core::run("content_replace", PathBuf::new(), move || {
            core::replace_content(&root, edit, &filter, can_write)
        })
        .await
    }
    pub(crate) async fn copy_destination(
        &self,
        root: PathBuf,
        source: PathBuf,
        directory: PathBuf,
    ) -> Result<PathBuf> {
        core::run("copy_destination", source.clone(), move || {
            core::copy_destination(&root, &source, &directory)
        })
        .await
    }

    pub(crate) async fn copy_entry(
        &self,
        root: PathBuf,
        source: PathBuf,
        destination: PathBuf,
    ) -> Result<PathBuf> {
        core::run("copy_entry", source.clone(), move || {
            core::copy_entry(&root, &source, &destination)
        })
        .await
    }
    pub(crate) async fn remove_entry(&self, root: PathBuf, relative: PathBuf) -> Result<()> {
        core::run("remove_entry", relative.clone(), move || {
            core::remove_entry(&root, &relative)
        })
        .await
    }
    pub(crate) async fn reveal_entry(&self, root: PathBuf, relative: PathBuf) -> Result<()> {
        core::run("reveal_entry", relative.clone(), move || {
            core::reveal_entry(&root, &relative)
        })
        .await
    }

    pub(crate) async fn ensure_directory(&self, directory: &Path) -> Result<()> {
        tokio::fs::create_dir_all(directory)
            .await
            .with_context(|| format!("无法创建目录 {}", directory.display()))
    }
    pub fn prepare_run_command(
        &self,
        command: &str,
        arguments: &str,
        prefix: &str,
        template: Option<&str>,
    ) -> Result<String> {
        core::prepare_run_command(command, arguments, prefix, template)
    }
    pub async fn search_files(&self, root: PathBuf, query: String) -> Result<Vec<PathBuf>> {
        core::run("file_search", PathBuf::new(), move || {
            core::search_files(root, query)
        })
        .await
    }
    pub async fn run_configuration(
        &self,
        root: PathBuf,
        file: Option<PathBuf>,
    ) -> Result<crate::domain::run::RunConfigurationDataContextSnapshot> {
        core::run(
            "run_configuration",
            file.clone().unwrap_or_default(),
            move || core::run_configuration(root, file),
        )
        .await
    }
    pub(crate) async fn file_run_configuration(
        &self,
        root: PathBuf,
        file: PathBuf,
    ) -> Result<crate::domain::run::RunConfigurationDataContextSnapshot> {
        core::run("file_run_configuration", file.clone(), move || {
            core::file_run_configuration(root, file)
        })
        .await
    }
    /// All offsets refer to the original file. Expected bytes protect the target blocks.
    pub async fn modify_blocks(
        &self,
        root: PathBuf,
        relative: PathBuf,
        edits: Vec<FileBlockEdit>,
    ) -> Result<()> {
        let count = edits.len();
        tracing::debug!(path = %relative.display(), count, "filesystem block changes requested");
        core::run("modify_blocks", relative.clone(), move || {
            core::modify_blocks(&root, &relative, edits)
        })
        .await
    }

    pub async fn metadata(&self, root: PathBuf, relative: PathBuf) -> Result<FileMetadata> {
        core::run("metadata", relative.clone(), move || {
            core::metadata(&root, &relative)
        })
        .await
    }
    pub async fn read_file(
        &self,
        root: PathBuf,
        relative: PathBuf,
        max_bytes: usize,
    ) -> Result<Vec<u8>> {
        core::run("read", relative.clone(), move || {
            core::read_file(&root, &relative, max_bytes)
        })
        .await
    }
    pub async fn create_file(
        &self,
        root: PathBuf,
        relative: PathBuf,
        contents: Vec<u8>,
    ) -> Result<()> {
        core::run("create_file", relative.clone(), move || {
            core::create_file(&root, &relative, &contents)
        })
        .await
    }
    pub async fn write_file(
        &self,
        root: PathBuf,
        relative: PathBuf,
        contents: Vec<u8>,
        expected: Vec<u8>,
    ) -> Result<()> {
        core::run("write_file", relative.clone(), move || {
            core::write_file(&root, &relative, &contents, &expected)
        })
        .await
    }

    /// Applies a batch against bytes previously read by the caller. All positions
    /// refer to the original file. Returns the bytes written as the next baseline.
    pub async fn modify_lines(
        &self,
        root: PathBuf,
        relative: PathBuf,
        expected: Vec<u8>,
        edits: Vec<LineEdit>,
    ) -> Result<Vec<u8>> {
        let count = edits.len();
        tracing::debug!(path = %relative.display(), count, "filesystem line changes requested");
        core::run("modify_lines", relative.clone(), move || {
            core::modify_lines(&root, &relative, &expected, edits)
        })
        .await
    }
    pub async fn create_directory(&self, root: PathBuf, relative: PathBuf) -> Result<()> {
        core::run("create_directory", relative.clone(), move || {
            core::create_directory(&root, &relative)
        })
        .await
    }
    pub async fn rename(&self, root: PathBuf, source: PathBuf, destination: PathBuf) -> Result<()> {
        tracing::debug!(source = %source.display(), destination = %destination.display(), "filesystem rename requested");
        core::run("rename", source.clone(), move || {
            core::rename(&root, &source, &destination)
        })
        .await
    }
    pub async fn remove_file(&self, root: PathBuf, relative: PathBuf) -> Result<()> {
        core::run("remove_file", relative.clone(), move || {
            core::remove_file(&root, &relative)
        })
        .await
    }
    pub async fn remove_directory(&self, root: PathBuf, relative: PathBuf) -> Result<()> {
        core::run("remove_directory", relative.clone(), move || {
            core::remove_directory(&root, &relative)
        })
        .await
    }
    pub async fn set_readonly(
        &self,
        root: PathBuf,
        relative: PathBuf,
        readonly: bool,
    ) -> Result<()> {
        core::run("set_readonly", relative.clone(), move || {
            core::set_readonly(&root, &relative, readonly)
        })
        .await
    }

    pub async fn list_directory(
        &self,
        root: PathBuf,
        relative: PathBuf,
    ) -> Result<Vec<crate::domain::project::ProjectEntry>> {
        super::directory::read(root, relative).await
    }
    pub async fn read_document(
        &self,
        root: PathBuf,
        path: PathBuf,
    ) -> Result<super::document::LoadedFile> {
        self.read_document_with_encoding(root, path, None).await
    }
    pub(crate) async fn read_document_with_encoding(
        &self,
        root: PathBuf,
        path: PathBuf,
        encoding_override: Option<&'static encoding_rs::Encoding>,
    ) -> Result<super::document::LoadedFile> {
        super::document::read(root, path, encoding_override).await
    }
    pub async fn save_document(
        &self,
        root: PathBuf,
        document: Arc<crate::domain::document::DocumentDataContextSnapshot>,
    ) -> Result<Arc<[u8]>> {
        super::document::save(root, document).await
    }
    pub async fn save_document_elevated(
        &self,
        root: PathBuf,
        document: Arc<crate::domain::document::DocumentDataContextSnapshot>,
    ) -> Result<Arc<[u8]>> {
        super::document::save_elevated(root, document).await
    }
    pub fn can_elevate_save(&self, path: &Path, error: &anyhow::Error) -> bool {
        super::document::can_elevate_save(path, error)
    }
}
