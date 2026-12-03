use super::{EditorHover, HoverRegistry};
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
    if !cx.has_global::<HoverRegistry>() {
        cx.set_global(HoverRegistry::default());
    }
    let dead: Vec<_> = cx
        .global::<HoverRegistry>()
        .0
        .iter()
        .filter(|(_, entry)| entry.read(cx).editor.upgrade().is_none())
        .map(|(id, _)| *id)
        .collect();
    for id in dead {
        cx.global_mut::<HoverRegistry>().0.remove(&id);
    }

    let entity = cx.new(|cx| {
        let events = cx.subscribe_in(
            editor,
            window,
            |this: &mut EditorHover, _, event: &InputEvent, _, cx| match event {
                InputEvent::Change | InputEvent::Blur => this.dismiss(cx),
                _ => {}
            },
        );
        EditorHover {
            editor: editor.downgrade(),
            path,
            active: None,
            pending_word: None,
            popup_bounds: Rc::new(Cell::new(None)),
            trigger_bounds: Rc::new(Cell::new(None)),
            generation: 0,
            hide_generation: 0,
            cancellation: None,
            pending_task: None,
            hide_task: None,
            _subscriptions: vec![events],
        }
    });

    let editor_id = editor.entity_id();
    cx.global_mut::<HoverRegistry>()
        .0
        .insert(editor_id, entity);
    cx.observe_release(editor, move |_, cx| {
        if cx.has_global::<HoverRegistry>() {
            cx.global_mut::<HoverRegistry>().0.remove(&editor_id);
        }
    })
    .detach();
}

pub(in crate::gui::component::code_editor) fn dismiss(editor: &Entity<EditorState>, cx: &mut App) {
    let entry = cx
        .try_global::<HoverRegistry>()
        .and_then(|registry| registry.0.get(&editor.entity_id()))
        .cloned();
    if let Some(entry) = entry {
        entry.update(cx, |this, cx| this.dismiss(cx));
    }
}

pub(in crate::gui::component::code_editor) fn wrap(
    editor: &Entity<EditorState>,
    content: impl IntoElement,
    cx: &App,
) -> Div {
    let Some(entry) = cx
        .try_global::<HoverRegistry>()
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
                let open = this.has_active();
                this.dismiss(cx);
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
        .try_global::<HoverRegistry>()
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
            move_entry.update(cx, |this, _| this.keep_open());
            return;
        }
        if event.modifiers.control
            || event.modifiers.alt
            || event.pressed_button.is_some()
            || super::super::completion::is_open(&move_editor, cx)
        {
            move_entry.update(cx, |this, cx| this.dismiss(cx));
            return;
        }
        if !move_hitbox.is_hovered(window) {
            move_entry.update(cx, |this, cx| this.schedule_dismiss(window, cx));
            return;
        }
        let offset = super::super::drop_position::glyph_offset_at_point(
            move_editor.read(cx),
            event.position,
        );
        if in_bridge && offset.is_none() {
            move_entry.update(cx, |this, _| this.keep_open());
            return;
        }
        move_entry.update(cx, |this, cx| {
            this.handle_pointer_offset(offset, window, cx)
        });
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
        if !in_popup && scroll_entry.read(cx).has_active() {
            scroll_entry.update(cx, |this, cx| this.dismiss(cx));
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
        if !in_popup && down_entry.read(cx).has_active() {
            down_entry.update(cx, |this, cx| this.dismiss(cx));
        }
    });
}
