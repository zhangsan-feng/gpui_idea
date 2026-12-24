mod batch;
mod content_search;
mod file_tree;
mod git;
mod run;
mod run_capabilities;
mod run_configurations;
mod run_file;
mod run_sessions;

use super::ProjectService;
use crate::application::APPLICATION;
use crate::domain::project::{DirectoryDataContextSnapshot, ProjectEntry};
use crate::{data_context::DATA_CONTEXT, infrastructure::INFRASTRUCTURE};
use anyhow::{Result, bail};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    time::Instant,
};

impl ProjectService {
    pub(super) async fn statistics_core(&self) -> Result<()> {
        let _permit = self.reads.acquire().await?;
        let result = INFRASTRUCTURE
            .filesystem
            .statistics(DATA_CONTEXT.project_root().to_owned())
            .await;
        match result {
            Ok(snapshot) => {
                DATA_CONTEXT.project.set_statistics(snapshot);
                Ok(())
            }
            Err(error) => {
                DATA_CONTEXT.project.set_statistics(
                    crate::domain::statistics::StatisticsDataContextSnapshot {
                        error: Some(format!("{error:#}")),
                        ..Default::default()
                    },
                );
                Err(error)
            }
        }
    }
    pub(super) async fn git_status_core(&self) -> Result<()> {
        let result = INFRASTRUCTURE
            .git
            .snapshot(DATA_CONTEXT.project_root().to_owned())
            .await;
        match result {
            Ok(status) => {
                DATA_CONTEXT.project.set_git(status);
                Ok(())
            }
            Err(error) => {
                DATA_CONTEXT
                    .project
                    .set_git(crate::domain::git::GitDataContextSnapshot {
                        error: Some(format!("{error:#}")),
                        ..Default::default()
                    });
                Err(error)
            }
        }
    }
    pub(super) async fn git_details_core(&self, hash: String) -> Result<()> {
        let result = INFRASTRUCTURE
            .git
            .details(DATA_CONTEXT.project_root().to_owned(), hash.clone())
            .await;
        match result {
            Ok(details) => {
                DATA_CONTEXT.project.set_git_details(details);
                Ok(())
            }
            Err(error) => {
                DATA_CONTEXT.project.set_git_details(
                    crate::domain::git::GitDetailsDataContextSnapshot {
                        hash,
                        error: Some(format!("{error:#}")),
                        ..Default::default()
                    },
                );
                Err(error)
            }
        }
    }
    // The caller holds file_operations and the file-watch refresh lock.
    pub(in crate::application::project) async fn move_unlocked(
        &self,
        source: PathBuf,
        target_directory: PathBuf,
    ) -> Result<PathBuf> {
        file_tree::ensure_idle(&source)?;
        let name = source
            .file_name()
            .ok_or_else(|| anyhow::anyhow!("不能移动项目根目录"))?;
        let destination = target_directory.join(name);
        if source == destination {
            bail!("文件或目录已经位于目标目录");
        }
        if target_directory.starts_with(&source) {
            bail!("目录不能移动到自身或子目录中");
        }
        tracing::info!(source = %source.display(), destination = %destination.display(), "project entry move requested");
        let change = INFRASTRUCTURE
            .filesystem
            .begin_gui_file_change(
                DATA_CONTEXT.project_root().to_owned(),
                vec![source.clone(), destination.clone()],
            )
            .await?;
        change.finish(
            INFRASTRUCTURE
                .filesystem
                .rename(
                    DATA_CONTEXT.project_root().to_owned(),
                    source.clone(),
                    destination.clone(),
                )
                .await,
        )?;
        self.invalidate_moved_run_target(&source, &destination);
        self.refresh_local_directories(
            &[
                source.parent().unwrap_or(std::path::Path::new("")),
                &target_directory,
            ],
            Some((&source, &destination)),
        )
        .await;
        self.notify_lsp_tree_changes(
            DATA_CONTEXT.project_root(),
            &[source.as_path(), destination.as_path()],
        );
        tracing::info!(destination = %destination.display(), "project entry moved");
        Ok(destination)
    }

