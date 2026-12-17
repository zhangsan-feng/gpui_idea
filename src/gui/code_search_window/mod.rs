mod core;
mod external;
mod ui;

use crate::domain::project::ContentSearchHit;
use crate::gui::main_window::Workspace;
pub(in crate::gui) use external::{SearchWindowHandle, open};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{
    AppContext as _, Context, Entity, IntoElement, Render, ScrollHandle, Subscription, WeakEntity,
    Window,
};

struct CodeSearchWindow {
    parent: WeakEntity<Workspace>,
    parent_window: gpui_kit::AnyWindowHandle,
    input: Entity<InputState>,
    replacement: Entity<InputState>,
    results_scroll: ScrollHandle,
    request: u64,
    search_cancel: Option<tokio::sync::watch::Sender<()>>,
    loading: bool,
    replacing: bool,
    replace_status: Option<(String, bool)>,
    results: Vec<ContentSearchHit>,
    truncated: bool,
    error: Option<String>,
    _subscriptions: Vec<Subscription>,
}

impl CodeSearchWindow {
    fn new(
        parent: WeakEntity<Workspace>,
        parent_window: gpui_kit::AnyWindowHandle,
        query: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let has_query = query.is_some();
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("输入要搜索的代码内容…")
                .default_value(query.unwrap_or_default())
        });
        let replacement =
            cx.new(|cx| InputState::new(window, cx).placeholder("替换为（留空可删除匹配）"));
        let subscriptions = vec![
            cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
                InputEvent::Change => {
                    this.replace_status = None;
                    this.search(cx);
                }
                InputEvent::PressEnter { .. } if !this.loading && !this.replacing => {
                    if let Some(result) = this.results.first().cloned() {
                        this.open_match(result.location, window, cx);
                    }
                }
                _ => {}
            }),
            cx.subscribe(&replacement, |_, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
        ];
        input.update(cx, |input, cx| input.focus(window, cx));
        let mut this = Self {
            parent,
            parent_window,
            input,
            replacement,
            results_scroll: ScrollHandle::new(),
            request: 0,
            search_cancel: None,
            loading: false,
            replacing: false,
            replace_status: None,
            results: Vec::new(),
            truncated: false,
            error: None,
            _subscriptions: subscriptions,
        };
        if has_query {
            this.search(cx);
        }
        this
    }
}

impl Render for CodeSearchWindow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use gpui_kit::ParentElement as _;
        crate::gui::component::tool_window::frame("代码内容搜索", true, cx)
            .child(self.render_view(cx))
    }
}
