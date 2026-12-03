use super::{EditorDiagnostics, core::is_dark_theme};
use crate::{
    application::editor::diagnostics::ResolvedDiagnostic,
    domain::language_server::DiagnosticSeverity,
};
use gpui_kit::{
    assets::IconName,
    component::{
        Icon, h_flex,
        scroll::{Scrollbar, ScrollbarMode},
        v_flex,
    },
    prelude::*,
    *,
};

struct SeverityPalette {
    icon: IconName,
    label: &'static str,
    accent: u32,
    badge_bg: u32,
    badge_text: u32,
}

fn severity_palette(severity: DiagnosticSeverity, dark: bool) -> SeverityPalette {
    match (severity, dark) {
        (DiagnosticSeverity::Error, true) => SeverityPalette {
            icon: IconName::CircleX,
            label: "错误",
            accent: 0xf87171,
            badge_bg: 0x3b1d22,
            badge_text: 0xfca5a5,
        },
        (DiagnosticSeverity::Error, false) => SeverityPalette {
            icon: IconName::CircleX,
            label: "错误",
            accent: 0xdc2626,
            badge_bg: 0xfef2f2,
            badge_text: 0xb91c1c,
        },
        (DiagnosticSeverity::Warning, true) => SeverityPalette {
            icon: IconName::TriangleAlert,
            label: "警告",
            accent: 0xfbbf24,
            badge_bg: 0x3a2e16,
            badge_text: 0xfde68a,
        },
        (DiagnosticSeverity::Warning, false) => SeverityPalette {
            icon: IconName::TriangleAlert,
            label: "警告",
            accent: 0xd97706,
            badge_bg: 0xfffbeb,
            badge_text: 0xb45309,
        },
        (DiagnosticSeverity::Information, true) => SeverityPalette {
            icon: IconName::Info,
            label: "信息",
            accent: 0x60a5fa,
            badge_bg: 0x1b2b44,
            badge_text: 0x93c5fd,
        },
        (DiagnosticSeverity::Information, false) => SeverityPalette {
            icon: IconName::Info,
            label: "信息",
            accent: 0x2563eb,
            badge_bg: 0xeff6ff,
            badge_text: 0x1d4ed8,
        },
        (DiagnosticSeverity::Hint, true) => SeverityPalette {
            icon: IconName::Lightbulb,
            label: "提示",
            accent: 0x94a3b8,
            badge_bg: 0x28303d,
            badge_text: 0xcbd5e1,
        },
        (DiagnosticSeverity::Hint, false) => SeverityPalette {
            icon: IconName::Lightbulb,
            label: "提示",
            accent: 0x64748b,
            badge_bg: 0xf1f5f9,
            badge_text: 0x475569,
        },
    }
}

fn source_and_code(entry: &ResolvedDiagnostic) -> Option<String> {
    match (&entry.diagnostic.source, &entry.diagnostic.code) {
        (Some(source), Some(code)) => Some(format!("{source}({code})")),
        (Some(source), None) => Some(source.clone()),
        (None, Some(code)) => Some(code.clone()),
        (None, None) => None,
    }
}

