use super::LanguageServers;
use anyhow::Result;
use lsp_types::{Hover, Position};
use std::{path::PathBuf, sync::atomic::Ordering, time::Duration};
use tokio::sync::watch;

impl LanguageServers {
    pub(crate) async fn hover(
        &self,
        root: PathBuf,
        path: PathBuf,
        text: String,
        position: Position,
        language: &'static str,
        mut cancelled: watch::Receiver<bool>,
    ) -> Result<Option<(Hover, Option<Hover>)>> {
        let family = Self::document_family(&path, language)?;
        // Hover uses an existing idle session so it never interrupts completion,
        // definition navigation or warmup.
        let cell = self.session_slot(root, family, false).await?;
        if self.stopping.load(Ordering::Acquire)
            || *cancelled.borrow()
            || cancelled.has_changed().is_err()
        {
            return Ok(None);
        }
        let mut session = tokio::select! {
            session = tokio::time::timeout(Duration::from_secs(2), cell.session.lock()) => {
                let Ok(session) = session else { return Ok(None); };
                session
            }
            _ = cancelled.changed() => return Ok(None),
        };
        if self.stopping.load(Ordering::Acquire) || *cancelled.borrow() {
            return Ok(None);
        }
        let mut changes = cell.generation.subscribe();
        let Some(active) = session.as_mut() else {
            return Ok(None);
        };
        if !active.alive() {
            return Ok(None);
        }
        let result = tokio::select! {
            result = tokio::time::timeout(Duration::from_secs(3), active.hover(&path, text, position, language)) => Some(result),
            _ = cancelled.changed() => None,
            _ = changes.changed() => None,
        };
        match result {
            Some(Ok(result)) => result,
            _ => {
                active.cancel_current_request().await;
                Ok(None)
            }
        }
    }
}
