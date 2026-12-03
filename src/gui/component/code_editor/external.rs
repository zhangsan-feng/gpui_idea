use super::core;
use anyhow::Result;
use gpui_kit::App;
use std::path::Path;

pub(crate) fn offset_at_point(
    editor: &gpui_kit::component::input::EditorState,
    pointer: gpui_kit::Point<gpui_kit::Pixels>,
) -> Option<usize> {
    super::drop_position::offset_at_point(editor, pointer)
}

pub(crate) fn glyph_offset_at_point(
    editor: &gpui_kit::component::input::EditorState,
    pointer: gpui_kit::Point<gpui_kit::Pixels>,
) -> Option<usize> {
    super::drop_position::glyph_offset_at_point(editor, pointer)
}

pub(crate) fn update_gutter(
    editor: &gpui_kit::Entity<gpui_kit::component::input::EditorState>,
    window: &mut gpui_kit::Window,
    cx: &mut App,
) {
    use gpui_kit::component::input::RopeExt as _;
    let width = core::gutter_decorations_width(editor.read(cx).text().lines_len(), window, cx);
    editor.update(cx, |state, cx| {
        state.set_gutter_decorations_width(width, cx)
    });
}

pub(crate) fn definition_pointer(
    editor: &gpui_kit::Entity<gpui_kit::component::input::EditorState>,
    hitbox: &gpui_kit::Hitbox,
    window: &mut gpui_kit::Window,
    cx: &mut App,
) {
    super::definition_cursor::install(editor, hitbox, window, cx);
}

pub(crate) fn diagnostics_pointer(
    editor: &gpui_kit::Entity<gpui_kit::component::input::EditorState>,
    hitbox: &gpui_kit::Hitbox,
    window: &mut gpui_kit::Window,
    cx: &mut App,
) {
    super::diagnostics::install_pointer(editor, hitbox, window, cx);
}

pub(crate) fn hover_pointer(
    editor: &gpui_kit::Entity<gpui_kit::component::input::EditorState>,
    hitbox: &gpui_kit::Hitbox,
    window: &mut gpui_kit::Window,
    cx: &mut App,
) {
    super::hover::install_pointer(editor, hitbox, window, cx);
}

pub(crate) fn init(cx: &mut App) -> Result<()> {
    crate::application::editor::shortcuts::bind_keys(cx);
    core::install(cx)
}

pub(crate) fn attach_completions(
    editor: &gpui_kit::Entity<gpui_kit::component::input::EditorState>,
    path: &Path,
    window: &mut gpui_kit::Window,
    cx: &mut App,
) {
    editor.update(cx, |state, cx| core::configure_gutter(state, window, cx));
    crate::application::editor::shortcuts::attach(editor, cx);
    super::highlights::attach(editor, path.to_owned(), window, cx);
    super::diagnostics::attach(editor, path.to_owned(), window, cx);
    super::hover::attach(editor, path.to_owned(), window, cx);
    super::completion::attach(
        editor,
        core::language_for_path(path),
        path.to_owned(),
        window,
        cx,
    );
}

pub(crate) fn completion_dropdown(
    editor: &gpui_kit::Entity<gpui_kit::component::input::EditorState>,
    content: impl gpui_kit::IntoElement,
    cx: &App,
) -> gpui_kit::Div {
    use gpui_kit::{ParentElement as _, Styled as _};

    let input = crate::application::editor::shortcuts::capture(
        gpui_kit::div()
            .size_full()
            .min_w_0()
            .min_h_0()
            .child(content),
        editor,
        cx,
    );
    let wrapped = super::completion::wrap(editor, input, cx);
    let wrapped = super::diagnostics::wrap(editor, wrapped, cx);
    super::hover::wrap(editor, wrapped, cx)
}

pub(crate) fn dismiss_completions(
    editor: &gpui_kit::Entity<gpui_kit::component::input::EditorState>,
    cx: &mut App,
) {
    super::completion::dismiss(editor, cx);
    super::diagnostics::dismiss(editor, cx);
    super::hover::dismiss(editor, cx);
}

pub(crate) fn language_for_path(path: &Path) -> &'static str {
    core::language_for_path(path)
}

pub(crate) fn language_label(path: &Path) -> &'static str {
    core::language_definition(path).map_or("纯文本", |language| language.label)
}
