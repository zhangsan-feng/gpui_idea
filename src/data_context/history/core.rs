use super::HistoryContext;
use crate::domain::history::{HistoryDataContextSnapshot, OpenKind, project_identity};
use crate::event_bus::refresh_gui::GuiComponent;
use std::{collections::HashSet, path::Path, sync::Arc};

impl HistoryContext {
    pub(super) fn replace(&self, mut history: HistoryDataContextSnapshot) {
        let project_ids: HashSet<String> = history
            .entries
            .iter()
            .filter(|entry| entry.kind == OpenKind::Project)
            .map(|entry| project_identity(&entry.path))
            .collect();
        // A background project/session publication must not roll back newer navigation.
        let page = self
            .page_override
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if let Some(page) = *page {
            history.settings_page = page;
        }
        *self
            .snapshot
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = Arc::new(history);
        drop(page);
        let mut missing = self
            .missing_projects
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if missing.iter().any(|id| !project_ids.contains(id)) {
            let pruned = missing
                .iter()
                .filter(|id| project_ids.contains(*id))
                .cloned()
                .collect();
            *missing = Arc::new(pruned);
        }
        drop(missing);
        crate::data_context::DATA_CONTEXT
            .notify_gui_refresh(&[GuiComponent::ProjectManagerWindow, GuiComponent::WindowBar]);
    }

    pub(super) fn set_missing_projects_core(&self, missing: HashSet<String>) {
        let mut current = self
            .missing_projects
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if **current == missing {
            return;
        }
        *current = Arc::new(missing);
        drop(current);
        crate::data_context::DATA_CONTEXT
            .notify_gui_refresh(&[GuiComponent::ProjectManagerWindow, GuiComponent::WindowBar]);
    }

    pub(super) fn mark_project_missing_core(&self, path: &Path, is_missing: bool) {
        let id = project_identity(path);
        let mut current = self
            .missing_projects
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if current.contains(&id) == is_missing {
            return;
        }
        let mut next = (**current).clone();
        if is_missing {
            next.insert(id);
        } else {
            next.remove(&id);
        }
        *current = Arc::new(next);
        drop(current);
        crate::data_context::DATA_CONTEXT
            .notify_gui_refresh(&[GuiComponent::ProjectManagerWindow, GuiComponent::WindowBar]);
    }

    pub(super) fn remember_settings_page_core(&self, page: crate::domain::history::SettingsPage) {
        let mut current_page = self
            .page_override
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        *current_page = Some(page);
        let mut snapshot = self
            .snapshot
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let mut next = (**snapshot).clone();
        next.settings_page = page;
        *snapshot = Arc::new(next);
    }
}
