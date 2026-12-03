mod core;
mod external;

use crate::domain::history::HistoryDataContextSnapshot;
use std::{
    collections::HashSet,
    sync::{Arc, Mutex},
};

pub struct HistoryContext {
    page_override: Mutex<Option<crate::domain::history::SettingsPage>>,
    snapshot: Mutex<Arc<HistoryDataContextSnapshot>>,
    missing_projects: Mutex<Arc<HashSet<String>>>,
}

impl HistoryContext {
    pub(super) fn new() -> Self {
        Self {
            page_override: Mutex::new(None),
            snapshot: Mutex::new(Arc::new(HistoryDataContextSnapshot::default())),
            missing_projects: Mutex::new(Arc::new(HashSet::new())),
        }
    }
}
