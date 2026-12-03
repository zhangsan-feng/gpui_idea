use super::EditorHover;
use gpui_kit::{component::input::EditorState, *};
use std::{cell::Cell, rc::Rc};

const EDGE_MARGIN: Pixels = px(10.);
const ANCHOR_GAP: Pixels = px(3.);
const MAX_POPUP_WIDTH: Pixels = px(640.);
const MIN_POPUP_WIDTH: Pixels = px(260.);
const MAX_POPUP_HEIGHT: Pixels = px(360.);
const FOOTER_HEIGHT: Pixels = px(26.);
const BORDER_TOTAL: Pixels = px(2.);

pub(super) struct HoverPopup {
    hover: Entity<EditorHover>,
    editor: WeakEntity<EditorState>,
    popup_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    trigger_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    content: Option<AnyElement>,
}

impl HoverPopup {
    pub(super) fn new(
        hover: Entity<EditorHover>,
        editor: WeakEntity<EditorState>,
        popup_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
        trigger_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    ) -> Self {
        Self {
            hover,
            editor,
            popup_bounds,
            trigger_bounds,
            content: None,
        }
    }
}

impl Element for HoverPopup {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (window.request_layout(Style::default(), [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(editor) = self.editor.upgrade() else {
            self.popup_bounds.set(None);
            self.trigger_bounds.set(None);
            return;
        };
        let Some(anchor_range) = self
            .hover
            .read(cx)
            .active
            .as_ref()
            .map(|active| active.anchor_range.clone())
        else {
            self.popup_bounds.set(None);
            self.trigger_bounds.set(None);
            return;
        };
        let trigger = {
            let state = editor.read(cx);
            let text = state.text();
            if anchor_range.start > text.len()
                || anchor_range.end > text.len()
                || !text.is_char_boundary(anchor_range.start)
                || !text.is_char_boundary(anchor_range.end)
            {
                None
            } else {
                state.range_to_bounds(&anchor_range)
            }
        };
        let Some(trigger) = trigger else {
            self.popup_bounds.set(None);
            self.trigger_bounds.set(None);
            return;
        };

        let viewport = window.viewport_size();
        let max_width = MAX_POPUP_WIDTH
            .min((viewport.width - EDGE_MARGIN * 2.).max(MIN_POPUP_WIDTH))
            .max(MIN_POPUP_WIDTH);
        let max_height = MAX_POPUP_HEIGHT
            .min((viewport.height - EDGE_MARGIN * 2.).max(px(140.)))
            .max(px(140.));
        let max_body_height = (max_height - FOOTER_HEIGHT - BORDER_TOTAL).max(px(80.));

        // Pass 1: measure natural wrapped content height within max_width.
        let mut probe = self
            .hover
            .update(cx, |this, cx| this.measure_body(max_width - BORDER_TOTAL, cx));
        let probe_size = probe.layout_as_root(
            Size {
                width: AvailableSpace::Definite(max_width - BORDER_TOTAL),
                height: AvailableSpace::MaxContent,
            },
            window,
            cx,
        );
        let width = (probe_size.width + BORDER_TOTAL)
            .max(MIN_POPUP_WIDTH)
            .min(max_width);
        let scrollable = probe_size.height > max_body_height + px(1.);
        let body_height = probe_size.height.min(max_body_height).max(px(36.));
        let height = body_height + FOOTER_HEIGHT + BORDER_TOTAL;

        // Pass 2: build the final card with definite width and body height so
        // wrapped text never clips and the vertical scrollbar tracks accurately.
        let mut content = self.hover.update(cx, |this, cx| {
            this.hover_card(width, body_height, FOOTER_HEIGHT, scrollable, cx)
        });
        let final_size = content.layout_as_root(
            Size {
                width: AvailableSpace::Definite(width),
                height: AvailableSpace::Definite(height),
            },
            window,
            cx,
        );

        let x = trigger
            .left()
            .min((viewport.width - final_size.width - EDGE_MARGIN).max(EDGE_MARGIN))
            .max(EDGE_MARGIN);
        let below_y = trigger.bottom() + ANCHOR_GAP;
        let above_y = trigger.top() - final_size.height - ANCHOR_GAP;
        let y = if below_y + final_size.height <= viewport.height - EDGE_MARGIN {
            below_y
        } else if above_y >= EDGE_MARGIN {
            above_y
        } else if viewport.height - trigger.bottom() >= trigger.top() {
            (viewport.height - final_size.height - EDGE_MARGIN).max(EDGE_MARGIN)
        } else {
            EDGE_MARGIN
        };

        let origin = point(x, y);
        content.prepaint_at(origin, window, cx);
        self.trigger_bounds.set(Some(trigger));
        self.popup_bounds.set(Some(Bounds {
            origin,
            size: final_size,
        }));
        self.content = Some(content);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(content) = &mut self.content {
            content.paint(window, cx);
        }
    }
}

impl IntoElement for HoverPopup {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}
