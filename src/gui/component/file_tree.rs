use gpui_kit::{
    assets::IconName,
    component::{ActiveTheme as _, h_flex, scroll::Scrollbar},
    prelude::FluentBuilder as _,
    *,
};
use std::ops::Range;

use crate::domain::project::ProjectEntry;

pub(crate) fn entry_content(entry: &ProjectEntry, expanded: bool, dirty: bool, cx: &App) -> Div {
    let theme = cx.theme();
    let chevron = if expanded {
        IconName::ChevronDown
    } else {
        IconName::ChevronRight
    };
    h_flex()
        .min_w_0()
        .gap_1()
        .items_center()
        .child(
            div()
                .w(px(13.))
                .flex_shrink_0()
                .when(entry.is_directory && !entry.is_link, |slot| {
                    slot.child(super::icon::tinted(chevron, 13., theme.muted_foreground))
                }),
        )
        .child(super::project_icon::project_icon_with_package(
            &entry.relative_path,
            entry.is_directory,
            entry.is_code_package,
        ))
        .child(div().min_w_0().truncate().child(entry.name.clone()))
        .when(entry.is_link, |content| {
            content.child(
                div()
                    .flex_shrink_0()
                    .text_color(theme.muted_foreground)
                    .child("链接"),
            )
        })
        .when(dirty, |content| {
            content.child(super::icon::tinted(IconName::Circle, 9., theme.primary))
        })
}

pub(crate) fn rows(
    id: impl Into<ElementId>,
    count: usize,
    scroll: &UniformListScrollHandle,
    render: impl Fn(Range<usize>, &mut Window, &mut App) -> Vec<AnyElement> + 'static,
) -> UniformList {
    uniform_list(id, count, render)
        .with_sizing_behavior(ListSizingBehavior::Auto)
        .flex_1()
        .min_h_0()
        .min_w_0()
        .h_full()
        .track_scroll(scroll)
}

pub(crate) fn viewport(
    rows: impl IntoElement,
    scroll: &UniformListScrollHandle,
    on_wheel: impl Fn(&ScrollEvent, &mut App) + Clone + 'static,
) -> Div {
    let wheel = canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |_, hitbox, window, _| {
            window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture && hitbox.should_handle_scroll(window) {
                    on_wheel(event, cx);
                }
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full();

    h_flex()
        .relative()
        .flex_1()
        .min_h_0()
        .w_full()
        .items_stretch()
        .child(rows)
        .child(
            div()
                .id("file-tree-scrollbar")
                .relative()
                .h_full()
                .w(Scrollbar::width())
                .flex_shrink_0()
                .child(Scrollbar::vertical(scroll).viewport_from_layout()),
        )
        .child(wheel)
}

pub(crate) fn scroll_lines(
    scroll: &UniformListScrollHandle,
    count: usize,
    event: &ScrollEvent,
    cx: &mut App,
) -> bool {
    let Some(lines) = super::scroll::vertical_wheel_lines(event) else {
        return false;
    };
    if count == 0 {
        return false;
    }
    let (handle, row_height) = {
        let scroll = scroll.0.borrow();
        let Some(item_size) = scroll.last_item_size else {
            return false;
        };
        // The list reports the viewport size separately from its content size.
        (
            scroll.base_handle.clone(),
            item_size.contents.height / count as f32,
        )
    };
    let previous = handle.offset();
    let mut offset = previous;
    offset.y = (offset.y + row_height * lines).clamp((-handle.max_offset().y).min(px(0.)), px(0.));
    handle.set_offset(offset);
    cx.stop_propagation();
    if offset == previous {
        return false;
    }
    tracing::debug!(input_delta = ?event.delta, applied_lines = lines, row_height_px = f32::from(row_height), moved_px = f32::from(offset.y - previous.y), "file tree scrolled");
    true
}
