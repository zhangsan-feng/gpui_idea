use super::super::ProjectService;
use crate::{
    data_context::DATA_CONTEXT,
    domain::file_tree::{FileTreeOperation, FileTreeOutcome, FileTreeSource, ProjectClipboard},
    domain::project::{DirectoryDataContextSnapshot, ProjectEntry},
    infrastructure::INFRASTRUCTURE,
};
use anyhow::{Context as _, Result, bail};
use std::path::{Component, Path, PathBuf};

impl ProjectService {
    pub(in crate::application::project) async fn load_package_directory(
        &self,
        source: FileTreeSource,
        path: PathBuf,
    ) -> Result<()> {
        let project = DATA_CONTEXT.require_project_root()?;
        let store = DATA_CONTEXT.file_tree(source);
        if path.as_os_str().is_empty() {
            let libraries = INFRASTRUCTURE
                .projects
                .libraries(project.to_owned(), source)
                .await;
            let entries = tokio::task::spawn_blocking(move || {
                libraries
                    .roots
                    .into_iter()
                    .filter_map(|entry| {
                        let metadata = std::fs::metadata(&entry.path).ok()?;
                        (entry.path.is_absolute() && (metadata.is_dir() || metadata.is_file()))
                            .then_some(ProjectEntry {
                                relative_path: entry.path,
                                name: entry.name,
                                is_directory: metadata.is_dir(),
                                is_link: false,
                                is_code_package: false,
                                runnable: false,
                            })
                    })
                    .collect::<Vec<_>>()
            })
            .await?;
            store.set_directory(
                path,
                DirectoryDataContextSnapshot {
                    entries: entries.into(),
                    error: (!libraries.errors.is_empty()).then(|| libraries.errors.join("；")),
                },
            );
            return Ok(());
        }
        let _permit = self.reads.acquire().await?;
        let root = store
            .library_root_for_path(&path)
            .context("目录不在当前项目的外部库中")?;
        let relative = path.strip_prefix(&root)?.to_owned();
        let result = INFRASTRUCTURE
            .filesystem
            .list_directory(root.clone(), relative)
            .await;
        let (snapshot, result) = match result {
            Ok(mut entries) => {
                for entry in &mut entries {
                    entry.relative_path = root.join(&entry.relative_path);
                }
                (
                    DirectoryDataContextSnapshot {
                        entries: entries.into(),
                        error: None,
                    },
                    Ok(()),
                )
            }
            Err(error) => {
                tracing::warn!(?source, directory = %path.display(), %error, "package directory load failed");
                (
                    DirectoryDataContextSnapshot {
                        entries: Default::default(),
                        error: Some(format!("{error:#}")),
                    },
                    Err(error),
                )
            }
        };
        store.set_directory(path, snapshot);
        result
    }

    // Explicit row edits publish immediately; native watcher batches stay periodic.
    pub(in crate::application::project) async fn refresh_local_directories(
        &self,
        parents: &[&Path],
        moved: Option<(&Path, &Path)>,
    ) {
        let mut directories: std::collections::HashSet<_> =
            parents.iter().map(|path| path.to_path_buf()).collect();
        // A file created/deleted inside a directory can change that directory's
        // package icon, which is stored in its parent's snapshot.
        directories.extend(
            parents
                .iter()
                .filter_map(|path| path.parent().map(Path::to_path_buf)),
        );
        if let Some((source, destination)) = moved {
            for path in DATA_CONTEXT.project.file_tree.snapshots().1.keys() {
                if let Ok(suffix) = path.strip_prefix(source) {
                    directories.insert(path.clone());
                    directories.insert(destination.join(suffix));
                }
            }
        }
        let mut updates = Vec::new();
        for directory in directories {
            let snapshot = match INFRASTRUCTURE
                .filesystem
                .list_directory(DATA_CONTEXT.project_root().to_owned(), directory.clone())
                .await
            {
                Ok(entries) => DirectoryDataContextSnapshot {
                    entries: entries.into(),
                    error: None,
                },
                Err(error) => {
                    tracing::warn!(path = %directory.display(), %error, "local file operation directory refresh failed");
                    DirectoryDataContextSnapshot {
                        entries: Vec::new().into(),
                        error: Some(format!("{error:#}")),
                    }
                }
            };
            updates.push((directory, snapshot));
        }
        let previous_statistics = DATA_CONTEXT.project.statistics();
        let statistics = if !previous_statistics.scanned_at.is_empty() {
            Some(
                match INFRASTRUCTURE
                    .filesystem
                    .statistics(DATA_CONTEXT.project_root().to_owned())
                    .await
                {
                    Ok(snapshot) => snapshot,
                    Err(error) => {
                        tracing::warn!(%error, "local file operation statistics refresh failed");
                        let mut snapshot = (*previous_statistics).clone();
                        snapshot.error = Some(format!("{error:#}"));
                        snapshot
                    }
                },
            )
        } else {
            None
        };
        for (directory, snapshot) in updates {
            DATA_CONTEXT
                .project
                .file_tree
                .set_directory_silent(directory, snapshot);
        }
        if let Some(statistics) = statistics {
            DATA_CONTEXT.project.set_statistics_silent(statistics);
        }
        self.schedule_file_run_refresh();
        DATA_CONTEXT.notify_gui_refresh(&[
            crate::event_bus::refresh_gui::GuiComponent::FileTree,
            crate::event_bus::refresh_gui::GuiComponent::BottomPanel,
        ]);
    }

