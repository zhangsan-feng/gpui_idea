mod core;
mod external;
mod popup;
mod ui;

use crate::application::editor::diagnostics::ResolvedDiagnostic;
use gpui_kit::component::input::{
    EditorState, OverviewRulerDecorationCollection, RangeDecorationCollection,
    TextDecorationCollection,
};
use gpui_kit::{
    Bounds, Entity, EntityId, Global, Pixels, ScrollHandle, Subscription, Task, WeakEntity,
};
use std::{cell::Cell, collections::HashMap, ops::Range, path::PathBuf, rc::Rc};

pub(super) use external::{attach, dismiss, has_diagnostic_at, install_pointer, wrap};

#[derive(Default)]
struct DiagnosticsRegistry(HashMap<EntityId, Entity<EditorDiagnostics>>);
impl Global for DiagnosticsRegistry {}

pub(super) struct HoverDiagnostic {
    pub(super) anchor_range: Range<usize>,
    pub(super) items: Vec<ResolvedDiagnostic>,
    pub(super) scroll: ScrollHandle,
}

pub(super) struct EditorDiagnostics {
    pub(super) editor: WeakEntity<EditorState>,
    pub(super) path: PathBuf,
    pub(super) wavy_decorations: TextDecorationCollection,
    pub(super) highlight_decorations: RangeDecorationCollection,
    pub(super) ruler_decorations: OverviewRulerDecorationCollection,
    pub(super) last_revision: u64,
    pub(super) last_dark: bool,
    pub(super) resolved: Vec<ResolvedDiagnostic>,
    pub(super) hover: Option<HoverDiagnostic>,
    pub(super) popup_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    pub(super) trigger_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    pub(super) hover_generation: u64,
    pub(super) hide_generation: u64,
    pub(super) hover_task: Option<Task<()>>,
    pub(super) hide_task: Option<Task<()>>,
    pub(super) sync_generation: u64,
    pub(super) sync_task: Option<Task<()>>,
    pub(super) _watch_task: Task<()>,
    pub(super) _subscriptions: Vec<Subscription>,
}

impl gpui_kit::Render for EditorDiagnostics {
    fn render(
        &mut self,
        _window: &mut gpui_kit::Window,
        cx: &mut gpui_kit::Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        use gpui_kit::IntoElement as _;

        let completion_open = self
            .editor
            .upgrade()
            .is_some_and(|editor| super::completion::is_open(&editor, cx));
        if self.hover.is_none() || completion_open {
            self.popup_bounds.set(None);
            self.trigger_bounds.set(None);
            return gpui_kit::Empty.into_any_element();
        }
        gpui_kit::deferred(popup::DiagnosticPopup::new(
            cx.entity(),
            self.editor.clone(),
            self.popup_bounds.clone(),
            self.trigger_bounds.clone(),
        ))
        .with_priority(2)
        .into_any_element()
    }
}
