mod external;

use super::FileChanges;
use crate::domain::document::DocumentDataContextSnapshot;
use ropey::Rope;
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};
use tokio::sync::mpsc;

/// Data-only LSP state mutation events consumed in strict FIFO order.
pub(crate) enum LspUpdateEvent {
    OpenDocument {
        snapshot: Arc<DocumentDataContextSnapshot>,
    },
    ChangeDocument {
        path: PathBuf,
        text: Rope,
    },
    SaveDocument {
        snapshot: Arc<DocumentDataContextSnapshot>,
    },
    CloseDocument {
        path: PathBuf,
    },
    FilesChanged {
        root: PathBuf,
        changes: FileChanges,
    },
}

/// A single-consumer lossless queue preserving ordering across open, edit,
/// save, close, and filesystem change events for language servers.
pub(crate) struct LspEventBus {
    sender: mpsc::UnboundedSender<LspUpdateEvent>,
    receiver: Mutex<Option<mpsc::UnboundedReceiver<LspUpdateEvent>>>,
}

impl Default for LspEventBus {
    fn default() -> Self {
        let (sender, receiver) = mpsc::unbounded_channel();
        Self {
            sender,
            receiver: Mutex::new(Some(receiver)),
        }
    }
}
