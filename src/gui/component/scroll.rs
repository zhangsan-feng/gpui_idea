use gpui_kit::{
    Div, IntoElement, ParentElement as _, ScrollDelta, ScrollEvent, ScrollHandle, Styled as _,
    component::scroll::{Scrollbar, ScrollbarMode},
    div, rgb,
};
const VERTICAL_WHEEL_STEP_LINES: f32 = 5.;

/// Normalize discrete vertical wheels; leave touchpad and horizontal gestures native.
pub(crate) fn vertical_wheel_lines(event: &ScrollEvent) -> Option<f32> {
    let ScrollDelta::Lines(delta) = event.delta else {
        return None;
    };
    if delta.x != 0. || delta.y == 0. || !delta.y.is_finite() {
        return None;
    }
    Some(
        delta
            .y
            .clamp(-VERTICAL_WHEEL_STEP_LINES, VERTICAL_WHEEL_STEP_LINES),
    )
}

/// Shared five-line step for each discrete vertical wheel event.
pub(crate) fn vertical_wheel_step_lines(event: &ScrollEvent) -> Option<f32> {
    vertical_wheel_lines(event).map(|lines| lines.signum() * VERTICAL_WHEEL_STEP_LINES)
}

/// Wrap a vertical scroll viewport with an always-visible draggable scrollbar.
pub(crate) fn vertical_scroll_view(scroll: &ScrollHandle, content: impl IntoElement) -> Div {
    let dark = crate::data_context::DATA_CONTEXT
        .settings
        .snapshot()
        .general
        .appearance
        .theme
        == crate::domain::settings::ColorTheme::Dark;
    let thumb = if dark { 0x484f58 } else { 0xb8bdc9 };
    let hover_thumb = if dark { 0x6e7681 } else { 0x8c95a6 };
    let active_thumb = if dark { 0x8b949e } else { 0x6b7280 };
    div()
        .relative()
        .flex_1()
        .min_h_0()
        .min_w_0()
        .w_full()
        .overflow_hidden()
        .child(content)
        .child(
            Scrollbar::vertical(scroll)
                .mode(ScrollbarMode::Always)
                .styles(move |styles| {
                    styles
                        .thumb(move |style| style.bg(rgb(thumb)))
                        .thumb_hover(move |style| style.bg(rgb(hover_thumb)))
                        .thumb_active(move |style| style.bg(rgb(active_thumb)))
                }),
        )
}