    pub(crate) fn validate_file_name(&self, name: &str) -> Result<String> {
        Ok(validate_name(name)?.to_owned())
    }
    pub(in crate::application::project) async fn file_tree_operation_core(
        &self,
        operation: FileTreeOperation,
    ) -> Result<FileTreeOutcome> {
        let _guard = self.file_operations.lock().await;
        let _refresh = crate::application::APPLICATION
            .file_watch
            .lock_refresh()
            .await;
        self.file_tree_operation_unlocked(operation).await
    }

    pub(super) fn notify_lsp_tree_changes(&self, root: &Path, relative_paths: &[&Path]) {
        let mut changes = crate::event_bus::FileChanges::default();
        for relative in relative_paths {
            changes.tree_paths.insert(root.join(relative));
        }
        crate::event_bus::EVENT_BUS
            .lsp_event
            .files_changed(root.to_owned(), changes);
    }

    pub(in crate::application::project) async fn file_tree_operation_unlocked(
        &self,
        operation: FileTreeOperation,
    ) -> Result<FileTreeOutcome> {
        let root = DATA_CONTEXT.project_root().to_owned();
        let files = &INFRASTRUCTURE.filesystem;
        match operation {
            FileTreeOperation::CreateDirectory { directory, name } => {
                let name = validate_name(&name)?;
                let path = directory.join(name);
                let change = files
                    .begin_gui_file_change(root.clone(), vec![path.clone()])
                    .await?;
                change.finish(files.create_directory(root.clone(), path.clone()).await)?;
                self.refresh_local_directories(&[&directory, &path], None)
                    .await;
                self.notify_lsp_tree_changes(&root, &[path.as_path()]);
                tracing::info!(path = %path.display(), "project directory created");
                Ok(FileTreeOutcome::DirectoryCreated(path))
            }
            FileTreeOperation::Create { directory, name } => {
                let name = validate_name(&name)?;
                let path = directory.join(name);
                let change = files
                    .begin_gui_file_change(root.clone(), vec![path.clone()])
                    .await?;
                change.finish(
                    files
                        .create_file(root.clone(), path.clone(), Vec::new())
                        .await,
                )?;
                self.refresh_local_directories(&[&directory], None).await;
                self.notify_lsp_tree_changes(&root, &[path.as_path()]);
                tracing::info!(path = %path.display(), "project file created");
                Ok(FileTreeOutcome::Created(path))
            }
            FileTreeOperation::Rename { source, name } => {
                ensure_idle(&source)?;
                let name = validate_name(&name)?;
                let destination = source.parent().unwrap_or(Path::new("")).join(name);
                if source == destination {
                    bail!("名称没有变化");
                }
                let change = files
                    .begin_gui_file_change(root.clone(), vec![source.clone(), destination.clone()])
                    .await?;
                change.finish(
                    files
                        .rename(root.clone(), source.clone(), destination.clone())
                        .await,
                )?;
                self.invalidate_moved_run_target(&source, &destination);
                self.refresh_local_directories(
                    &[source.parent().unwrap_or(Path::new(""))],
                    Some((&source, &destination)),
                )
                .await;
                self.notify_lsp_tree_changes(&root, &[source.as_path(), destination.as_path()]);
                tracing::info!(source = %source.display(), destination = %destination.display(), "project entry renamed");
                Ok(FileTreeOutcome::Renamed {
                    source,
                    destination,
                })
            }
            FileTreeOperation::Delete { source } => {
                ensure_idle(&source)?;
                let change = files
                    .begin_gui_file_change(root.clone(), vec![source.clone()])
                    .await?;
                change.finish(files.remove_entry(root.clone(), source.clone()).await)?;
                for document in DATA_CONTEXT.documents.snapshots() {
                    if document.path.starts_with(root.join(&source)) {
                        DATA_CONTEXT.documents.release_clean_silent(&document.path);
                    }
                }
                let mut directories = vec![source.parent().unwrap_or(Path::new("")).to_owned()];
                directories.extend(
                    DATA_CONTEXT
                        .project
                        .file_tree
                        .snapshots()
                        .1
                        .keys()
                        .filter(|path| path.starts_with(&source))
                        .cloned(),
                );
                let directories: Vec<_> = directories.iter().map(|path| path.as_path()).collect();
                self.refresh_local_directories(&directories, None).await;
                self.notify_lsp_tree_changes(&root, &[source.as_path()]);
                tracing::info!(path = %source.display(), "project entry deleted");
                Ok(FileTreeOutcome::Deleted(source))
            }
            FileTreeOperation::Reveal { source } => {
                files.reveal_entry(root, source).await?;
                Ok(FileTreeOutcome::Revealed)
            }
            FileTreeOperation::Copy { sources } => {
                let sources = crate::domain::file_tree::selection_roots(sources);
                if sources.is_empty() {
                    bail!("请先选择要复制的文件或目录");
                }
                for source in &sources {
                    ensure_idle(source)?;
                    files.metadata(root.clone(), source.clone()).await?;
                }
                Ok(FileTreeOutcome::Copied(ProjectClipboard {
                    kind: "gpui-idea-project-entry".into(),
                    project_root: root,
                    sources,
                }))
            }
            FileTreeOperation::Paste {
                clipboard,
                directory,
            } => {
                if clipboard.kind != "gpui-idea-project-entry"
                    || clipboard.project_root != root
                    || clipboard.sources.is_empty()
                {
                    bail!("请先复制当前项目中的文件或目录");
                }
                let sources = crate::domain::file_tree::selection_roots(clipboard.sources);
                for source in &sources {
                    ensure_idle(source)?;
                }
                let mut pasted = Vec::with_capacity(sources.len());
                let mut failure = None;
                for source in sources {
                    let step = async {
                        let destination = files
                            .copy_destination(root.clone(), source.clone(), directory.clone())
                            .await?;
                        let change = files
                            .begin_gui_file_change(root.clone(), vec![destination.clone()])
                            .await?;
                        change.finish(
                            files
                                .copy_entry(root.clone(), source, destination.clone())
                                .await,
                        )?;
                        Ok::<_, anyhow::Error>(destination)
                    }
                    .await;
                    match step {
                        Ok(destination) => pasted.push(destination),
                        Err(error) => {
                            failure = Some(error);
                            break;
                        }
                    }
                }
                if !pasted.is_empty() {
                    self.refresh_local_directories(&[&directory], None).await;
                    let changed: Vec<_> = pasted.iter().map(|path| path.as_path()).collect();
                    self.notify_lsp_tree_changes(&root, &changed);
                }
                if let Some(error) = failure {
                    return Err(error);
                }
                tracing::info!(
                    count = pasted.len(),
                    directory = %directory.display(),
                    "project entries pasted"
                );
                Ok(FileTreeOutcome::Pasted(pasted))
            }
        }
    }
}

