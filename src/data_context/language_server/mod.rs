mod core;
mod diagnostics;
mod external;

use crate::domain::language_server::LanguageServerDataContextSnapshot;
use std::sync::{Arc, Mutex};
use tokio::sync::watch;

pub(crate) struct LanguageServerContext {
    snapshot: Mutex<Arc<LanguageServerDataContextSnapshot>>,
    diagnostics: Mutex<diagnostics::DiagnosticsStore>,
    diagnostics_revision: watch::Sender<u64>,
}

impl Default for LanguageServerContext {
    fn default() -> Self {
        Self {
            snapshot: Mutex::default(),
            diagnostics: Mutex::default(),
            diagnostics_revision: watch::channel(0).0,
        }
    }
}
