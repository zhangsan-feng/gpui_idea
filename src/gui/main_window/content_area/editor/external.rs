use super::*;
impl Editor {
    pub(super) fn is_renaming_temporary_file(&self, file: &ProjectFile, cx: &App) -> bool {
        self.workspace.upgrade().is_some_and(|workspace| {
            workspace
                .read(cx)
                .right_sidebar
                .read(cx)
                .is_renaming_file(&file.path(DATA_CONTEXT.project_root()), cx)
        })
    }

    pub(super) fn send(&self, event: crate::event_bus::gui_event::GuiEvent) {
        crate::event_bus::EVENT_BUS
            .gui_event
            .send(self.workspace.entity_id(), event);
    }

    pub(super) fn peer_file_tree(
        &self,
        cx: &App,
    ) -> Entity<crate::gui::main_window::content_area::file_tree::FileTree> {
        self.workspace
            .upgrade()
            .expect("workspace alive while component is mounted")
            .read(cx)
            .file_tree
            .clone()
    }
    pub(super) fn peer_window_bar(
        &self,
        cx: &App,
    ) -> Entity<crate::gui::main_window::window_bar::WindowBar> {
        self.workspace
            .upgrade()
            .expect("workspace alive while component is mounted")
            .read(cx)
            .window_bar
            .clone()
    }
}

impl Editor {
    pub(in crate::gui) fn restore(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(session) = DATA_CONTEXT.startup().session.clone() {
            for path in &session.open_files {
                self.select_file(ProjectFile::for_path(path), window, cx);
            }
            if let Some(active) = session
                .active_file
                .filter(|active| session.open_files.contains(active))
            {
                self.select_file(ProjectFile::for_path(&active), window, cx);
            }
        } else if let Some(path) = DATA_CONTEXT.startup().initial_file.clone() {
            self.select_file(ProjectFile(path), window, cx);
        }
    }
}
