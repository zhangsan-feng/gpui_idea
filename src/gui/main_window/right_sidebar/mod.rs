mod core;
mod rename;
mod ui;
use crate::gui::main_window::Workspace;
use crate::gui::main_window::ui::*;
use gpui_kit::component::{ResizableState, input::InputState};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

pub(crate) struct RightSidebar {
    workspace: WeakEntity<Workspace>,
    subscription: Option<Task<()>>,
    panel: Entity<TemporaryFilesPanel>,
    panel_open: bool,
    resize: Entity<ResizableState>,
}

pub(super) struct TemporaryFilesPanel {
    workspace: WeakEntity<Workspace>,
    files: Vec<PathBuf>,
    selection: HashSet<PathBuf>,
    focus: FocusHandle,
    busy: bool,
    error: Option<String>,
    rename: Option<InlineRename>,
}

struct InlineRename {
    source: PathBuf,
    input: Entity<InputState>,
    error: Option<String>,
    _subscription: Subscription,
}

impl RightSidebar {
    pub(super) fn new(
        workspace: WeakEntity<Workspace>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut refresh = crate::event_bus::EVENT_BUS
            .refresh_gui
            .subscribe(crate::event_bus::refresh_gui::GuiComponent::RightSidebar);
        let subscription = cx.spawn(async move |view, cx| {
            while refresh.changed().await.is_ok() {
                if view.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        });
        let panel = cx.new(|cx| TemporaryFilesPanel {
            workspace: workspace.clone(),
            files: Vec::new(),
            selection: HashSet::new(),
            focus: cx.focus_handle(),
            busy: false,
            error: None,
            rename: None,
        });
        Self {
            workspace,
            subscription: Some(subscription),
            panel,
            panel_open: false,
            resize: cx.new(|_| ResizableState::default()),
        }
    }

    pub(super) fn temporary_files_panel(
        &self,
    ) -> Option<(&Entity<TemporaryFilesPanel>, &Entity<ResizableState>)> {
        self.panel_open.then_some((&self.panel, &self.resize))
    }

    pub(in crate::gui) fn is_renaming_file(&self, path: &Path, cx: &App) -> bool {
        let panel = self.panel.read(cx);
        panel.busy
            && panel
                .rename
                .as_ref()
                .is_some_and(|rename| rename.source == path)
    }
}
impl Render for RightSidebar {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _ = &self.subscription;
        self.render_right_tool_bar(cx)
    }
}
