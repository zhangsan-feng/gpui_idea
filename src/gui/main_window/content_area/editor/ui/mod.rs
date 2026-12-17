use super::*;
use crate::gui::main_window::content_area::editor::Editor;
use crate::gui::main_window::ui::*;
use gpui_kit::component::{input::Editor as CodeEditor, menu::ContextMenuExt};
use gpui_kit::component::{
    resizable::{h_resizable, resizable_panel},
    tooltip::Tooltip,
};
use std::cell::Cell;

mod empty;
mod guides;
mod gutter;
mod image_preview;
mod link_cursor;
mod markdown;
mod menu;
mod selection;
mod tabs;

const TAB_HEIGHT: f32 = WORKBENCH_HEADER_HEIGHT - TAB_SCROLLBAR_HEIGHT - 1.;
const TAB_SCROLLBAR_HEIGHT: f32 = 4.;
const TAB_TEXT: u32 = 0xd65360;
const SOURCE_TAB_TEXT: u32 = 0x2563eb;
const SOURCE_TAB_BG: u32 = 0xfff7e6;
const SOURCE_TAB_HOVER: u32 = 0xffefcc;
const TAB_CLOSE_ICON: u32 = 0xaaaabb;
const TAB_HOVER: u32 = 0xf7f7fa;

impl Editor {
    pub(in crate::gui) fn render_editor(
        &self,
        window: &mut Window,
        cx: &mut Context<Editor>,
    ) -> Div {
        let editor = v_flex()
            .size_full()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .on_action(cx.listener(|this, _: &super::RunEditorFile, _, cx| {
                this.run_current_file(cx);
            }))
            .on_action(cx.listener(|this, _: &super::RevealEditorFile, _, cx| {
                this.reveal_current_file(cx);
            }))
            .on_action(
                cx.listener(|this, _: &super::CopyEditorProjectPath, _, cx| {
                    this.copy_current_path(false, cx);
                }),
            )
            .on_action(
                cx.listener(|this, _: &super::CopyEditorAbsolutePath, _, cx| {
                    this.copy_current_path(true, cx);
                }),
            )
            .bg(crate::component::appearance::background(EDITOR_BG));
        if self.state.open_files.is_empty() {
            if !DATA_CONTEXT.has_project() {
                return editor.child(self.empty_workspace(cx));
            }
            return editor
                .bg(crate::component::appearance::background(PANEL_BG))
                .child(self.empty_editor());
        }
        let left = self.render_editor_pane(EditorSide::Left, window, cx);
        let Some(split) = &self.state.split else {
            return editor.child(left);
        };
        let right = self.render_editor_pane(EditorSide::Right, window, cx);
        editor.child(
            div().flex_1().min_w_0().min_h_0().overflow_hidden().child(
                h_resizable("editor-split-columns")
                    .with_state(&split.resize)
                    .child(
                        resizable_panel()
                            .size_range(px(140.)..Pixels::MAX)
                            .child(left),
                    )
                    .child(
                        resizable_panel()
                            .size_range(px(140.)..Pixels::MAX)
                            .child(right),
                    ),
            ),
        )
    }

    fn render_editor_pane(
        &self,
        side: EditorSide,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let pane = v_flex()
            .id(match side {
                EditorSide::Left => "editor-left",
                EditorSide::Right => "editor-right",
            })
            .size_full()
            .min_w_0()
            .min_h_0()
            .overflow_hidden();
        let Some(file) = self.selected_in(side) else {
            return pane.child(self.empty_split_pane(side, cx));
        };
        let activate = file.clone();
        let has_text_input = self.state.editors.contains_key(file)
            && self.markdown_mode(file) != Some(MarkdownMode::Rendered);
        pane.child(self.editor_tabs(side, file, cx))
            .when(
                self.state.split.is_some() && self.markdown_mode(file).is_some(),
                |pane| pane.child(self.markdown_toolbar(file, true, cx)),
            )
            .child(
                div()
                    .id("editor-pane-content")
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .overflow_hidden()
                    .when(!has_text_input, |content| {
                        content.track_focus(self.pane_focus(side))
                    })
                    .capture_any_mouse_down(cx.listener(
                        move |this, _: &MouseDownEvent, window, cx| {
                            let switched_pane = this.state.selected_file != activate;
                            this.activate_visible_file(&activate, cx);
                            if switched_pane && this.state.selected_file == activate {
                                this.focus_file(&activate, window, cx);
                            }
                        },
                    ))
                    .child(self.render_pane_document(side, file, window, cx)),
            )
    }

