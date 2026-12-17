use super::project::append_directory;
use crate::{
    application::{APPLICATION, lifecycle::run_application},
    data_context::DATA_CONTEXT,
    domain::file_tree::FileTreeSource,
    event_bus::gui_event::GuiEvent,
    gui::main_window::{TreeRow, content_area::editor, file_tree::FileTree},
};
use gpui_kit::{Context, ScrollStrategy};
use std::path::{Path, PathBuf};

impl FileTree {
    pub(in crate::gui::main_window::content_area::file_tree) fn toggle_library_section(
        &mut self,
        source: FileTreeSource,
        cx: &mut Context<Self>,
    ) {
        self.select_library(None);
        let section = self
            .state
            .library_trees
            .get_mut(&source)
            .expect("library section");
        section.open = !section.open;
        self.rebuild_tree();
        cx.notify();
    }

    pub(in crate::gui::main_window::content_area::file_tree) fn select_library(
        &mut self,
        selection: Option<(FileTreeSource, PathBuf)>,
    ) {
        self.state.library_focused = true;
        self.state.library_selection = selection;
        self.state.project_selection.clear();
        self.state.active_selection = None;
    }

    pub(in crate::gui::main_window::content_area::file_tree) fn activate_library(
        &mut self,
        source: FileTreeSource,
        path: PathBuf,
        directory: bool,
        clicks: usize,
        cx: &mut Context<Self>,
    ) {
        if directory {
            let section = self
                .state
                .library_trees
                .get_mut(&source)
                .expect("library section");
            if !section.expanded.remove(&path) {
                section.expanded.insert(path.clone());
                self.load_library_directory(source, path, cx);
            }
            self.rebuild_tree();
            cx.notify();
        } else if clicks == 2 {
            self.send(GuiEvent::Editor(editor::Event::SelectLibraryFile(
                self.entry_file(&path),
            )));
        }
    }

    pub(in crate::gui::main_window::content_area::file_tree) fn refresh_libraries(
        &mut self,
        cx: &mut Context<Self>,
    ) {
        if !DATA_CONTEXT.has_project() {
            return;
        }
        for source in FileTreeSource::PACKAGES {
            let section = &self.state.library_trees[&source];
            let paths = section.open.then(|| section.expanded.clone());
            self.load_library_directory(source, PathBuf::new(), cx);
            for path in paths.into_iter().flatten() {
                self.load_library_directory(source, path, cx);
            }
        }
    }

    pub(in crate::gui::main_window::content_area::file_tree) fn load_library_directory(
        &mut self,
        source: FileTreeSource,
        path: PathBuf,
        cx: &mut Context<Self>,
    ) {
        let section = self
            .state
            .library_trees
            .get_mut(&source)
            .expect("library section");
        if !section.loading.insert(path.clone()) {
            return;
        }
        self.rebuild_tree();
        cx.notify();
        let directory = path.clone();
        cx.spawn(async move |view, cx| {
            let result = run_application(APPLICATION.project.load_tree_directory(source, directory)).await;
            let _ = view.update(cx, |this, cx| {
                this.state.library_trees.get_mut(&source).expect("library section").loading.remove(&path);
                if let Err(error) = result {
                    tracing::warn!(?source, path = %path.display(), %error, "library tree request failed");
                }
                this.rebuild_tree();
                cx.notify();
            });
        }).detach();
    }

    pub(super) fn append_libraries(&self, rows: &mut Vec<TreeRow>) {
        if !DATA_CONTEXT.has_project() {
            return;
        }
        for source in FileTreeSource::PACKAGES {
            let store = DATA_CONTEXT.file_tree(source);
            if !store.has_library_roots() {
                continue;
            }
            rows.push(TreeRow::LibrarySection(source));
            let section = &self.state.library_trees[&source];
            if section.open {
                let (_, snapshots) = store.snapshots();
                append_directory(
                    source,
                    Path::new(""),
                    1,
                    &snapshots,
                    &section.expanded,
                    &section.loading,
                    rows,
                );
            }
        }
    }

    pub(super) fn reveal_library(
        &mut self,
        source: FileTreeSource,
        path: PathBuf,
        cx: &mut Context<Self>,
    ) {
        let store = DATA_CONTEXT.file_tree(source);
        let Some(root) = store.library_root_for_path(&path) else {
            return;
        };
        self.select_library(Some((source, path.clone())));
        self.state.pending_library_reveal = Some((source, path.clone()));
        self.state
            .library_trees
            .get_mut(&source)
            .expect("library section")
            .open = true;
        let (_, snapshots) = store.snapshots();
        if path != root {
            for directory in path
                .parent()
                .into_iter()
                .flat_map(Path::ancestors)
                .take_while(|directory| directory.starts_with(&root))
            {
                self.state
                    .library_trees
                    .get_mut(&source)
                    .expect("library section")
                    .expanded
                    .insert(directory.to_owned());
                if !snapshots
                    .get(directory)
                    .is_some_and(|snapshot| snapshot.error.is_none())
                {
                    self.load_library_directory(source, directory.to_owned(), cx);
                }
            }
        }
        self.rebuild_tree();
        cx.notify();
    }

    pub(super) fn scroll_to_revealed_library(&mut self) {
        let Some((source, path)) = &self.state.pending_library_reveal else {
            return;
        };
        if let Some(index) = self.state.tree_rows.iter().position(|row| {
            matches!(row, TreeRow::Entry(entry, _, row_source) if &entry.relative_path == path && row_source == source)
        }) {
            self.state.project_tree_scroll.scroll_to_item(index, ScrollStrategy::Top);
            self.state.pending_library_reveal = None;
        }
    }
}
