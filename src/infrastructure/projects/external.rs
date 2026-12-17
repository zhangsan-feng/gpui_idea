use super::{ProjectStore, core};
use anyhow::Result;
use std::{collections::HashSet, fs::File, path::PathBuf};
impl ProjectStore {
    pub(crate) async fn libraries(
        &self,
        root: PathBuf,
        source: crate::domain::file_tree::FileTreeSource,
    ) -> crate::domain::file_tree::ProjectLibraries {
        super::libraries::discover(&root, source).await
    }

    pub(crate) async fn directory_exists(&self, path: PathBuf) -> Result<bool> {
        Ok(tokio::task::spawn_blocking(move || core::directory_exists(&path)).await?)
    }
    pub(crate) async fn missing_directories(&self, paths: Vec<PathBuf>) -> Result<HashSet<String>> {
        Ok(tokio::task::spawn_blocking(move || core::missing_directories(paths)).await?)
    }
    pub(crate) async fn validate(&self, path: PathBuf) -> Result<PathBuf> {
        tokio::task::spawn_blocking(move || core::validate(&path)).await?
    }
    pub(crate) async fn create(
        &self,
        request: crate::domain::project_creation::CreateProject,
        name: String,
        environment: Vec<(String, String)>,
    ) -> Result<PathBuf> {
        super::scaffold::create(request, name, environment).await
    }
    pub(crate) async fn toolchain(
        &self,
        language: crate::domain::project_creation::ProjectLanguage,
        executable: String,
    ) -> Result<crate::domain::project_creation::ToolchainInfo> {
        super::toolchain::probe(language, executable).await
    }
    pub(crate) async fn launch(&self, path: PathBuf) -> Result<()> {
        tokio::task::spawn_blocking(move || core::launch(&path)).await?
    }

    pub(crate) async fn try_workspace_lock(&self, path: PathBuf) -> Result<Option<File>> {
        tokio::task::spawn_blocking(move || {
            let root = core::validate(&path)?;
            core::try_workspace_lock(&root)
        })
        .await?
    }
}
