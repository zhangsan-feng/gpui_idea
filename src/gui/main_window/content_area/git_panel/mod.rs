mod core;
mod external;
mod ui;

use crate::gui::main_window::ui::*;
use gpui_kit::component::input::{InputState, TextareaState};

struct State {
    git_message: Entity<TextareaState>,
    git_summary: Entity<InputState>,
    git_excluded: std::collections::HashSet<std::path::PathBuf>,
    git_input_subscriptions: Vec<Subscription>,
    git_busy: bool,
    git_create_window: Option<AnyWindowHandle>,
    git_create_window_opening: bool,
    git_feedback: Option<(bool, String)>,
    git_commit_result: Option<(bool, String)>,
    git_show_commit_result: bool,
    git_commit_running: bool,
    git_result_is_push: bool,
    git_commit_result_scroll: UniformListScrollHandle,
    git_diff_key: String,
    git_diff_title: String,
    git_diff_loading: bool,
    git_diff_request: u64,
    git_columns: Entity<gpui_kit::component::ResizableState>,
    git_changes_scroll: ScrollHandle,
    git_diff_scroll: UniformListScrollHandle,
    git_history_selected: bool,
    git_history_scroll: UniformListScrollHandle,
    git_history_files_scroll: ScrollHandle,
    git_history_columns: Entity<gpui_kit::component::ResizableState>,
    git_filter: Entity<InputState>,
    git_filter_subscription: Option<Subscription>,
    selected_git_commit: Option<String>,
    git_details_loading: bool,
    git_loading: bool,
}

pub(in crate::gui::main_window::content_area) struct GitPanel {
    state: State,
    workspace: WeakEntity<Workspace>,
}

fn init_component_data(window: &mut Window, cx: &mut App) -> State {
    State {
        git_message: cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(4)
                .placeholder("描述（可选）")
        }),
        git_summary: cx.new(|cx| InputState::new(window, cx).placeholder("摘要（必填）")),
        git_excluded: std::collections::HashSet::new(),
        git_input_subscriptions: Vec::new(),
        git_busy: false,
        git_create_window: None,
        git_create_window_opening: false,
        git_feedback: None,
        git_commit_result: None,
        git_show_commit_result: false,
        git_commit_running: false,
        git_result_is_push: false,
        git_commit_result_scroll: UniformListScrollHandle::new(),
        git_diff_key: String::new(),
        git_diff_title: String::new(),
        git_diff_loading: false,
        git_diff_request: 0,
        git_columns: cx.new(|_| gpui_kit::component::ResizableState::default()),
        git_changes_scroll: ScrollHandle::new(),
        git_diff_scroll: UniformListScrollHandle::new(),
        git_history_selected: false,
        git_history_scroll: UniformListScrollHandle::new(),
        git_history_files_scroll: ScrollHandle::new(),
        git_history_columns: cx.new(|_| gpui_kit::component::ResizableState::default()),
        git_filter: cx.new(|cx| InputState::new(window, cx).placeholder("搜索提交、作者或哈希")),
        git_filter_subscription: None,
        selected_git_commit: None,
        git_details_loading: false,
        git_loading: false,
    }
}

impl GitPanel {
    pub(in crate::gui::main_window::content_area) fn new(
        workspace: WeakEntity<Workspace>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut this = Self {
            state: init_component_data(window, cx),
            workspace,
        };
        this.start_subscribe(cx);
        this
    }

    fn start_subscribe(&mut self, cx: &mut Context<Self>) {
        self.state
            .git_input_subscriptions
            .push(cx.observe(&self.state.git_message, |_, _, cx| cx.notify()));
        self.state
            .git_input_subscriptions
            .push(cx.observe(&self.state.git_summary, |_, _, cx| cx.notify()));
        self.state.git_filter_subscription =
            Some(cx.observe(&self.state.git_filter, |_, _, cx| cx.notify()));
    }
}

impl Render for GitPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.render_git_panel(cx)
    }
}
