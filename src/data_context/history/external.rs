use super::HistoryContext;
use crate::domain::history::HistoryDataContextSnapshot;
use std::{collections::HashSet, path::Path, sync::Arc};

impl HistoryContext {
    pub(crate) fn remember_settings_page(&self, page: crate::domain::history::SettingsPage) {
        self.remember_settings_page_core(page);
    }

    pub fn snapshot(&self) -> Arc<HistoryDataContextSnapshot> {
        self.snapshot
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }

    pub fn missing_projects(&self) -> Arc<HashSet<String>> {
        self.missing_projects
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }

    pub(crate) fn set_history(&self, history: HistoryDataContextSnapshot) {
        self.replace(history);
    }

    pub(crate) fn set_missing_projects(&self, missing: HashSet<String>) {
        self.set_missing_projects_core(missing);
    }

    pub(crate) fn mark_project_missing(&self, path: &Path, is_missing: bool) {
        self.mark_project_missing_core(path, is_missing);
    }
}
