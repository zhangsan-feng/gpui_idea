use super::CodeSearchWindow;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::Input,
    scroll::Scrollbar,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

impl CodeSearchWindow {
    pub(super) fn render_view(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let hover = theme.list_hover;
        let active = theme.list_active;
        let can_replace = self.can_replace(cx);
        let status = if self.replacing {
            "正在替换…".to_owned()
        } else if self.loading {
            "正在搜索…".to_owned()
        } else if let Some(error) = &self.error {
            error.clone()
        } else if self.input.read(cx).value().is_empty() {
            "输入代码内容开始搜索 · 区分大小写".to_owned()
        } else if self.results.is_empty() && self.truncated {
            "已达到扫描上限，已扫描文件中没有匹配".to_owned()
        } else if self.results.is_empty() {
            "没有匹配的代码内容".to_owned()
        } else {
            format!(
                "{} 处匹配{} · 点击定位，Enter 打开首项",
                self.results.len(),
                if self.truncated {
                    " · 已达到搜索上限"
                } else {
                    ""
                }
            )
        };
        let mut results = v_flex()
            .id("code-search-results")
            .size_full()
            .min_w_0()
            .overflow_y_scroll()
            .track_scroll(&self.results_scroll)
            .pr(Scrollbar::width() + px(4.))
            .gap_1();
        for (index, result) in self.results.iter().enumerate() {
            let target = result.clone();
            let result = result.location.clone();
            results =
                results.child(
                    h_flex()
                        .id(("code-search-result", index))
                        .w_full()
                        .flex_shrink_0()
                        .rounded_md()
                        .hover(move |style| style.bg(hover))
                        .pr_2()
                        .child(
                            h_flex()
                                .id(("open-code-search-result", index))
                                .flex_1()
                                .min_w_0()
                                .p_3()
                                .gap_3()
                                .cursor_pointer()
                                .active(move |style| style.bg(active))
                                .child(crate::component::project_icon::project_icon(
                                    &result.path,
                                    false,
                                ))
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .gap_1()
                                        .child(div().truncate().child(format!(
                                            "{}:{}:{}",
                                            result.path.display(),
                                            result.line,
                                            result.column
                                        )))
                                        .child(
                                            div()
                                                .truncate()
                                                .font_family(
                                                    crate::component::appearance::editor_font(),
                                                )
                                                .text_size(
                                                    crate::gui::component::appearance::ui_text_size(
                                                        12.,
                                                    ),
                                                )
                                                .text_color(muted)
                                                .child(result.preview.clone()),
                                        ),
                                )
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    if !this.replacing {
                                        this.open_match(result.clone(), window, cx);
                                    }
                                })),
                        )
                        .child(
                            Button::new(("replace-code-search-result", index))
                                .ghost()
                                .label("替换")
                                .disabled(!can_replace)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.replace(Some(target.clone()), cx);
                                })),
                        ),
                );
        }
        v_flex()
            .flex_1()
            .min_h_0()
            .on_key_down(cx.listener(|_, event: &KeyDownEvent, window, _| {
                if event.keystroke.key == "escape" {
                    window.remove_window();
                }
            }))
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .p_4()
                    .gap_3()
                    .child(Input::new(&self.input).disabled(self.replacing))
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(Input::new(&self.replacement).disabled(self.replacing)),
                            )
                            .child(
                                Button::new("replace-all-code-search")
                                    .primary()
                                    .label("全部替换")
                                    .disabled(!can_replace)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.confirm_replace_all(window, cx)
                                    })),
                            ),
                    )
                    .when_some(self.replace_status.as_ref(), |view, (message, warning)| {
                        view.child(
                            div()
                                .text_size(crate::gui::component::appearance::ui_text_size(12.))
                                .text_color(if *warning { theme.danger } else { muted })
                                .child(message.clone()),
                        )
                    })
                    .child(
                        div()
                            .text_size(crate::gui::component::appearance::ui_text_size(12.))
                            .text_color(if self.error.is_some() {
                                theme.danger
                            } else {
                                muted
                            })
                            .child(status),
                    )
                    .child(crate::gui::component::scroll::vertical_scroll_view(
                        &self.results_scroll,
                        results,
                    )),
            )
    }
}
