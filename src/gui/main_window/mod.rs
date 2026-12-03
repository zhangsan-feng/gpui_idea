pub(crate) mod content_area;
use content_area::{bottom_panel, editor, file_tree};
pub(crate) mod bottom_sidebar;
pub(crate) mod left_sidebar;
pub(crate) mod right_sidebar;
pub(crate) mod window_bar;

mod ui;

use crate::application::editor::shortcuts;
use gpui_kit::{
    AppContext as _, Context, Focusable as _, IntoElement, Render, Subscription, Window,
};

pub(super) use editor::{CloseAllDocuments, SaveDocument};

pub(super) use crate::domain::history::ToolWindow;
pub(super) use bottom_panel::TerminalTab;
pub(super) use editor::{ImagePreviewView, ProjectFile};
pub(super) use file_tree::{DraggedProjectEntry, FileTreeMenuAction, InlineFileEdit, TreeRow};
pub(super) use window_bar::ToolbarAction;

pub struct Workspace {
    pub(in crate::gui) editor: gpui_kit::Entity<editor::Editor>,
    pub(in crate::gui) file_tree: gpui_kit::Entity<file_tree::FileTree>,
    pub(in crate::gui) window_bar: gpui_kit::Entity<window_bar::WindowBar>,
    pub(in crate::gui) bottom_sidebar: gpui_kit::Entity<bottom_sidebar::BottomSidebar>,
    pub(in crate::gui) bottom_panel: gpui_kit::Entity<bottom_panel::BottomPanel>,
    pub(in crate::gui) left_sidebar: gpui_kit::Entity<left_sidebar::LeftSidebar>,
    pub(in crate::gui) right_sidebar: gpui_kit::Entity<right_sidebar::RightSidebar>,
    _search_shortcut: Subscription,
}
impl Workspace {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let parent = cx.weak_entity();
        let window_id = window.window_handle().window_id();
        let search_parent = parent.clone();
        // Keep project search available even before the workspace has a focused view.
        let search_shortcut = cx.intercept_keystrokes(move |event, window, cx| {
            if window.window_handle().window_id() != window_id
                || !shortcuts::is_project_search(&event.keystroke)
            {
                return;
            }
            let Some(workspace) = search_parent.upgrade() else {
                return;
            };
            let editor = workspace.read(cx).editor.read(cx);
            let query = editor
                .state
                .editors
                .get(&editor.state.selected_file)
                .map(|editor| editor.read(cx))
                .filter(|editor| editor.focus_handle(cx).is_focused(window))
                .and_then(shortcuts::project_search_query);
            cx.stop_propagation();
            crate::event_bus::EVENT_BUS.gui_event.send(
                workspace.entity_id(),
                crate::event_bus::gui_event::GuiEvent::WindowBar(window_bar::Event::ToolbarAction(
                    ToolbarAction::Search(query),
                )),
            );
        });
        let this = Self {
            editor: cx.new(|cx| editor::Editor::new(parent.clone(), window, cx)),
            file_tree: cx.new(|cx| file_tree::FileTree::new(parent.clone(), window, cx)),
            window_bar: cx.new(|cx| window_bar::WindowBar::new(parent.clone(), window, cx)),
            bottom_sidebar: cx
                .new(|cx| bottom_sidebar::BottomSidebar::new(parent.clone(), window, cx)),
            bottom_panel: cx.new(|cx| bottom_panel::BottomPanel::new(parent.clone(), window, cx)),
            left_sidebar: cx.new(|cx| left_sidebar::LeftSidebar::new(parent.clone(), window, cx)),
            right_sidebar: cx
                .new(|cx| right_sidebar::RightSidebar::new(parent.clone(), window, cx)),
            _search_shortcut: search_shortcut,
        };
        crate::event_bus::EVENT_BUS.gui_event.send(
            cx.entity().entity_id(),
            crate::event_bus::gui_event::GuiEvent::WindowBar(window_bar::Event::Initialize),
        );
        this
    }
}
impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let started = std::time::Instant::now();
        let diagnostics = self.window_bar.read(cx).state.window_diagnostics.clone();
        let child = self.render_view(window, cx).into_any_element();
        crate::gui::component::measured_element::MeasuredElement::new(
            child,
            started,
            move |times, window, cx| {
                diagnostics
                    .borrow_mut()
                    .record("workspace", times, window, cx)
            },
        )
    }
}
