use super::{EditorHover, RenderedHoverSection};
use crate::data_context::DATA_CONTEXT;
use gpui_kit::{
    component::{
        h_flex,
        scroll::{Scrollbar, ScrollbarMode},
        v_flex,
    },
    prelude::*,
    *,
};

fn is_dark_theme() -> bool {
    DATA_CONTEXT
        .settings
        .snapshot()
        .general
        .appearance
        .theme
        == crate::domain::settings::ColorTheme::Dark
}

impl EditorHover {
    fn build_sections(&self, dark: bool) -> Vec<AnyElement> {
        let Some(active) = &self.active else {
            return Vec::new();
        };
        let code_bg = if dark { rgb(0x262b35) } else { rgb(0xf6f8fa) };
        let code_border = if dark { rgb(0x323845) } else { rgb(0xe5e8ee) };
        let divider = if dark { rgb(0x2f3541) } else { rgb(0xe5e8ee) };
        let code_fg = if dark { rgb(0xe6edf3) } else { rgb(0x20242b) };
        let body_fg = if dark { rgb(0xc9d1d9) } else { rgb(0x374151) };

        active
            .sections
            .iter()
            .map(|section| match section {
                RenderedHoverSection::Code { text, highlights } => {
                    let styled = if highlights.is_empty() {
                        StyledText::new(text.clone())
                    } else {
                        StyledText::new(text.clone()).with_highlights(highlights.clone())
                    };
                    div()
                        .w_full()
                        .min_w_0()
                        .flex_shrink_0()
                        .px(px(9.))
                        .py(px(7.))
                        .rounded(px(5.))
                        .bg(code_bg)
                        .border_1()
                        .border_color(code_border)
                        .font_family(crate::component::appearance::editor_font())
                        .text_size(crate::gui::component::appearance::ui_text_size(12.5))
                        .line_height(relative(1.45))
                        .text_color(code_fg)
                        .child(styled)
                        .into_any_element()
                }
                RenderedHoverSection::Text(text) => div()
                    .w_full()
                    .min_w_0()
                    .flex_shrink_0()
                    .text_size(crate::gui::component::appearance::ui_text_size(12.5))
                    .line_height(relative(1.5))
                    .text_color(body_fg)
                    .child(text.clone())
                    .into_any_element(),
                RenderedHoverSection::Divider => div()
                    .w_full()
                    .h(px(1.))
                    .flex_shrink_0()
                    .bg(divider)
                    .into_any_element(),
            })
            .collect()
    }

    pub(super) fn measure_body(&self, max_body_width: Pixels, _cx: &mut Context<Self>) -> AnyElement {
        let dark = is_dark_theme();
        let sections = self.build_sections(dark);
        v_flex()
            .max_w(max_body_width)
            .px(px(12.))
            .py(px(10.))
            .gap(px(8.))
            .font_family(crate::component::appearance::ui_font())
            .children(sections)
            .into_any_element()
    }

    pub(super) fn hover_card(
        &self,
        width: Pixels,
        body_height: Pixels,
        footer_height: Pixels,
        scrollable: bool,
        _cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(active) = &self.active else {
            return Empty.into_any_element();
        };
        let dark = is_dark_theme();
        let card_bg = if dark { rgb(0x1f232b) } else { rgb(0xffffff) };
        let card_border = if dark { rgb(0x363c48) } else { rgb(0xcbd2dd) };
        let divider = if dark { rgb(0x2f3541) } else { rgb(0xe5e8ee) };
        let footer_bg = if dark { rgb(0x1a1e25) } else { rgb(0xf7f8fa) };
        let muted_fg = if dark { rgb(0x8b949e) } else { rgb(0x6b7280) };

        let sections = self.build_sections(dark);
        let body = v_flex()
            .id("code-hover-doc-scroll")
            .size_full()
            .min_w_0()
            .pl(px(12.))
            .pr(if scrollable {
                px(10.) + Scrollbar::width()
            } else {
                px(12.)
            })
            .py(px(10.))
            .gap(px(8.))
            .overflow_y_scroll()
            .track_scroll(&active.scroll)
            .children(sections);

        div()
            .id("code-hover-doc-card")
            .flex()
            .flex_col()
            .occlude()
            .w(width)
            .bg(card_bg)
            .border_1()
            .border_color(card_border)
            .rounded(px(8.))
            .shadow_lg()
            .overflow_hidden()
            .font_family(crate::component::appearance::ui_font())
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            })
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(body_height)
                    .flex_shrink_0()
                    .child(body)
                    .when(scrollable, |container| {
                        container.child(
                            Scrollbar::vertical(&active.scroll)
                                .mode(ScrollbarMode::Always)
                                .styles(move |styles| {
                                    let thumb = if dark { 0x484f58 } else { 0xb8bdc9 };
                                    let hover_thumb = if dark { 0x6e7681 } else { 0x8c95a6 };
                                    styles
                                        .thumb(move |style| style.bg(rgb(thumb)))
                                        .thumb_hover(move |style| style.bg(rgb(hover_thumb)))
                                        .thumb_active(move |style| style.bg(rgb(hover_thumb)))
                                }),
                        )
                    }),
            )
            .child(
                h_flex()
                    .h(footer_height)
                    .flex_shrink_0()
                    .px(px(10.))
                    .gap(px(8.))
                    .border_t_1()
                    .border_color(divider)
                    .bg(footer_bg)
                    .text_size(crate::gui::component::appearance::ui_text_size(11.))
                    .text_color(muted_fg)
                    .child("Ctrl+左键 跳转定义")
                    .child(div().flex_1())
                    .child("Esc 关闭"),
            )
            .into_any_element()
    }
}
