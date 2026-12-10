use super::*;
use crate::gui::component::path::display_path as display_project_path;
use crate::{data_context::DATA_CONTEXT, domain::history::OpenKind};
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _,
    button::{Button, ButtonCustomVariant, ButtonVariants as _},
    h_flex,
    input::Input,
    scroll::Scrollbar,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

impl ProjectManagerWindow {
    pub(super) fn render_view(&self, cx: &mut Context<Self>) -> Div {
        if self.mode == ProjectWindowKind::Create {
            return self.render_create(cx);
        }
        let theme = cx.theme();
        let mut view = v_flex()
            .size_full()
            .min_h_0()
            .p_5()
            .gap_4()
            .bg(crate::component::appearance::background(0xf7f8fa))
            .text_size(crate::gui::component::appearance::ui_text_size(13.))
            .text_color(crate::component::appearance::foreground(0x20242b));
        if self.mode != ProjectWindowKind::Manage {
            view = view.child(
                v_flex().gap_2().child("项目目录").child(
                    h_flex()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(Input::new(&self.directory).disabled(self.busy)),
                        )
                        .child(
                            Button::new("choose-project-directory")
                                .label("浏览…")
                                .disabled(self.busy)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.choose_directory(window, cx)
                                })),
                        ),
                ),
            );
        }
        {
            let history = DATA_CONTEXT.history.snapshot();
            let missing_projects = DATA_CONTEXT.history.missing_projects();
            let projects: Vec<_> = history
                .entries
                .iter()
                .filter(|entry| entry.kind == OpenKind::Project)
                .collect();
            let mut list = v_flex()
                .id("recent-project-list")
                .size_full()
                .min_w_0()
                .overflow_y_scroll()
                .track_scroll(&self.recent_projects_scroll)
                .pr(Scrollbar::width() + px(4.))
                .gap_3();
            for (index, project) in projects.iter().enumerate() {
                let path = project.path.clone();
                let open_path = path.clone();
                let remove_path = path.clone();
                let missing =
                    missing_projects.contains(&crate::domain::history::project_identity(&path));
                let display_path = display_project_path(&path);
                let name = path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| display_path.clone());
                let primary_action = if missing {
                    Button::new(("delete-missing-project", index))
                        .custom(
                            ButtonCustomVariant::new(cx)
                                .foreground(crate::component::appearance::foreground(0xdc2626))
                                .hover(crate::component::appearance::background(0xfef2f2))
                                .active(crate::component::appearance::background(0xfee2e2)),
                        )
                        .small()
                        .w(px(72.))
                        .h(px(30.))
                        .rounded_md()
                        .border_1()
                        .border_color(crate::component::appearance::border(0xfecaca))
                        .label("删除")
                        .icon(IconName::Trash)
                        .tooltip("路径不存在，移除记录并清理本地数据")
                        .disabled(self.busy)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.forget_project(remove_path.clone(), cx)
                        }))
                } else {
                    Button::new(("open-recent-project", index))
                        .small()
                        .w(px(72.))
                        .h(px(30.))
                        .rounded_md()
                        .label("打开")
                        .icon(IconName::FolderOpen)
                        .disabled(self.busy)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open_project(open_path.clone(), window, cx)
                        }))
                };
                let manage_remove_path = path.clone();
                list = list.child(
                    h_flex()
                        .id(("recent-project-row", index))
                        .w_full()
                        .flex_shrink_0()
                        .min_h(px(84.))
                        .items_center()
                        .p_4()
                        .gap_3()
                        .rounded_lg()
                        .bg(crate::component::appearance::background(0xffffff))
                        .border_1()
                        .border_color(crate::component::appearance::border(0xe5e7eb))
                        .when(!self.busy, |row| {
                            row.hover(|style| {
                                style
                                    .border_color(crate::component::appearance::border(0xbfdbfe))
                                    .bg(crate::component::appearance::background(0xfcfdff))
                            })
                        })
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_center()
                                .size(px(40.))
                                .flex_shrink_0()
                                .rounded_lg()
                                .bg(crate::component::appearance::background(if missing {
                                    0xf1f5f9
                                } else {
                                    0xeff6ff
                                }))
                                .text_color(crate::component::appearance::foreground(if missing {
                                    0x94a3b8
                                } else {
                                    0x3b82f6
                                }))
                                .child(crate::gui::component::icon::sized(IconName::Folder, 20.)),
                        )
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap_1()
                                .child(
                                    h_flex()
                                        .items_center()
                                        .gap_2()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .min_w_0()
                                                .truncate()
                                                .text_size(
                                                    crate::gui::component::appearance::ui_text_size(
                                                        14.,
                                                    ),
                                                )
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .child(name),
                                        )
                                        .when(missing, |row| {
                                            row.child(
                                                div()
                                                    .flex_shrink_0()
                                                    .px_2()
                                                    .py_0p5()
                                                    .rounded_md()
                                                    .bg(crate::component::appearance::background(
                                                        0xfef2f2,
                                                    ))
                                                    .text_size(
                                                        crate::gui::component::appearance::ui_text_size(
                                                            11.,
                                                        ),
                                                    )
                                                    .text_color(
                                                        crate::component::appearance::foreground(
                                                            0xdc2626,
                                                        ),
                                                    )
                                                    .child("路径不存在"),
                                            )
                                        }),
                                )
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(crate::gui::component::appearance::ui_text_size(
                                            12.,
                                        ))
                                        .text_color(crate::component::appearance::foreground(
                                            0x7b8494,
                                        ))
                                        .child(display_path),
                                ),
                        )
                        .child(primary_action)
                        .when(self.mode == ProjectWindowKind::Manage && !missing, |row| {
                            row.child(
                                Button::new(("forget-project", index))
                                    // Button registers hover itself during rendering.
                                    // Configure its variant instead of registering it twice.
                                    .custom(
                                        ButtonCustomVariant::new(cx)
                                            .foreground(crate::component::appearance::foreground(
                                                0xdc2626,
                                            ))
                                            .hover(crate::component::appearance::background(
                                                0xfef2f2,
                                            ))
                                            .active(crate::component::appearance::background(
                                                0xfee2e2,
                                            )),
                                    )
                                    .small()
                                    .icon(IconName::Trash)
                                    .tooltip("移除记录并清理本地数据，保留项目源文件")
                                    .disabled(self.busy)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.forget_project(manage_remove_path.clone(), cx)
                                    })),
                            )
                        }),
                );
            }
            if projects.is_empty() {
                list = list.child(
                    v_flex()
                        .flex_1()
                        .items_center()
                        .justify_center()
                        .gap_3()
                        .py_5()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_center()
                                .size(px(64.))
                                .rounded_lg()
                                .bg(crate::component::appearance::background(0xeef1f6))
                                .text_color(crate::component::appearance::foreground(0x94a3b8))
                                .child(crate::gui::component::icon::sized(
                                    IconName::FolderOpen,
                                    28.,
                                )),
                        )
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child("暂无最近项目"),
                        )
                        .child(
                            div()
                                .text_size(crate::gui::component::appearance::ui_text_size(12.))
                                .text_color(crate::component::appearance::foreground(0x7b8494))
                                .child("打开项目文件夹后会显示在这里"),
                        ),
                );
            }
            view = view
                .child(
                    v_flex()
                        .gap_1()
                        .child(
                            h_flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .text_size(crate::gui::component::appearance::ui_text_size(
                                            17.,
                                        ))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child("最近项目"),
                                )
                                .child(
                                    div()
                                        .px_2()
                                        .py_0p5()
                                        .rounded_md()
                                        .bg(crate::component::appearance::background(0xe9edf3))
                                        .text_size(crate::gui::component::appearance::ui_text_size(
                                            11.,
                                        ))
                                        .text_color(crate::component::appearance::foreground(
                                            0x64748b,
                                        ))
                                        .child(projects.len().to_string()),
                                ),
                        )
                        .child(
                            div()
                                .text_size(crate::gui::component::appearance::ui_text_size(12.))
                                .text_color(crate::component::appearance::foreground(0x7b8494))
                                .child("快速返回最近使用的项目"),
                        ),
                )
                .child(crate::gui::component::scroll::vertical_scroll_view(
                    &self.recent_projects_scroll,
                    list,
                ));
        }
        view = view
            .when_some(self.error.clone(), |view, error| {
                view.child(
                    div()
                        .text_size(crate::gui::component::appearance::ui_text_size(12.))
                        .text_color(theme.red)
                        .child(error),
                )
            })
            .when_some(self.status.clone(), |view, status| {
                view.child(
                    div()
                        .text_size(crate::gui::component::appearance::ui_text_size(12.))
                        .text_color(theme.muted_foreground)
                        .child(status),
                )
            });
        let mut footer = h_flex()
            .items_center()
            .justify_end()
            .gap_2()
            .pt_4()
            .border_t_1()
            .border_color(crate::component::appearance::border(0xe5e7eb))
            .child(
                Button::new("close-project-window")
                    .w(px(76.))
                    .label("关闭")
                    .disabled(self.busy)
                    .on_click(|_, window, _| window.remove_window()),
            );
        if self.mode != ProjectWindowKind::Manage {
            footer = footer.child(
                Button::new("submit-project-window")
                    .primary()
                    .label(if self.busy {
                        "处理中…"
                    } else {
                        "打开项目"
                    })
                    .disabled(self.busy)
                    .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx))),
            );
        }
        view.child(footer)
    }
}
