use super::LanguageServers;
use anyhow::Result;
use std::{path::PathBuf, sync::atomic::Ordering, time::Duration};

impl LanguageServers {
    pub(crate) async fn sync_document(
        &self,
        root: PathBuf,
        path: PathBuf,
        text: String,
        language: &'static str,
    ) -> Result<()> {
        if self.stopping.load(Ordering::Acquire) {
            return Ok(());
        }
        let family = Self::document_family(&path, language)?;
        let Ok(cell) = self.session_slot(root, family, false).await else {
            return Ok(());
        };
        let Ok(mut session) = tokio::time::timeout(Duration::from_secs(2), cell.session.lock()).await
        else {
            return Ok(());
        };
        if self.stopping.load(Ordering::Acquire) {
            return Ok(());
        }
        let Some(active) = session.as_mut() else {
            return Ok(());
        };
        if !active.alive() {
            return Ok(());
        }
        let _ = tokio::time::timeout(
            Duration::from_secs(5),
            active.sync_for_diagnostics(path, text, language),
        )
        .await;
        Ok(())
    }

    pub(crate) async fn did_save_document(
        &self,
        root: PathBuf,
        path: PathBuf,
        text: String,
        language: &'static str,
    ) -> Result<()> {
        if self.stopping.load(Ordering::Acquire) {
            return Ok(());
        }
        let family = Self::document_family(&path, language)?;
        let Ok(cell) = self.session_slot(root, family, false).await else {
            return Ok(());
        };
        let Ok(mut session) = tokio::time::timeout(Duration::from_secs(5), cell.session.lock()).await
        else {
            return Ok(());
        };
        if self.stopping.load(Ordering::Acquire) {
            return Ok(());
        }
        let Some(active) = session.as_mut() else {
            return Ok(());
        };
        if !active.alive() {
            return Ok(());
        }
        let _ = tokio::time::timeout(
            Duration::from_secs(5),
            active.did_save(path, text, language),
        )
        .await;
        Ok(())
    }

    pub(crate) async fn close_document(&self, root: PathBuf, path: PathBuf) -> Result<()> {
        if self.stopping.load(Ordering::Acquire) {
            return Ok(());
        }
        let identity = crate::domain::history::project_identity(&root);
        let sessions: Vec<_> = self
            .sessions
            .lock()
            .await
            .values()
            .filter(|slot| crate::domain::history::project_identity(&slot.root) == identity)
            .cloned()
            .collect();
        for slot in sessions {
            let Ok(mut session) =
                tokio::time::timeout(Duration::from_secs(5), slot.session.lock()).await
            else {
                continue;
            };
            if self.stopping.load(Ordering::Acquire) {
                return Ok(());
            }
            if let Some(active) = session.as_mut() {
                if active.alive() {
                    let _ = tokio::time::timeout(
                        Duration::from_secs(5),
                        active.close_documents_under(&path),
                    )
                    .await;
                }
            }
        }
        Ok(())
    }
}
