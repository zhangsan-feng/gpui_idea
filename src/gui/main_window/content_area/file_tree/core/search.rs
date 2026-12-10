use crate::gui::main_window::content_area::file_tree::FileTree;
use gpui_kit::{Context, Window};

impl FileTree {
    pub(in crate::gui) fn open_file_search(
        &mut self,
        query: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.state.search_window_opening {
            if query.is_some() {
                self.state.pending_search_query = query;
            }
            return;
        }
        if let Some(handle) = &self.state.search_window
            && handle.activate(query.as_deref(), cx).is_ok()
        {
            return;
        }
        self.state.search_window_opening = true;
        let opening =
            crate::gui::code_search_window::open(self.workspace.clone(), query, window, cx);
        cx.spawn(async move |this, cx| {
            let result = opening.await;
            let _ = this.update(cx, |this, cx| {
                this.state.search_window_opening = false;
                let query = this.state.pending_search_query.take();
                match result {
                    Ok(handle) => {
                        if let Some(query) = query {
                            let _ = handle.activate(Some(&query), cx);
                        }
                        this.state.search_window = Some(handle);
                    }
                    Err(error) => {
                        tracing::warn!(%error, "code search window opening failed");
                        this.send(crate::event_bus::gui_event::GuiEvent::BottomSidebar(
                            crate::gui::main_window::bottom_sidebar::Event::Notice(Some(format!(
                                "无法打开代码搜索窗口：{error:#}"
                            ))),
                        ));
                    }
                }
            });
        })
        .detach();
    }
}
