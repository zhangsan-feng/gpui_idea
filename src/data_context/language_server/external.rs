use super::LanguageServerContext;
use crate::domain::language_server::{
    DocumentDiagnostic, LanguageServerDataContextSnapshot, LanguageServerInfo, LanguageServerStatus,
};
use std::{path::Path, sync::Arc};
use tokio::sync::watch;

impl LanguageServerContext {
    pub(crate) fn snapshot(&self) -> Arc<LanguageServerDataContextSnapshot> {
        self.snapshot
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }

    pub(crate) fn publish_servers(&self, servers: Vec<LanguageServerInfo>) {
        self.replace(|next| next.servers = servers.into());
    }

    pub(crate) fn publish_status(&self, status: LanguageServerStatus) {
        self.replace(|next| next.status = status);
    }

    pub(crate) fn publish_diagnostics(
        &self,
        server_id: u64,
        path: &Path,
        diagnostics: Vec<DocumentDiagnostic>,
    ) {
        let revision = self
            .diagnostics
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .publish(server_id, path, diagnostics);
        if let Some(revision) = revision {
            self.diagnostics_revision.send_replace(revision);
        }
    }

    pub(crate) fn clear_server_diagnostics(&self, server_id: u64) {
        let revision = self
            .diagnostics
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clear_server(server_id);
        if let Some(revision) = revision {
            self.diagnostics_revision.send_replace(revision);
        }
    }

    pub(crate) fn clear_path_diagnostics(&self, path: &Path) {
        let revision = self
            .diagnostics
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clear_path(path);
        if let Some(revision) = revision {
            self.diagnostics_revision.send_replace(revision);
        }
    }

    pub(crate) fn diagnostics_for_path(&self, path: &Path) -> (u64, Arc<[DocumentDiagnostic]>) {
        self.diagnostics
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .for_path(path)
    }

    pub(crate) fn subscribe_diagnostics(&self) -> watch::Receiver<u64> {
        self.diagnostics_revision.subscribe()
    }
}
