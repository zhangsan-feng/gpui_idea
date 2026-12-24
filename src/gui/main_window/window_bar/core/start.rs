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
                    cx.spawn(async move |_, _| {
                        if let Err(error) = crate::application::lifecycle::mark_window_active().await
                        {
                            tracing::debug!(%error, "window activation timestamp update failed");
                        }
                    })
                    .detach();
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
        if let Some(mut receiver) = crate::application::lifecycle::take_external_file_receiver() {
            self.state.external_file_task = Some(cx.spawn_in(window, async move |view, cx| {
                while let Some(path) = receiver.recv().await {
                    if view
                        .update(cx, |this, _| {
                            this.send(crate::event_bus::gui_event::GuiEvent::Editor(
                                crate::gui::main_window::content_area::editor::Event::OpenExternalFile(
                                    path,
                                ),
                            ));
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            }));
        }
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