    fn empty_split_pane(&self, side: EditorSide, cx: &Context<Self>) -> impl IntoElement {
        v_flex()
            .id("empty-editor-pane")
            .flex_1()
            .min_w_0()
            .min_h_0()
            .items_center()
            .justify_center()
            .gap_2()
            .text_color(crate::component::appearance::foreground(MUTED))
            .child("将标签拖到此处")
            .child(
                crate::gui::component::controls::icon_button("close-empty-editor-pane", 28., 26.)
                    .rounded_sm()
                    .cursor_pointer()
                    .hover(|style| style.bg(crate::component::appearance::background(TAB_HOVER)))
                    .tooltip(|window, cx| Tooltip::new("关闭空编辑栏").build(window, cx))
                    .child(icon(IconName::X, 14., MUTED))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.close_empty_pane(side, window, cx)
                    })),
            )
            .drag_over::<DraggedEditorTab>(|style, _, _, _| {
                style.bg(crate::component::appearance::background(TAB_HOVER))
            })
            .on_drop(
                cx.listener(move |this, tab: &DraggedEditorTab, window, cx| {
                    cx.stop_propagation();
                    this.open_tab_on_side(&tab.file, side, window, cx);
                }),
            )
    }

    fn render_pane_document(
        &self,
        side: EditorSide,
        file: &ProjectFile,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut editor = v_flex().size_full().min_h_0().min_w_0().overflow_hidden();
        if crate::domain::image_preview::PreviewImageFormat::for_path(file.relative_path())
            .is_some()
        {
            return editor.child(self.render_image_preview(file, cx));
        }
        if let Some(document) = self.document_for(file) {
            if let Some(error) = &document.save_error {
                editor = editor.child(
                    div()
                        .px_3()
                        .py_2()
                        .border_b_1()
                        .border_color(crate::component::appearance::border(0xf5c2b8))
                        .text_size(crate::gui::component::appearance::ui_text_size(12.))
                        .text_color(crate::component::appearance::foreground(0xb42318))
                        .bg(crate::component::appearance::background(0xfff0ec))
                        .child(format!("自动保存已暂停：{error}。可按 Ctrl+S 重试。")),
                );
            }
        }
        if let Some(state) = self.state.editors.get(file) {
            let mode = self.markdown_mode(file);
            if mode == Some(MarkdownMode::Rendered) {
                return editor.child(
                    h_flex()
                        .flex_1()
                        .min_h_0()
                        .min_w_0()
                        .overflow_hidden()
                        .child(self.render_markdown(file, state, window, cx)),
                );
            }
            crate::gui::component::code_editor::update_gutter(state, window, cx);
            let editor_font = crate::component::appearance::editor_font();
            let editor_size = crate::component::appearance::editor_font_size();
            let line_height = crate::component::appearance::editor_line_height(
                editor_font.clone(),
                editor_size,
                cx,
            );
            let started = std::time::Instant::now();
            let input = CodeEditor::new(state)
                // Keep the input's caret/selection handling, render the shared popup below.
                .context_menu(|_, _, _| gpui_kit::component::native_menu::NativeMenu::new())
                .aria_label(file.relative_path().to_string_lossy().into_owned())
                .appearance(false)
                .bordered(false)
                .readonly(
                    self.peer_window_bar(cx).read(cx).state.closing
                        || self.state.loading_files.contains(file)
                        || self.state.external_source_files.contains(file)
                        || self.is_renaming_temporary_file(file, cx)
                        || self
                            .peer_file_tree(cx)
                            .read(cx)
                            .state
                            .file_operation_running
                        || self
                            .peer_file_tree(cx)
                            .read(cx)
                            .state
                            .moving_path
                            .as_ref()
                            .is_some_and(|source| file.relative_path().starts_with(source)),
                )
                .h(relative(1.))
                .w_full()
                .font_family(editor_font)
                .font_features(crate::component::appearance::editor_font_features())
                .font_weight(FontWeight::NORMAL)
                .line_height(line_height)
                .text_color(crate::component::appearance::themed(
                    "editor.foreground",
                    crate::component::appearance::foreground(TEXT),
                ))
                .text_size(editor_size);
            let source = div()
                .h_full()
                .relative()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .overflow_hidden()
                .capture_action({
                    let state = state.clone();
                    move |_: &gpui_kit::component::input::Search, _, cx| {
                        state.update(cx, |state, cx| state.open_search(true, cx));
                        cx.stop_propagation();
                    }
                })
                .child(
                    crate::gui::component::measured_element::MeasuredElement::new(
                        crate::component::code_editor::completion_dropdown(state, input, cx)
                            .into_any_element(),
                        started,
                        {
                            let diagnostics = self
                                .peer_window_bar(cx)
                                .read(cx)
                                .state
                                .window_diagnostics
                                .clone();
                            move |times, window, cx| {
                                diagnostics.borrow_mut().record("editor", times, window, cx)
                            }
                        },
                    ),
                )
                .child(self.gutter_separator(state))
                .child(self.editor_pointer_handler(file, state, window, cx))
                .when(mode.is_some(), |source| {
                    self.markdown_drop_target(file, source, true, cx)
                })
                .context_menu(self.editor_context_menu(file, state, cx));
            if mode == Some(MarkdownMode::Preview) {
                let resize = match (&self.state.split, side) {
                    (Some(split), EditorSide::Right) => &split.right_markdown_resize,
                    _ => &self.state.markdown_resize,
                };
                let minimum = if self.state.split.is_some() {
                    px(64.)
                } else {
                    px(160.)
                };
                editor.child(
                    div().flex_1().min_h_0().min_w_0().overflow_hidden().child(
                        gpui_kit::component::resizable::h_resizable("markdown-preview-columns")
                            .with_state(resize)
                            .child(
                                gpui_kit::component::resizable::resizable_panel()
                                    .size_range(minimum..Pixels::MAX)
                                    .child(source),
                            )
                            .child(
                                gpui_kit::component::resizable::resizable_panel()
                                    .size_range(minimum..Pixels::MAX)
                                    .child(self.render_markdown(file, state, window, cx)),
                            ),
                    ),
                )
            } else {
                editor.child(source)
            }
        } else {
            editor.child(
                div()
                    .px_3()
                    .py_2()
                    .text_size(crate::gui::component::appearance::ui_text_size(12.))
                    .text_color(crate::component::appearance::foreground(MUTED))
                    .child(
                        self.state
                            .load_errors
                            .get(file)
                            .cloned()
                            .unwrap_or_else(|| "正在打开文件…".into()),
                    ),
            )
        }
    }

    fn editor_pointer_handler(
        &self,
        file: &ProjectFile,
        state: &Entity<gpui_kit::component::input::EditorState>,
        window: &mut Window,
        cx: &mut Context<Editor>,
    ) -> impl IntoElement {
        let link_cursor = window.use_keyed_state(
            ("editor-link-cursor", state.entity_id()),
            cx,
            |_, _| std::rc::Rc::new(link_cursor::LinkCursor::default()),
        );
        let link_cursor = link_cursor.read(cx).clone();
        let is_markdown = crate::component::code_editor::language_for_path(file.relative_path())
            == "markdown";
        let state = state.clone();
        let view = cx.weak_entity();
        let file = file.clone();
        let hitbox_state = state.clone();
        canvas(
            move |bounds, window, cx| {
                let state = hitbox_state.read(cx);
                // Resolve after the native editor's prepaint so opening/closing
                // search uses this frame's text viewport, not last frame's bounds.
                let viewport = state
                    .prepaint_caret_geometry()
                    .map(|geometry| geometry.input_bounds())
                    .unwrap_or_else(|| state.input_bounds());
                window.insert_hitbox(viewport.intersect(&bounds), HitboxBehavior::Normal)
            },
            move |_, hitbox, window, cx| {
                let supports_lsp =
                    crate::domain::language_server::language_for_path(file.relative_path())
                        .is_some();
                if supports_lsp {
                    crate::component::code_editor::definition_pointer(&state, &hitbox, window, cx);
                    crate::component::code_editor::diagnostics_pointer(&state, &hitbox, window, cx);
                    crate::component::code_editor::hover_pointer(&state, &hitbox, window, cx);
                }
                link_cursor.install(&state, &hitbox, is_markdown, window, cx);
                let clicked_editor = state.clone();
                let click_hitbox = hitbox.clone();
                let click_view = view.clone();
                window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                    if phase != DispatchPhase::Capture
                        || event.button != MouseButton::Left
                        || !event.modifiers.control
                        || event.modifiers.alt
                        || event.modifiers.shift
                        || event.click_count != 1
                        || !click_hitbox.is_hovered(window)
                    {
                        return;
                    }
                    let clicked_editor = clicked_editor.clone();
                    let view = click_view.clone();
                    let file = file.clone();
                    // Let the editor place its caret with its own scroll/gutter
                    // geometry, then read that position after mouse dispatch.
                    window.defer(cx, move |window, cx| {
                        let state = clicked_editor.read(cx);
                        if !state.focus_handle(cx).is_focused(window)
                            || !state.selected_range().is_empty()
                        {
                            return;
                        }
                        let offset = state.cursor();
                        let _ = view.update(cx, |this, cx| {
                            if this.state.selected_file == file {
                                this.navigate_editor_link(file, offset, supports_lsp, window, cx);
                            }
                        });
                    });
                });
                let pending_offset = Cell::new(state.read(cx).scroll_offset());
                window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture && hitbox.should_handle_scroll(window) {
                        let modifiers = event.modifiers;
                        if modifiers.control
                            && !modifiers.alt
                            && !modifiers.shift
                            && !modifiers.platform
                        {
                            if let Some(lines) =
                                crate::gui::component::scroll::vertical_wheel_lines(event)
                            {
                                cx.stop_propagation();
                                let _ =
                                    view.update(cx, |this, cx| this.zoom_code_font(lines > 0., cx));
                                return;
                            }
                        }
                        Self::scroll_editor_lines(&state, event, &pending_offset, cx);
                    }
                });
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }
}
