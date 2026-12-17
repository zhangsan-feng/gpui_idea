use super::*;
use crate::gui::component::{activity_button, appearance, menu};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _,
    button::Button,
    input::{Escape, Input},
    menu::ContextMenuExt,
    tooltip::Tooltip,
};
use std::path::Path;

impl RightSidebar {
    pub(super) fn render_right_tool_bar(&self, cx: &mut Context<Self>) -> Div {
        v_flex()
            .w(px(40.))
            .h_full()
            .flex_shrink_0()
            .items_center()
            .py_2()
            .bg(crate::component::appearance::background(PANEL_BG))
            .border_l_1()
            .border_color(crate::component::appearance::border(BORDER))
            .child(
                activity_button::render(
                    IconName::FilePlus,
                    "temporary-file-tool",
                    "临时文件",
                    self.panel_open,
                    false,
                    false,
                )
                .on_click(cx.listener(|this, _, _, cx| this.toggle_temporary_files(cx))),
            )
    }
}

impl Render for TemporaryFilesPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let error = self
            .error
            .as_ref()
            .or_else(|| {
                self.rename
                    .as_ref()
                    .and_then(|rename| rename.error.as_ref())
            })
            .cloned();
        v_flex()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let key = &event.keystroke;
                if this.focus.is_focused(window)
                    && this.rename.is_none()
                    && key.key == "delete"
                    && !key.modifiers.control
                    && !key.modifiers.alt
                    && !key.modifiers.shift
                {
                    cx.stop_propagation();
                    this.confirm_delete(this.selected_files(), window, cx);
                }
            }))
            .size_full()
            .min_w_0()
            .min_h_0()
            .bg(appearance::background(PANEL_BG))
            .border_l_1()
            .border_color(appearance::border(BORDER))
            .child(
                h_flex()
                    .h(px(40.))
                    .flex_shrink_0()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_3()
                    .border_b_1()
                    .border_color(appearance::border(BORDER))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child("临时文件"))
                    .child(
                        Button::new("temporary-file-add")
                            .small()
                            .icon(IconName::FilePlus)
                            .label("新建")
                            .disabled(self.busy || self.rename.is_some())
                            .on_click(cx.listener(|this, _, _, cx| this.create_file(cx))),
                    ),
            )
            .when_some(error, |panel, error| {
                panel.child(
                    div()
                        .p_3()
                        .text_color(appearance::foreground(0xc42b35))
                        .child(error),
                )
            })
            .child(
                v_flex()
                    .id("temporary-files-list")
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .overflow_y_scroll()
                    .p_2()
                    .when(self.files.is_empty() && self.error.is_none(), |list| {
                        list.child(
                            div()
                                .px_2()
                                .py_2()
                                .text_color(appearance::foreground(MUTED))
                                .child(if self.busy {
                                    "正在处理…"
                                } else {
                                    "暂无临时文件"
                                }),
                        )
                    })
                    .children(self.files.iter().map(|path| self.file_row(path, cx))),
            )
    }
}

impl TemporaryFilesPanel {
    fn file_row(&self, path: &Path, cx: &mut Context<Self>) -> AnyElement {
        if let Some(rename) = self.rename.as_ref().filter(|rename| rename.source == path) {
            return self.inline_rename_row(rename, cx).into_any_element();
        }
        let name = SharedString::from(
            path.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
        );
        let open_path = path.to_owned();
        let menu_path = path.to_owned();
        let context_path = path.to_owned();
        let view = cx.weak_entity();
        let enabled = !self.busy;
        let selected = self.selection.contains(path);
        let selection_color = cx.theme().list_active;
        let hover_color = cx.theme().list_hover;
        h_flex()
            .id(ElementId::Path(path.into()))
            .w_full()
            .h(px(32.))
            .flex_shrink_0()
            .min_w_0()
            .items_center()
            .gap_2()
            .px_2()
            .rounded_md()
            .when(selected, |row| row.bg(selection_color))
            .tooltip({
                let name = name.clone();
                move |window, cx| Tooltip::new(name.clone()).build(window, cx)
            })
            .when(enabled, |row| {
                row.cursor_pointer()
                    .hover(move |style| {
                        style.bg(if selected {
                            selection_color
                        } else {
                            hover_color
                        })
                    })
                    .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                        this.click_file(
                            &open_path,
                            event.modifiers().control,
                            event.click_count() == 2,
                            window,
                            cx,
                        );
                    }))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, _, window, cx| {
                            this.select_context_file(&context_path, window, cx);
                        }),
                    )
            })
            .child(
                div()
                    .flex_shrink_0()
                    .child(icon(IconName::File, 14., MUTED)),
            )
            .child(div().min_w_0().truncate().child(name))
            .context_menu(move |popup, _, cx| {
                let Some(panel) = view.upgrade() else {
                    return popup;
                };
                let panel = panel.read(cx);
                let paths = if panel.selection.contains(&menu_path) {
                    panel.selected_files()
                } else {
                    vec![menu_path.clone()]
                };
                let multiple = paths.len() > 1;
                let rename_path = menu_path.clone();
                let reveal_path = menu_path.clone();
                menu::context_menu(popup)
                    .min_w(px(180.))
                    .max_w(px(220.))
                    .item(menu::context_view_item(
                        "打开文件所在位置",
                        IconName::FolderOpen,
                        "",
                        !panel.busy,
                        &view,
                        move |this, _, cx| this.reveal_file_location(reveal_path.clone(), cx),
                    ))
                    .item(menu::context_view_item(
                        "重命名",
                        IconName::Pencil,
                        "",
                        !panel.busy && !multiple,
                        &view,
                        move |this, window, cx| {
                            this.begin_rename(rename_path.clone(), window, cx);
                        },
                    ))
                    .item(menu::context_view_item(
                        if multiple {
                            "删除选中项"
                        } else {
                            "删除"
                        },
                        IconName::Trash,
                        "Delete",
                        !panel.busy && panel.rename.is_none(),
                        &view,
                        move |this, window, cx| {
                            this.confirm_delete(paths.clone(), window, cx);
                        },
                    ))
            })
            .into_any_element()
    }

    fn inline_rename_row(&self, rename: &InlineRename, cx: &mut Context<Self>) -> Stateful<Div> {
        h_flex()
            .id(ElementId::Path(rename.source.as_path().into()))
            .w_full()
            .h(px(32.))
            .flex_shrink_0()
            .min_w_0()
            .items_center()
            .gap_2()
            .px_2()
            .child(
                div()
                    .flex_shrink_0()
                    .child(icon(IconName::File, 14., MUTED)),
            )
            .child(
                div()
                    .id("temporary-file-rename-input")
                    .flex_1()
                    .min_w_0()
                    .h(px(22.))
                    .border_1()
                    .border_color(appearance::border(if rename.error.is_some() {
                        0xc42b35
                    } else {
                        ACCENT
                    }))
                    .overflow_hidden()
                    .when_some(rename.error.clone(), |row, error| {
                        row.tooltip(move |window, cx| Tooltip::new(error.clone()).build(window, cx))
                    })
                    .on_action(cx.listener(|this, _: &Escape, _, cx| this.cancel_rename(cx)))
                    .child(
                        Input::new(&rename.input)
                            .small()
                            .appearance(false)
                            .bordered(false)
                            .disabled(self.busy)
                            .h(px(20.))
                            .w_full(),
                    ),
            )
    }
}
