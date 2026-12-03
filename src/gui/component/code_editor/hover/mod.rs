mod core;
mod external;
mod popup;
mod ui;

use gpui_kit::component::input::EditorState;
use gpui_kit::{
    Bounds, Entity, EntityId, Global, HighlightStyle, Pixels, ScrollHandle, Subscription, Task,
    WeakEntity,
};
use std::{cell::Cell, collections::HashMap, ops::Range, path::PathBuf, rc::Rc};

pub(super) use external::{attach, dismiss, install_pointer, wrap};

#[derive(Default)]
struct HoverRegistry(HashMap<EntityId, Entity<EditorHover>>);
impl Global for HoverRegistry {}

pub(super) enum RenderedHoverSection {
    Code {
        text: String,
        highlights: Vec<(Range<usize>, HighlightStyle)>,
    },
    Text(String),
    Divider,
}

pub(super) struct ActiveHover {
    pub(super) anchor_range: Range<usize>,
    pub(super) word_range: Range<usize>,
    pub(super) sections: Vec<RenderedHoverSection>,
    pub(super) scroll: ScrollHandle,
}

pub(super) struct EditorHover {
    pub(super) editor: WeakEntity<EditorState>,
    pub(super) path: PathBuf,
    pub(super) active: Option<ActiveHover>,
    pub(super) pending_word: Option<Range<usize>>,
    pub(super) popup_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    pub(super) trigger_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    pub(super) generation: u64,
    pub(super) hide_generation: u64,
    pub(super) cancellation: Option<tokio::sync::watch::Sender<bool>>,
    pub(super) pending_task: Option<Task<()>>,
    pub(super) hide_task: Option<Task<()>>,
    pub(super) _subscriptions: Vec<Subscription>,
}

impl gpui_kit::Render for EditorHover {
    fn render(
        &mut self,
        _window: &mut gpui_kit::Window,
        cx: &mut gpui_kit::Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        use gpui_kit::IntoElement as _;

        let blocked = self.editor.upgrade().is_some_and(|editor| {
            super::completion::is_open(&editor, cx)
                || self
                    .active
                    .as_ref()
                    .is_some_and(|active| super::diagnostics::has_diagnostic_at(&editor, active.anchor_range.start, cx))
        });
        if self.active.is_none() || blocked {
            self.popup_bounds.set(None);
            self.trigger_bounds.set(None);
            return gpui_kit::Empty.into_any_element();
        }
        gpui_kit::deferred(popup::HoverPopup::new(
            cx.entity(),
            self.editor.clone(),
            self.popup_bounds.clone(),
            self.trigger_bounds.clone(),
        ))
        .with_priority(2)
        .into_any_element()
    }
}