    pub(super) async fn load_core(&self, relative: PathBuf) -> Result<()> {
        let _refresh = APPLICATION.file_watch.lock_refresh().await;
        let _permit = self.reads.acquire().await?;
        let started = Instant::now();
        let result = INFRASTRUCTURE
            .filesystem
            .list_directory(DATA_CONTEXT.project_root().to_owned(), relative.clone())
            .await;
        let snapshot = match &result {
            Ok(entries) => DirectoryDataContextSnapshot {
                entries: entries.clone().into(),
                error: None,
            },
            Err(error) => DirectoryDataContextSnapshot {
                entries: Vec::new().into(),
                error: Some(format!("{error:#}")),
            },
        };
        tracing::info!(directory = %relative.display(), entries = snapshot.entries.len(), elapsed_ms = started.elapsed().as_millis(), success = result.is_ok(), "project directory loaded");
        if let Err(error) = &result {
            tracing::error!(root = %DATA_CONTEXT.project_root().display(), directory = %relative.display(), error = %format!("{error:#}"), "project directory load failed");
        }
        DATA_CONTEXT
            .project
            .file_tree
            .set_directory(relative, snapshot);
        self.schedule_file_run_refresh();
        result.map(|_| ())
    }

    pub(super) async fn refresh_directories_core(&self, directories: Vec<PathBuf>) -> Result<()> {
        let _refresh = APPLICATION.file_watch.lock_refresh().await;
        let _permit = self.reads.acquire().await?;
        let root = DATA_CONTEXT.project_root().to_owned();
        let mut unique: Vec<_> = directories
            .into_iter()
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        unique.sort_by(|left, right| {
            left.components()
                .count()
                .cmp(&right.components().count())
                .then_with(|| left.cmp(right))
        });
        let mut refreshed: HashMap<PathBuf, Vec<ProjectEntry>> = HashMap::new();
        let mut missing: Vec<PathBuf> = Vec::new();
        let mut updated = false;
        let mut first_error = None;
        for relative in unique {
            if !relative.as_os_str().is_empty() {
                if missing.iter().any(|prefix| relative.starts_with(prefix)) {
                    continue;
                }
                if let Some(parent_entries) = relative
                    .parent()
                    .and_then(|parent| refreshed.get(parent))
                {
                    let exists = parent_entries.iter().any(|entry| {
                        entry.relative_path == relative && entry.is_directory && !entry.is_link
                    });
                    if !exists {
                        missing.push(relative);
                        continue;
                    }
                }
            }
            let started = Instant::now();
            let result = INFRASTRUCTURE
                .filesystem
                .list_directory(root.clone(), relative.clone())
                .await;
            let snapshot = match &result {
                Ok(entries) => DirectoryDataContextSnapshot {
                    entries: entries.clone().into(),
                    error: None,
                },
                Err(error) => DirectoryDataContextSnapshot {
                    entries: Vec::new().into(),
                    error: Some(format!("{error:#}")),
                },
            };
            tracing::info!(
                directory = %relative.display(),
                entries = snapshot.entries.len(),
                elapsed_ms = started.elapsed().as_millis(),
                success = result.is_ok(),
                "project directory refreshed"
            );
            match result {
                Ok(entries) => {
                    updated |= DATA_CONTEXT
                        .project
                        .file_tree
                        .prune_missing_children_silent(&relative, &entries);
                    updated |= DATA_CONTEXT
                        .project
                        .file_tree
                        .set_directory_silent(relative.clone(), snapshot);
                    refreshed.insert(relative, entries);
                }
                Err(error) => {
                    tracing::error!(
                        root = %root.display(),
                        directory = %relative.display(),
                        error = %format!("{error:#}"),
                        "project directory refresh failed"
                    );
                    updated |= DATA_CONTEXT
                        .project
                        .file_tree
                        .set_directory_silent(relative, snapshot);
                    if first_error.is_none() {
                        first_error = Some(error);
                    }
                }
            }
        }
        if updated {
            DATA_CONTEXT.notify_gui_refresh(&[
                crate::event_bus::refresh_gui::GuiComponent::FileTree,
            ]);
        }
        self.schedule_file_run_refresh();
        match first_error {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }
}
