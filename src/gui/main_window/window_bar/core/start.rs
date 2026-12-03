use super::super::*;
impl WindowBar {
    pub(in crate::gui) fn initialize(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.state
            .layout_subscriptions
            .push(cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    this.refresh_recent_projects(cx);
                    this.send(crate::event_bus::gui_event::GuiEvent::BottomPanel(
                        crate::gui::main_window::content_area::bottom_panel::Event::RefreshGit,
                    ));
                }
            }));
        self.state.window_bounds_subscription =
            Some(cx.observe_window_bounds(window, |this, window, cx| {
                this.record_window_bounds(window, cx);
                this.update_window_view(window, cx);
                cx.notify();
            }));
        self.state
            .window_diagnostics
            .borrow_mut()
            .bounds_changed(window);
        self.state.session_ready = true;
        self.send(crate::event_bus::gui_event::GuiEvent::FileTree(
            crate::gui::main_window::content_area::file_tree::Event::Initialize,
        ));
        self.send(crate::event_bus::gui_event::GuiEvent::Editor(
            crate::gui::main_window::content_area::editor::Event::Restore,
        ));
        self.send(crate::event_bus::gui_event::GuiEvent::BottomPanel(
            crate::gui::main_window::content_area::bottom_panel::Event::Initialize,
        ));
        self.refresh_recent_projects(cx);
        cx.spawn(async move |_, _| {
            if let Err(error) = crate::application::lifecycle::start_language_server().await {
                tracing::warn!(%error,"workspace language server startup failed");
            }
        })
        .detach();
    }
}
