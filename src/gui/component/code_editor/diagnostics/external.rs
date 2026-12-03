use super::{DiagnosticsRegistry, EditorDiagnostics, core::is_dark_theme};
use crate::application::editor::diagnostics;
use gpui_kit::{
    App, AppContext as _, DispatchPhase, Div, Entity, Hitbox, InteractiveElement as _, IntoElement,
    MouseDownEvent, MouseMoveEvent, ParentElement as _, ScrollEvent, Styled as _, Window,
    component::input::{EditorState, Escape, InputEvent},
    div,
};
use std::{cell::Cell, path::PathBuf, rc::Rc};

pub(in crate::gui::component::code_editor) fn attach(
    editor: &Entity<EditorState>,
    path: PathBuf,
    window: &mut Window,
    cx: &mut App,
) {
    if !cx.has_global::<DiagnosticsRegistry>() {
        cx.set_global(DiagnosticsRegistry::default());
    }
    let dead: Vec<_> = cx
        .global::<DiagnosticsRegistry>()
        .0
        .iter()
        .filter(|(_, entry)| entry.read(cx).editor.upgrade().is_none())
        .map(|(id, _)| *id)
        .collect();
    for id in dead {
        cx.global_mut::<DiagnosticsRegistry>().0.remove(&id);
    }

    let (wavy_decorations, highlight_decorations, ruler_decorations) =
        editor.update(cx, |state, cx| {
            (
                state.create_decorations_collection(vec![], cx),
                state.create_range_decorations_collection(vec![], cx),
                state.create_overview_ruler_decorations_collection(vec![], cx),
            )
        });

    let mut receiver = diagnostics::subscribe();
    let entity = cx.new(|cx| {
        let events = cx.subscribe_in(
            editor,
            window,
            |this: &mut EditorDiagnostics, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => this.on_document_change(window, cx),
                InputEvent::Blur => this.dismiss_hover(cx),
                _ => {}
            },
        );
        let observer = cx.observe(editor, |this: &mut EditorDiagnostics, _, cx| {
            this.check_theme_change(cx);
        });
        let watch_task = cx.spawn_in(window, async move |this, cx| {
            let _ = receiver.borrow_and_update();
            loop {
                if receiver.changed().await.is_err() {
                    break;
                }
                let _ = receiver.borrow_and_update();
                let updated = this.update(cx, |this, cx| {
                    this.refresh(false, cx);
                });
                if updated.is_err() {
                    break;
                }
            }
        });
        EditorDiagnostics {
            editor: editor.downgrade(),
            path,
            wavy_decorations,
            highlight_decorations,
            ruler_decorations,
            last_revision: u64::MAX,
            last_dark: is_dark_theme(),
            resolved: Vec::new(),
            hover: None,
            popup_bounds: Rc::new(Cell::new(None)),
            trigger_bounds: Rc::new(Cell::new(None)),
            hover_generation: 0,
            hide_generation: 0,
            hover_task: None,
            hide_task: None,
            sync_generation: 0,
            sync_task: None,
            _watch_task: watch_task,
            _subscriptions: vec![events, observer],
        }
    });
    entity.update(cx, |this, cx| this.refresh(true, cx));

    let editor_id = editor.entity_id();
    cx.global_mut::<DiagnosticsRegistry>()
        .0
        .insert(editor_id, entity);
    cx.observe_release(editor, move |_, cx| {
        if cx.has_global::<DiagnosticsRegistry>() {
            cx.global_mut::<DiagnosticsRegistry>().0.remove(&editor_id);
        }
    })
    .detach();
}

pub(in crate::gui::component::code_editor) fn dismiss(editor: &Entity<EditorState>, cx: &mut App) {
    let entry = cx
        .try_global::<DiagnosticsRegistry>()
        .and_then(|registry| registry.0.get(&editor.entity_id()))
        .cloned();
    if let Some(entry) = entry {
        entry.update(cx, |this, cx| this.dismiss_hover(cx));
    }
}

