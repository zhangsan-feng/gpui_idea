use super::LanguageServers;
use crate::event_bus::FileChanges;
use lsp_types::FileChangeType;
use std::{
    path::{Path, PathBuf},
    sync::atomic::Ordering,
    time::Duration,
};

impl LanguageServers {
    /// Synchronizes filesystem events to matching workspace sessions in order.
    /// Returns the paths confirmed deleted on disk so callers can clear stale caches.
    pub(crate) async fn files_changed(&self, root: &Path, changes: &FileChanges) -> Vec<PathBuf> {
        let identity = crate::domain::history::project_identity(root);
        let sessions: Vec<_> = self
            .sessions
            .lock()
            .await
            .values()
            .filter(|slot| crate::domain::history::project_identity(&slot.root) == identity)
            .cloned()
            .collect();
        if sessions.is_empty() {
            return Vec::new();
        }
        if changes.rescan {
            // A dropped watcher batch has no reliable paths. Recreate lazily so
            // servers reload the complete disk state on the next interaction.
            for slot in sessions {
                let mut session = slot.session.lock().await;
                if let Some(mut session) = session.take() {
                    session.stop().await;
                }
                slot.watched_files
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .clear();
            }
            tracing::info!(root = %root.display(), "LSP sessions invalidated after filesystem rescan");
            return Vec::new();
        }
        let mut events = Vec::new();
        let mut deleted_paths: Vec<PathBuf> = Vec::new();
        for path in changes.paths.union(&changes.tree_paths) {
            let kind = match tokio::fs::metadata(path).await {
                Ok(_) if changes.tree_paths.contains(path) => FileChangeType::CREATED,
                Ok(_) => FileChangeType::CHANGED,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    deleted_paths.push(path.clone());
                    FileChangeType::DELETED
                }
                Err(error) => {
                    tracing::warn!(path = %path.display(), %error, "LSP changed file metadata unavailable");
                    continue;
                }
            };
            events.push((path.clone(), kind));
        }
        if events.is_empty() {
            return deleted_paths;
        }
        for slot in sessions {
            slot.watched_files
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .extend(events.iter().cloned());
            let Ok(mut session) =
                tokio::time::timeout(Duration::from_secs(5), slot.session.lock()).await
            else {
                continue;
            };
            if self.stopping.load(Ordering::Acquire) {
                break;
            }
            let Some(active) = session.as_mut() else {
                continue;
            };
            if !active.alive() {
                continue;
            }
            for path in &deleted_paths {
                if let Err(error) = active.close_documents_under(path).await {
                    tracing::debug!(path = %path.display(), %error, "LSP didClose for deleted file failed");
                }
            }
            if let Err(error) = active.flush_watched_files().await {
                tracing::warn!(root = %root.display(), %error, "LSP filesystem synchronization failed");
            }
        }
        deleted_paths
    }
}
