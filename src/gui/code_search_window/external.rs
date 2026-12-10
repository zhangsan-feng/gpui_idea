use super::CodeSearchWindow;
use crate::gui::component::tool_window::{self, ToolWindowOptions};
use crate::gui::main_window::Workspace;
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, AsyncApp, Task, WeakEntity, Window, px, size,
};

pub(in crate::gui) struct SearchWindowHandle {
    window: AnyWindowHandle,
    view: WeakEntity<CodeSearchWindow>,
}

impl SearchWindowHandle {
    pub(in crate::gui) fn activate(&self, query: Option<&str>, cx: &mut App) -> anyhow::Result<()> {
        self.window.update(cx, |_, window, cx| {
            window.activate_window();
            if let (Some(query), Some(view)) = (query, self.view.upgrade()) {
                view.update(cx, |view, cx| view.set_query(query, window, cx));
            }
        })
    }
}

pub(in crate::gui) fn open(
    parent: WeakEntity<Workspace>,
    query: Option<String>,
    window: &Window,
    cx: &mut App,
) -> Task<anyhow::Result<SearchWindowHandle>> {
    let parent_window = window.window_handle();
    let title_height = crate::gui::component::operation_title_bar::HEIGHT;
    let options = ToolWindowOptions::new("代码内容搜索", size(px(780.), px(500. - title_height)))
        .resizable(size(px(560.), px(360. - title_height)));
    let opening = tool_window::open(options, window, cx, move |window, cx| {
        cx.new(|cx| CodeSearchWindow::new(parent, parent_window, query, window, cx))
    });
    cx.spawn(async move |_: &mut AsyncApp| {
        let (window, view) = opening.await?;
        tracing::info!("code search window opened");
        Ok(SearchWindowHandle {
            window,
            view: view.downgrade(),
        })
    })
}
