use super::DocumentService;
use crate::application::APPLICATION;
use crate::data_context::DATA_CONTEXT;
use crate::event_bus::EVENT_BUS;
use crate::infrastructure::{INFRASTRUCTURE, paths};
use anyhow::{Context, Result, ensure};
use std::path::{Path, PathBuf};

impl DocumentService {
    pub(crate) async fn list_temporary_files(&self) -> Result<Vec<PathBuf>> {
        let directory = paths::get().temporary_files_directory();
        let filesystem = &INFRASTRUCTURE.filesystem;
        filesystem.ensure_directory(&directory).await?;
        let entries = filesystem
            .list_directory(directory.clone(), PathBuf::new())
            .await?;
        Ok(entries
            .into_iter()
            .filter(|entry| !entry.is_directory && !entry.is_link)
            .map(|entry| directory.join(entry.relative_path))
            .collect())
    }

    pub(crate) async fn create_temporary_file(&self) -> Result<PathBuf> {
        INFRASTRUCTURE
            .filesystem
            .create_temporary_file(paths::get().temporary_files_directory())
            .await
    }

    pub(crate) async fn rename_temporary_file(&self, path: &Path, name: &str) -> Result<PathBuf> {
        let directory = paths::get().temporary_files_directory();
        let source = temporary_file_name(&directory, path)?;
        let name = APPLICATION.project.validate_file_name(name)?;
        let destination = PathBuf::from(name);
        if source == destination {
            return Ok(path.to_owned());
        }
        let _refresh = APPLICATION.file_watch.lock_refresh().await;
        let filesystem = &INFRASTRUCTURE.filesystem;
        let target = directory.join(&destination);
        ensure!(
            [path, target.as_path()].into_iter().all(|path| DATA_CONTEXT
                .documents
                .snapshot(path)
                .is_none_or(|document| !document.dirty() && !document.saving)),
            "相关文件有未保存的修改，请先保存"
        );
        let metadata = filesystem
            .metadata(directory.clone(), source.clone())
            .await?;
        ensure!(!metadata.is_directory, "只能重命名临时文件");
        filesystem.rename(directory, source, destination).await?;
        self.release_clean(path);
        self.release_clean(&target);
        tracing::debug!(source = %path.display(), destination = %target.display(), "temporary file renamed");
        Ok(target)
    }

    pub(crate) async fn delete_temporary_files(
        &self,
        paths: Vec<PathBuf>,
    ) -> Result<(Vec<PathBuf>, Option<anyhow::Error>)> {
        let directory = paths::get().temporary_files_directory();
        let names = paths
            .iter()
            .map(|path| temporary_file_name(&directory, path))
            .collect::<Result<Vec<_>>>()?;
        let _refresh = APPLICATION.file_watch.lock_refresh().await;
        let mut deleted = Vec::with_capacity(paths.len());
        for (path, name) in paths.into_iter().zip(names) {
            let result = INFRASTRUCTURE
                .filesystem
                .remove_file(directory.clone(), name)
                .await
                .with_context(|| format!("无法删除 {}", path.display()));
            if let Err(error) = result {
                return Ok((deleted, Some(error)));
            }
            if DATA_CONTEXT.documents.discard(&path) {
                EVENT_BUS.lsp_event.close_document(path.clone());
            }
            tracing::debug!(path = %path.display(), "temporary file deleted");
            deleted.push(path);
        }
        Ok((deleted, None))
    }
}

fn temporary_file_name(directory: &Path, path: &Path) -> Result<PathBuf> {
    ensure!(path.parent() == Some(directory), "文件不在临时文件目录内");
    Ok(path
        .file_name()
        .ok_or_else(|| anyhow::anyhow!("文件没有名称"))?
        .into())
}
