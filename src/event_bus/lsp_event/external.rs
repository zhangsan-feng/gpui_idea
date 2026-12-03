use super::{LspEventBus, LspUpdateEvent};
use crate::{domain::document::DocumentDataContextSnapshot, event_bus::FileChanges};
use ropey::Rope;
use std::{path::PathBuf, sync::Arc};
use tokio::sync::mpsc;

impl LspEventBus {
    pub(crate) fn subscribe(&self) -> Option<mpsc::UnboundedReceiver<LspUpdateEvent>> {
        self.receiver
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take()
    }

    fn dispatch(&self, event: LspUpdateEvent) {
        if self.sender.send(event).is_err() {
            tracing::debug!("LSP update event dropped because consumer has stopped");
        }
    }

    pub(crate) fn open_document(&self, snapshot: Arc<DocumentDataContextSnapshot>) {
        self.dispatch(LspUpdateEvent::OpenDocument { snapshot });
    }

    pub(crate) fn change_document(&self, path: PathBuf, text: Rope) {
        self.dispatch(LspUpdateEvent::ChangeDocument { path, text });
    }

    pub(crate) fn save_document(&self, snapshot: Arc<DocumentDataContextSnapshot>) {
        self.dispatch(LspUpdateEvent::SaveDocument { snapshot });
    }

    pub(crate) fn close_document(&self, path: PathBuf) {
        self.dispatch(LspUpdateEvent::CloseDocument { path });
    }

    pub(crate) fn files_changed(&self, root: PathBuf, changes: FileChanges) {
        self.dispatch(LspUpdateEvent::FilesChanged { root, changes });
    }
}
