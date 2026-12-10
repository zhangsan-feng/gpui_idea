use super::{
    DuplicateLine, FormatCode, OccurrenceSelection, OccurrenceSelections, SaveDocument,
    SelectNextOccurrence, ShowCodeCompletions, editing,
};
use gpui_kit::{
    App, AppContext as _, Div, Entity, Focusable as _, InteractiveElement as _, KeyBinding,
    Keystroke, Modifiers, MouseButton,
    component::input::{Cut, EditorState, Escape, Outdent, OutdentInline},
};

pub(crate) fn bind_keys(cx: &mut App) {
    let editor = Some("Input && mode == editor");
    cx.bind_keys([
        KeyBinding::new("ctrl-d", DuplicateLine, editor),
        KeyBinding::new("alt-enter", ShowCodeCompletions, editor),
        KeyBinding::new("alt-j", SelectNextOccurrence, editor),
        KeyBinding::new("ctrl-s", SaveDocument, Some("Workspace")),
        KeyBinding::new("ctrl-alt-l", FormatCode, Some("Workspace")),
    ]);
}

pub(crate) fn is_project_search(keystroke: &Keystroke) -> bool {
    keystroke.key.eq_ignore_ascii_case("r")
        && keystroke.modifiers
            == (Modifiers {
                control: true,
                shift: true,
                ..Modifiers::default()
            })
}

pub(crate) fn project_search_query(editor: &EditorState) -> Option<String> {
    let selection = editor.selected_text();
    let query = selection.to_string();
    (!query.trim().is_empty() && !query.contains(['\r', '\n'])).then_some(query)
}

pub(crate) fn attach(editor: &Entity<EditorState>, cx: &mut App) {
    if !cx.has_global::<OccurrenceSelections>() {
        cx.set_global(OccurrenceSelections::default());
    }
    let id = editor.entity_id();
    let state = cx.new(|cx| {
        cx.observe(editor, |state: &mut OccurrenceSelection, editor, cx| {
            state.clear_if_changed(editor.read(cx));
        })
        .detach();
        OccurrenceSelection::default()
    });
    cx.global_mut::<OccurrenceSelections>().0.insert(id, state);
    cx.observe_release(editor, move |_, cx| {
        cx.global_mut::<OccurrenceSelections>().0.remove(&id);
    })
    .detach();
}

pub(crate) fn capture(wrapper: Div, editor: &Entity<EditorState>, cx: &App) -> Div {
    let occurrences = cx.global::<OccurrenceSelections>().0[&editor.entity_id()].clone();
    let mouse_occurrences = occurrences.clone();
    let escape_occurrences = occurrences.clone();
    let outdent = editor.clone();
    let outdent_inline = editor.clone();
    let cut = editor.clone();
    let duplicate = editor.clone();
    let select = editor.clone();
    #[cfg(windows)]
    let wrapper = super::paste::capture_paste(wrapper, editor);
    wrapper
        .capture_any_mouse_down(move |event, _, cx| {
            if event.button == MouseButton::Left {
                mouse_occurrences.update(cx, |state, _| state.matches = None);
            }
        })
        .capture_action(move |_: &Escape, _, cx| {
            escape_occurrences.update(cx, |state, _| state.matches = None);
        })
        .capture_action(move |_: &OutdentInline, window, cx| {
            if !outdent_inline.read(cx).focus_handle(cx).is_focused(window) {
                return;
            }
            if outdent_inline.update(cx, |state, cx| editing::outdent(state, window, cx)) {
                cx.stop_propagation();
            }
        })
        .capture_action(move |_: &Outdent, window, cx| {
            if !outdent.read(cx).focus_handle(cx).is_focused(window) {
                return;
            }
            if outdent.update(cx, |state, cx| editing::outdent(state, window, cx)) {
                cx.stop_propagation();
            }
        })
        .capture_action(move |_: &Cut, window, cx| {
            if !cut.read(cx).focus_handle(cx).is_focused(window) {
                return;
            }
            // Let the component perform the cut and record undo.
            cut.update(cx, editing::select_line_for_cut);
        })
        .capture_action(move |_: &DuplicateLine, window, cx| {
            if !duplicate.read(cx).focus_handle(cx).is_focused(window) {
                return;
            }
            duplicate.update(cx, |state, cx| editing::duplicate_line(state, window, cx));
            cx.stop_propagation();
        })
        .capture_action(move |_: &SelectNextOccurrence, window, cx| {
            if !select.read(cx).focus_handle(cx).is_focused(window) {
                return;
            }
            occurrences.update(cx, |occurrences, cx| {
                select.update(cx, |editor, cx| occurrences.select_next(editor, cx));
            });
            cx.stop_propagation();
        })
}