pub(in crate::gui::component::code_editor) fn has_diagnostic_at(
    editor: &Entity<EditorState>,
    offset: usize,
    cx: &App,
) -> bool {
    cx.try_global::<DiagnosticsRegistry>()
        .and_then(|registry| registry.0.get(&editor.entity_id()))
        .is_some_and(|entry| {
            let entry = entry.read(cx);
            entry.has_hover()
                || entry
                    .resolved
                    .iter()
                    .any(|item| item.range.start <= offset && offset < item.range.end)
        })
}

pub(in crate::gui::component::code_editor) fn wrap(
    editor: &Entity<EditorState>,
    content: impl IntoElement,
    cx: &App,
) -> Div {
    let Some(entry) = cx
        .try_global::<DiagnosticsRegistry>()
        .and_then(|registry| registry.0.get(&editor.entity_id()))
        .cloned()
    else {
        return div().size_full().min_w_0().min_h_0().child(content);
    };
    let escape = entry.clone();
    div()
        .size_full()
        .min_w_0()
        .min_h_0()
        .capture_action(move |_: &Escape, _, cx| {
            let handled = escape.update(cx, |this, cx| {
                let open = this.has_hover();
                this.dismiss_hover(cx);
                open
            });
            if handled {
                cx.stop_propagation();
            }
        })
        .child(content)
        .child(entry)
}

pub(in crate::gui::component::code_editor) fn install_pointer(
    editor: &Entity<EditorState>,
    hitbox: &Hitbox,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(entry) = cx
        .try_global::<DiagnosticsRegistry>()
        .and_then(|registry| registry.0.get(&editor.entity_id()))
        .cloned()
    else {
        return;
    };

    let move_editor = editor.clone();
    let move_hitbox = hitbox.clone();
    let move_entry = entry.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble {
            return;
        }
        let (in_popup, in_bridge) = {
            let state = move_entry.read(cx);
            let popup = state.popup_bounds.get();
            let trigger = state.trigger_bounds.get();
            let in_popup = popup.is_some_and(|bounds| bounds.contains(&event.position));
            let in_bridge = match (trigger, popup) {
                (Some(trigger), Some(popup)) => {
                    let corridor = trigger.union(&popup);
                    let pad = gpui_kit::px(6.);
                    event.position.x >= corridor.left() - pad
                        && event.position.x <= corridor.right() + pad
                        && event.position.y >= corridor.top() - pad
                        && event.position.y <= corridor.bottom() + pad
                }
                _ => false,
            };
            (in_popup, in_bridge)
        };
        if in_popup {
            move_entry.update(cx, |this, _| this.keep_hover_open());
            return;
        }
        if event.modifiers.control
            || event.modifiers.alt
            || event.pressed_button.is_some()
            || super::super::completion::is_open(&move_editor, cx)
        {
            move_entry.update(cx, |this, cx| this.dismiss_hover(cx));
            return;
        }
        if !move_hitbox.is_hovered(window) {
            move_entry.update(cx, |this, cx| this.schedule_dismiss_hover(window, cx));
            return;
        }
        if move_entry.read(cx).resolved.is_empty() {
            return;
        }
        let offset = super::super::drop_position::glyph_offset_at_point(
            move_editor.read(cx),
            event.position,
        );
        if in_bridge && offset.is_none() {
            move_entry.update(cx, |this, _| this.keep_hover_open());
            return;
        }
        move_entry.update(cx, |this, cx| this.update_hover(offset, window, cx));
    });

    let scroll_entry = entry.clone();
    window.on_mouse_event(move |event: &ScrollEvent, phase, _, cx| {
        if phase != DispatchPhase::Capture {
            return;
        }
        let in_popup = scroll_entry
            .read(cx)
            .popup_bounds
            .get()
            .is_some_and(|bounds| bounds.contains(&event.position));
        if !in_popup && scroll_entry.read(cx).has_hover() {
            scroll_entry.update(cx, |this, cx| this.dismiss_hover(cx));
        }
    });

    let down_entry = entry;
    window.on_mouse_event(move |event: &MouseDownEvent, phase, _, cx| {
        if phase != DispatchPhase::Capture {
            return;
        }
        let in_popup = down_entry
            .read(cx)
            .popup_bounds
            .get()
            .is_some_and(|bounds| bounds.contains(&event.position));
        if !in_popup && down_entry.read(cx).has_hover() {
            down_entry.update(cx, |this, cx| this.dismiss_hover(cx));
        }
    });
}