impl EditorDiagnostics {
    fn build_items(&self, dark: bool) -> Vec<AnyElement> {
        let Some(hover) = &self.hover else {
            return Vec::new();
        };
        let divider = if dark { rgb(0x2d323d) } else { rgb(0xe5e7eb) };
        let body_text = if dark { rgb(0xe6edf3) } else { rgb(0x1f2328) };
        let muted_text = if dark { rgb(0x8b949e) } else { rgb(0x656d76) };
        let related_border = if dark { rgb(0x424a57) } else { rgb(0xd0d7de) };

        hover
            .items
            .iter()
            .enumerate()
            .map(|(index, entry)| {
                let palette = severity_palette(entry.diagnostic.severity, dark);
                let source_tag = source_and_code(entry);
                let location = format!(
                    "Ln {}, Col {}",
                    entry.diagnostic.start_line + 1,
                    entry.diagnostic.start_character + 1
                );

                let mut item = v_flex()
                    .w_full()
                    .min_w_0()
                    .flex_shrink_0()
                    .px(px(12.))
                    .py(px(9.))
                    .gap(px(6.))
                    .when(index > 0, |row| row.border_t_1().border_color(divider))
                    .child(
                        h_flex()
                            .w_full()
                            .min_w_0()
                            .items_center()
                            .gap(px(6.))
                            .child(
                                Icon::new(palette.icon)
                                    .size(px(14.))
                                    .text_color(rgb(palette.accent))
                                    .flex_shrink_0(),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .px(px(5.))
                                    .py(px(1.))
                                    .rounded(px(4.))
                                    .bg(rgb(palette.badge_bg))
                                    .text_color(rgb(palette.badge_text))
                                    .text_size(crate::gui::component::appearance::ui_text_size(11.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(palette.label),
                            )
                            .when_some(source_tag, |row, tag| {
                                row.child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .font_family(crate::component::appearance::editor_font())
                                        .text_size(crate::gui::component::appearance::ui_text_size(
                                            11.,
                                        ))
                                        .text_color(muted_text)
                                        .child(tag),
                                )
                            })
                            .child(div().flex_1())
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .font_family(crate::component::appearance::editor_font())
                                    .text_size(crate::gui::component::appearance::ui_text_size(11.))
                                    .text_color(muted_text)
                                    .child(location),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .text_color(body_text)
                            .text_size(crate::gui::component::appearance::ui_text_size(12.5))
                            .line_height(relative(1.45))
                            .child(entry.diagnostic.message.clone()),
                    );

                if !entry.diagnostic.related.is_empty() {
                    let mut related_box = v_flex()
                        .w_full()
                        .min_w_0()
                        .mt(px(2.))
                        .pl(px(8.))
                        .gap(px(4.))
                        .border_l(px(2.))
                        .border_color(related_border);
                    for related in &entry.diagnostic.related {
                        let prefix = related
                            .path
                            .as_ref()
                            .and_then(|path| path.file_name())
                            .map(|name| {
                                format!("{}:{}: ", name.to_string_lossy(), related.line + 1)
                            })
                            .unwrap_or_default();
                        related_box = related_box.child(
                            div()
                                .w_full()
                                .min_w_0()
                                .text_color(muted_text)
                                .text_size(crate::gui::component::appearance::ui_text_size(11.5))
                                .line_height(relative(1.4))
                                .child(format!("{prefix}{}", related.message)),
                        );
                    }
                    item = item.child(related_box);
                }

                item.into_any_element()
            })
            .collect()
    }

    pub(super) fn measure_body(&self, max_body_width: Pixels, _cx: &mut Context<Self>) -> AnyElement {
        let dark = is_dark_theme();
        let items = self.build_items(dark);
        v_flex()
            .max_w(max_body_width)
            .font_family(crate::component::appearance::ui_font())
            .children(items)
            .into_any_element()
    }

    pub(super) fn hover_card(
        &self,
        width: Pixels,
        body_height: Pixels,
        scrollable: bool,
        _cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(hover) = &self.hover else {
            return Empty.into_any_element();
        };
        let dark = is_dark_theme();
        let card_bg = if dark { rgb(0x1f232b) } else { rgb(0xffffff) };
        let card_border = if dark { rgb(0x363c48) } else { rgb(0xd0d7de) };
        let items = self.build_items(dark);

        let list = v_flex()
            .id("diagnostic-hover-scroll")
            .size_full()
            .min_w_0()
            .when(scrollable, |list| list.pr(Scrollbar::width()))
            .overflow_y_scroll()
            .track_scroll(&hover.scroll)
            .children(items);

        div()
            .id("code-diagnostic-hover-card")
            .relative()
            .occlude()
            .w(width)
            .h(body_height)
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
            .child(list)
            .when(scrollable, |card| {
                card.child(
                    Scrollbar::vertical(&hover.scroll)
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
            })
            .into_any_element()
    }
}
