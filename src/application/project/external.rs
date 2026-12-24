use super::ProjectService;
use crate::{data_context::DATA_CONTEXT, domain::file_tree::FileTreeSource};
use anyhow::Result;
use std::path::{Path, PathBuf};

impl ProjectService {
    pub(crate) async fn git_create(
        &self,
        project_root: PathBuf,
        request: crate::domain::git::GitCreateRequest,
    ) -> Result<String> {
        self.git_create_core(project_root, request).await
    }
    pub(crate) async fn git_action(&self, action: crate::domain::git::GitAction) -> Result<String> {
        crate::data_context::DATA_CONTEXT.require_project_root()?;
        self.git_action_core(action).await
    }
    pub(crate) async fn git_diff(
        &self,
        key: String,
        path: PathBuf,
        staged: bool,
        commit: Option<String>,
    ) -> Result<()> {
        crate::data_context::DATA_CONTEXT.require_project_root()?;
        self.git_diff_core(key, path, staged, commit).await
    }
    pub(crate) async fn run_file(&self, file: PathBuf) -> Result<()> {
        crate::data_context::DATA_CONTEXT.require_project_root()?;
        self.run_file_core(file).await
    }
    pub(crate) async fn operate_entries(
        &self,
        sources: Vec<PathBuf>,
        target: Option<PathBuf>,
    ) -> Result<crate::domain::file_tree::FileTreeBatchOutcome> {
        crate::data_context::DATA_CONTEXT.require_project_root()?;
        self.operate_entries_core(sources, target).await
    }
    pub(crate) async fn search_content(
        &self,
        query: String,
        request: u64,
        cancel: tokio::sync::watch::Receiver<()>,
    ) -> Result<Option<crate::domain::project::ContentSearchDataContextSnapshot>> {
        crate::data_context::DATA_CONTEXT.require_project_root()?;
        self.search_content_core(query, request, cancel).await
    }
    pub(crate) async fn replace_content(
        &self,
        edit: crate::domain::project::ContentReplace,
    ) -> Result<crate::domain::project::ContentReplaceOutcome> {
        self.replace_content_core(edit).await
    }
    pub(crate) async fn file_tree_operation(
        &self,
        operation: crate::domain::file_tree::FileTreeOperation,
    ) -> Result<crate::domain::file_tree::FileTreeOutcome> {
        crate::data_context::DATA_CONTEXT.require_project_root()?;
        self.file_tree_operation_core(operation).await
    }
    pub async fn rerun_instance(&self, id: crate::domain::terminal::TerminalId) -> Result<()> {
        self.rerun_instance_core(id).await
    }
    pub fn select_run_configuration(&self, id: u64) -> Result<()> {
        self.select_run_configuration_core(id)
    }
    pub fn add_run_configuration(&self, duplicate: bool) -> Result<()> {
        crate::data_context::DATA_CONTEXT.require_project_root()?;
        self.add_run_configuration_core(duplicate)
    }
    pub fn delete_run_configuration(&self, id: u64) -> Result<()> {
        self.delete_run_configuration_core(id)
    }
    pub fn save_run_configuration(
        &self,
        edit: crate::domain::run::RunConfigurationEdit,
    ) -> Result<()> {
        crate::data_context::DATA_CONTEXT.require_project_root()?;
        self.save_run_configuration_core(edit)
    }
    pub fn select_run_instance(&self, id: crate::domain::terminal::TerminalId) -> Result<()> {
        self.select_run_instance_core(id)
    }
    pub async fn close_run_instance(&self, id: crate::domain::terminal::TerminalId) -> Result<()> {
        self.close_run_instance_core(id).await
    }
    pub async fn stop_run_instances(&self) -> Result<()> {
        self.stop_run_instances_core().await
    }
    pub async fn stop_run_configuration(&self, id: u64) -> Result<()> {
        self.stop_run_configuration_core(id).await
    }
    pub async fn initialize_run_configuration(&self) -> Result<()> {
        if !crate::data_context::DATA_CONTEXT.has_project() {
            return Ok(());
        }
        self.initialize_run_configuration_core().await
    }
    pub async fn refresh_run_configuration(&self, id: u64, file: Option<PathBuf>) -> Result<()> {
        crate::data_context::DATA_CONTEXT.require_project_root()?;
        self.run_configuration_core(file, Some(id)).await
    }
    pub fn select_run_profile(&self, name: &str) -> Result<()> {
        self.select_run_profile_core(name)
    }
    pub async fn execute_run(&self, action: crate::domain::run::RunAction) -> Result<()> {
        crate::data_context::DATA_CONTEXT.require_project_root()?;
        self.execute_run_core(action).await
    }
    pub async fn git_details(&self, hash: String) -> Result<()> {
        let _guard = self.git_operations.lock().await;
        crate::data_context::DATA_CONTEXT.require_project_root()?;
        self.git_details_core(hash).await
    }
    pub async fn statistics(&self) -> Result<()> {
        crate::data_context::DATA_CONTEXT.require_project_root()?;
        self.statistics_core().await
    }
    pub async fn git_status(&self) -> Result<()> {
        let _guard = self.git_operations.lock().await;
        crate::data_context::DATA_CONTEXT.require_project_root()?;
        self.git_status_core().await
    }
    pub async fn load_directory(&self, relative: PathBuf) -> Result<()> {
        crate::data_context::DATA_CONTEXT.require_project_root()?;
        self.load_core(relative).await
    }

    pub async fn refresh_directories(&self, directories: Vec<PathBuf>) -> Result<()> {
        crate::data_context::DATA_CONTEXT.require_project_root()?;
        self.refresh_directories_core(directories).await
    }

    pub(crate) fn file_tree_source(&self, path: &Path) -> Option<FileTreeSource> {
        FileTreeSource::PACKAGES
            .into_iter()
            .filter_map(|source| {
                DATA_CONTEXT
                    .file_tree(source)
                    .library_root_for_path(path)
                    .map(|root| (source, root))
            })
            .max_by_key(|(_, root)| root.components().count())
            .map(|(source, _)| source)
            .or_else(|| {
                (DATA_CONTEXT.has_project() && path.starts_with(DATA_CONTEXT.project_root()))
                    .then_some(FileTreeSource::Project)
            })
    }

    pub(crate) async fn load_tree_directory(
        &self,
        source: FileTreeSource,
        relative: PathBuf,
    ) -> Result<()> {
        if source == FileTreeSource::Project {
            self.load_directory(relative).await
        } else {
            self.load_package_directory(source, relative).await
        }
    }
}
