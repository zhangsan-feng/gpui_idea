use super::FileTreeContext;
use crate::domain::project::{DirectoryDataContextSnapshot, ProjectEntry};
use crate::event_bus::refresh_gui::GuiComponent;
use std::{
    path::{Component, Path, PathBuf},
    sync::Arc,
};

impl FileTreeContext {
    pub(super) fn replace(&self, path: PathBuf, snapshot: DirectoryDataContextSnapshot) {
        self.replace_silent(path, snapshot);
        crate::data_context::DATA_CONTEXT.notify_gui_refresh(&[GuiComponent::FileTree]);
    }

    pub(super) fn replace_silent(
        &self,
        path: PathBuf,
        snapshot: DirectoryDataContextSnapshot,
    ) -> bool {
        {
            let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
            if state
                .directories
                .get(&path)
                .is_some_and(|current| **current == snapshot)
            {
                return false;
            }
            state.directories.insert(path, Arc::new(snapshot));
            state.revision += 1;
        }
        true
    }

    pub(super) fn prune_missing_children_silent_core(
        &self,
        parent: &Path,
        entries: &[ProjectEntry],
    ) -> bool {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        let before = state.directories.len();
        state.directories.retain(|path, _| {
            if path == parent {
                return true;
            }
            let Ok(relative) = path.strip_prefix(parent) else {
                return true;
            };
            let Some(Component::Normal(first)) = relative.components().next() else {
                return true;
            };
            let direct_child = if parent.as_os_str().is_empty() {
                PathBuf::from(first)
            } else {
                parent.join(first)
            };
            entries.iter().any(|entry| {
                entry.relative_path == direct_child && entry.is_directory && !entry.is_link
            })
        });
        let removed = state.directories.len() != before;
        if removed {
            state.revision += 1;
        }
        removed
    }
}