pub(super) fn ensure_idle(relative: &Path) -> Result<()> {
    if relative.as_os_str().is_empty() {
        bail!("不能修改或复制项目根目录");
    }
    let absolute = DATA_CONTEXT.project_root().join(relative);
    if DATA_CONTEXT
        .documents
        .snapshots()
        .iter()
        .any(|doc| doc.path.starts_with(&absolute) && (doc.dirty() || doc.saving))
    {
        bail!("相关文件有未保存的编辑或正在保存，请先保存后再操作");
    }
    Ok(())
}

fn validate_name(name: &str) -> Result<&str> {
    let name = name.trim();
    let components: Vec<_> = Path::new(name).components().collect();
    if name.is_empty()
        || name.len() > 255
        || components.len() != 1
        || !matches!(components[0], Component::Normal(_))
        || name.ends_with('.')
        || name
            .chars()
            .any(|ch| ch.is_control() || "<>:\"/\\|?*".contains(ch))
    {
        bail!("请输入有效的文件名，不能包含路径或特殊字符");
    }
    let base = name
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    if matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (base.starts_with("COM") || base.starts_with("LPT"))
            && base.len() == 4
            && matches!(base.as_bytes()[3], b'1'..=b'9')
    {
        bail!("不能使用 Windows 保留名称");
    }
    Ok(name)
}
