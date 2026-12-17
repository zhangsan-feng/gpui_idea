use crate::{
    data_context::DATA_CONTEXT,
    data_context::refresh::FileRefreshBatch,
    domain::project::DirectoryDataContextSnapshot,
    event_bus::{FileChanges, RefreshDataContext},
    infrastructure::INFRASTRUCTURE,
};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use tokio::sync::broadcast;

pub(super) async fn refresh(changes: &FileChanges) {
    // Serialize background reloads with active mutations to avoid stale snapshot writes.
    let _guard = crate::application::APPLICATION
        .file_watch
        .lock_refresh()
        .await;
    let root = DATA_CONTEXT.project_root();
    let mut document_updates = Vec::new();
    let mut directory_updates = Vec::new();
    let affected = |path: &Path| {
        changes.rescan
            || changes
                .paths
                .iter()
                .any(|changed| path == changed || path.starts_with(changed))
    };
    let mut image_updated = false;
    for image in DATA_CONTEXT.images.snapshots() {
        if image.path.starts_with(root) && affected(&image.path) {
            let revision = image.revision;
            let path = image.path.clone();
            crate::application::APPLICATION
                .documents
                .refresh_image_preview(image)
                .await;
            image_updated |= DATA_CONTEXT
                .images
                .snapshot(&path)
                .is_some_and(|snapshot| snapshot.revision != revision);
        }
    }
    let mut lsp_synced_documents: Vec<(PathBuf, ropey::Rope)> = Vec::new();
    let mut lsp_closed_documents: Vec<PathBuf> = Vec::new();
    for document in DATA_CONTEXT.documents.snapshots() {
        if !document.path.starts_with(root) || !affected(&document.path) || document.saving {
            continue;
        }
        let result = INFRASTRUCTURE
            .filesystem
            .read_document_with_encoding(
                document.scope_root.clone(),
                document.path.clone(),
                document.encoding_override,
            )
            .await;
        match &result {
            Ok(loaded) if !document.dirty() && loaded.document.text != document.text => {
                lsp_synced_documents.push((document.path.clone(), loaded.document.text.clone()));
            }
            Err(_) if !document.dirty() => {
                lsp_closed_documents.push(document.path.clone());
            }
            _ => {}
        }
        document_updates.push((
            document.clone(),
            match result {
                Ok(loaded) => Ok(loaded.document),
                Err(error) => {
                    tracing::warn!(path = %document.path.display(), %error, "watched document reload failed");
                    Err(format!("磁盘文件已删除或无法重新读取：{error:#}；保留编辑器内容"))
                }
            },
        ));
    }
    let (_, directories) = DATA_CONTEXT.project.file_tree.snapshots();
    for relative in directories.keys() {
        let absolute = root.join(relative);
        if !changes.rescan
            && !changes.paths.iter().any(|path| {
                (INFRASTRUCTURE.language_servers.is_code_package_marker(path)
                    && path.parent().and_then(Path::parent) == Some(absolute.as_path()))
                    || (INFRASTRUCTURE.language_servers.supports_file_run(path)
                        && path.parent() == Some(absolute.as_path()))
                    || (INFRASTRUCTURE
                        .language_servers
                        .is_file_run_project_marker(path)
                        && path
                            .parent()
                            .is_some_and(|parent| absolute.starts_with(parent)))
            })
            && !changes
                .tree_paths
                .iter()
                .any(|path| absolute.starts_with(path) || path.parent() == Some(absolute.as_path()))
        {
            continue;
        }
        let snapshot = match INFRASTRUCTURE
            .filesystem
            .list_directory(root.to_owned(), relative.clone())
            .await
        {
            Ok(entries) => DirectoryDataContextSnapshot {
                entries: entries.into(),
                error: None,
            },
            Err(error) => DirectoryDataContextSnapshot {
                entries: Vec::new().into(),
                error: Some(format!("{error:#}")),
            },
        };
        directory_updates.push((relative.clone(), snapshot));
    }
    let previous_statistics = DATA_CONTEXT.project.statistics();
    let statistics = if !previous_statistics.scanned_at.is_empty() {
        Some(
            match INFRASTRUCTURE.filesystem.statistics(root.to_owned()).await {
                Ok(snapshot) => snapshot,
                Err(error) => {
                    tracing::warn!(%error, "watched project statistics refresh failed");
                    let mut snapshot = (*previous_statistics).clone();
                    snapshot.error = Some(format!("{error:#}"));
                    snapshot
                }
            },
        )
    } else {
        None
    };

    // Finish all IO first, then publish the batch without per-entry notifications.
    let refreshed_directories = directory_updates.len();
    DATA_CONTEXT.apply_file_refresh(FileRefreshBatch {
        documents: document_updates,
        directories: directory_updates,
        statistics,
        image_updated,
    });
    crate::event_bus::EVENT_BUS
        .lsp_event
        .files_changed(root.to_owned(), changes.clone());
    for path in lsp_closed_documents {
        crate::event_bus::EVENT_BUS.lsp_event.close_document(path);
    }
    for (path, text) in lsp_synced_documents {
        crate::event_bus::EVENT_BUS
            .lsp_event
            .change_document(path, text);
    }
    crate::application::APPLICATION
        .project
        .schedule_file_run_refresh();
    tracing::debug!(
        paths = changes.paths.len(),
        refreshed_directories,
        raw_events = changes.event_count,
        rescan = changes.rescan,
        "filesystem changes applied"
    );
}

pub(super) async fn consume(
    root: PathBuf,
    mut events: broadcast::Receiver<Arc<RefreshDataContext>>,
) {
    loop {
        match events.recv().await {
            Ok(event) if event.root == root => {
                crate::application::APPLICATION
                    .file_watch
                    .refresh_data_context(&event.changes)
                    .await;
            }
            Ok(_) => {}
            Err(broadcast::error::RecvError::Lagged(skipped)) => {
                tracing::warn!(
                    skipped,
                    "file changes event subscriber lagged; refreshing full snapshot"
                );
                refresh(&FileChanges {
                    rescan: true,
                    event_count: skipped,
                    ..Default::default()
                })
                .await;
            }
            Err(broadcast::error::RecvError::Closed) => break,
        }
    }
}
