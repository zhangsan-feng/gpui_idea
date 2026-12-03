use crate::gui::main_window::content_area::file_tree::FileTree;
use gpui_kit::{Context, Window};

impl FileTree {
    pub(in crate::gui) fn open_file_search(
        &mut self,
        query: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(handle) = &self.state.search_window
            && handle.activate(query.as_deref(), cx).is_ok()
        {
            return;
        }
        match crate::gui::code_search_window::open(self.workspace.clone(), query, window, cx) {
            Ok(handle) => self.state.search_window = Some(handle),
            Err(error) => {
                tracing::warn!(%error, "code search window opening failed");
                self.send(crate::event_bus::gui_event::GuiEvent::BottomSidebar(
                    crate::gui::main_window::bottom_sidebar::Event::Notice(Some(format!(
                        "无法打开代码搜索窗口：{error:#}"
                    ))),
                ));
            }
        }
    }
}
