use super::*;
use crate::domain::statistics::{ExtensionStatistics, StatisticsDataContextSnapshot};
use gpui_kit::component::scroll::{Scrollbar, ScrollbarMode};
use gpui_kit::component::tooltip::Tooltip;
use std::sync::Arc;

const ROW_HEIGHT: f32 = 26.;
const HEADER_HEIGHT: f32 = 42.;
const LABEL_WIDTH: f32 = 176.;
const COLUMNS: [(&str, f32); 9] = [
    ("文件数", 72.),
    ("总大小", 98.),
    ("最小大小", 98.),
    ("最大大小", 98.),
    ("平均大小", 98.),
    ("总行数", 90.),
    ("最少行数", 90.),
    ("最多行数", 90.),
    ("平均行数", 90.),
];

impl BottomPanel {
    pub(super) fn render_statistics_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let snapshot = DATA_CONTEXT.project.statistics();
        let status = if self.state.statistics_loading {
            "正在扫描…".to_owned()
        } else if snapshot.scanned_at.is_empty() {
            String::new()
        } else {
            format!("更新于 {}", snapshot.scanned_at)
        };

        v_flex()
            .size_full()
            .min_w_0()
            .min_h_0()
            .border_t_1()
            .border_color(crate::component::appearance::border(BORDER))
            .bg(crate::component::appearance::background(PANEL_BG))
            .child(self.tool_header(ToolWindow::Statistics, "统计", IconName::ChartNoAxesCombined, cx))
            .child(
                h_flex()
                    .h(px(34.))
                    .flex_shrink_0()
                    .px_3()
                    .gap_2()
                    .child(self.statistics_button(IconName::RefreshCw, "statistics-refresh", "重新扫描项目", cx))
                    .child(self.statistics_button(IconName::Copy, "statistics-copy", "复制统计表格", cx))
                    .child(div().flex_1())
                    .child(div().text_color(crate::component::appearance::foreground(MUTED)).child(status)),
            )
            .child(
                h_flex()
                    .flex_shrink_0()
                    .px_3()
                    .border_b_1()
                    .border_color(crate::component::appearance::border(BORDER))
                    .child(
                        h_flex()
                            .h(px(28.))
                            .px_2()
                            .border_b_2()
                            .border_color(crate::component::appearance::foreground(ACCENT))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("概览"),
                    ),
            )
            .when_some(snapshot.error.clone(), |view, error| {
                view.child(div().px_3().py_2().text_color(crate::component::appearance::foreground(0xc42b35)).child(error))
            })
            .child(self.statistics_table(&snapshot, cx))
            .child(
                div()
                    .flex_shrink_0()
                    .px_3()
                    .py_1()
                    .text_size(crate::gui::component::appearance::ui_text_size(11.))
                    .text_color(crate::component::appearance::foreground(MUTED))
                    .truncate()
                    .child(format!(
                        "统计项目根目录及子目录中的文件 · 行数包含空行 · 二进制文件计入文件数，行数为 0 · 跳过 {} 个不可读项",
                        snapshot.skipped_files
                    )),
            )
            .into_any_element()
    }

    fn statistics_table(
        &self,
        snapshot: &Arc<StatisticsDataContextSnapshot>,
        cx: &mut Context<Self>,
    ) -> Div {
        let data = Arc::clone(snapshot);
        let mut body = uniform_list(
            "statistics-extension-list",
            data.extensions.len(),
            cx.processor(move |_, range: std::ops::Range<usize>, _, _| {
                range
                    .filter_map(|index| data.extensions.get(index))
                    .map(statistics_extension)
                    .collect::<Vec<_>>()
            }),
        )
        .with_sizing_behavior(ListSizingBehavior::Auto)
        .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::FitList)
        .flex_1()
        .min_h_0()
        .w_full()
        .track_scroll(&self.state.statistics_scroll);
        body.style().restrict_scroll_to_axis = Some(true);

        let empty = if !DATA_CONTEXT.has_project() {
            Some("请先打开项目")
        } else if snapshot.total.count == 0 && self.state.statistics_loading {
            Some("正在扫描目录和文件类型…")
        } else if snapshot.total.count == 0 {
            Some("暂无可统计的文件")
        } else {
            None
        };
        let min_width = px(LABEL_WIDTH + COLUMNS.iter().map(|(_, width)| width).sum::<f32>());
        let show_total = !snapshot.scanned_at.is_empty();
        let show_horizontal = self.state.statistics_horizontal_overflow;
        let horizontal = &self.state.statistics_horizontal_scroll;
        let scrollbar_width = Scrollbar::width();
        let view = cx.weak_entity();

        let viewport = div()
            .id("statistics-table-scroll")
            .flex_1()
            .w_full()
            .min_h_0()
            .min_w_0()
            .overflow_x_scroll()
            .restrict_scroll_to_axis()
            .track_scroll(horizontal)
            .child(
                v_flex()
                    .size_full()
                    .min_w(min_width)
                    .min_h_0()
                    .child(statistics_header(&snapshot.total))
                    .when_some(empty, |table, message| {
                        table.child(
                            div()
                                .px_3()
                                .py_2()
                                .text_color(crate::component::appearance::foreground(MUTED))
                                .child(message),
                        )
                    })
                    .child(body)
                    .when(show_total, |table| {
                        table.child(
                            statistics_row(&snapshot.total, div().child("合计"))
                                .font_weight(FontWeight::BOLD)
                                .border_t_1()
                                .bg(crate::component::appearance::background(0xf0f2f6)),
                        )
                    }),
            );

        h_flex()
            .items_stretch()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .mx_2()
            .mt_2()
            .overflow_hidden()
            .border_1()
            .border_color(crate::component::appearance::border(BORDER))
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .child(viewport)
                    .when(show_horizontal, |table| {
                        table.child(
                            div()
                                .id("statistics-horizontal-scrollbar")
                                .relative()
                                .h(scrollbar_width)
                                .w_full()
                                .flex_shrink_0()
                                .child(
                                    Scrollbar::horizontal(horizontal)
                                        .viewport_from_layout()
                                        .mode(ScrollbarMode::Always),
                                ),
                        )
                    })
                    .on_children_prepainted(move |bounds, window, cx| {
                        let overflowing = bounds
                            .first()
                            .is_some_and(|viewport| viewport.size.width < min_width);
                        if overflowing != show_horizontal {
                            let view = view.clone();
                            window.defer(cx, move |_, cx| {
                                let _ = view.update(cx, |this, cx| {
                                    if this.state.statistics_horizontal_overflow != overflowing {
                                        this.state.statistics_horizontal_overflow = overflowing;
                                        cx.notify();
                                    }
                                });
                            });
                        }
                    }),
            )
            .child(
                div()
                    .id("statistics-vertical-scrollbar")
                    .relative()
                    .w(scrollbar_width + px(1.))
                    .flex_shrink_0()
                    .border_l_1()
                    .border_color(crate::component::appearance::border(BORDER))
                    .child(
                        div()
                            .absolute()
                            .top(px(HEADER_HEIGHT))
                            .bottom(
                                px(if show_total { ROW_HEIGHT } else { 0. })
                                    + if show_horizontal {
                                        scrollbar_width
                                    } else {
                                        px(0.)
                                    },
                            )
                            .w_full()
                            .child(
                                Scrollbar::vertical(&self.state.statistics_scroll)
                                    .viewport_from_layout()
                                    .mode(ScrollbarMode::Always),
                            ),
                    ),
            )
    }

    fn statistics_button(
        &self,
        name: IconName,
        id: &'static str,
        label: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let enabled = DATA_CONTEXT.has_project() && !self.state.statistics_loading;
        crate::gui::component::controls::icon_button(id, 26., 26.)
            .rounded_sm()
            .when(enabled, |button| {
                button
                    .cursor_pointer()
                    .hover(|style| style.bg(crate::component::appearance::background(0xe7e9ed)))
            })
            .when(!enabled, |button| button.opacity(0.45))
            .tooltip(move |window, cx| Tooltip::new(label).build(window, cx))
            .child(icon(name, 14., MUTED))
            .on_click(cx.listener(move |this, _, _, cx| {
                if !enabled {
                    return;
                }
                if id == "statistics-refresh" {
                    this.refresh_statistics(cx);
                } else {
                    let snapshot = DATA_CONTEXT.project.statistics();
                    cx.write_to_clipboard(ClipboardItem::new_string(statistics_table_text(
                        &snapshot,
                    )));
                }
            }))
            .into_any_element()
    }
}

fn statistics_header(total: &ExtensionStatistics) -> Div {
    statistics_grid_row(HEADER_HEIGHT)
        .bg(crate::component::appearance::background(0xf0f2f6))
        .child(
            statistics_label_cell()
                .font_weight(FontWeight::SEMIBOLD)
                .child("扩展名"),
        )
        .children(
            COLUMNS
                .iter()
                .zip(statistics_values(total))
                .map(|(&(title, width), value)| {
                    statistics_cell(width).child(
                        v_flex()
                            .w_full()
                            .items_end()
                            .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                            .child(
                                div()
                                    .text_size(crate::gui::component::appearance::ui_text_size(11.))
                                    .text_color(crate::component::appearance::foreground(MUTED))
                                    .child(value),
                            ),
                    )
                }),
        )
}

fn statistics_extension(row: &ExtensionStatistics) -> AnyElement {
    statistics_row(
        row,
        h_flex()
            .min_w_0()
            .gap_1()
            .child(icon(IconName::File, 13., MUTED))
            .child(div().min_w_0().truncate().child(extension_label(row))),
    )
    .into_any_element()
}

fn statistics_row(row: &ExtensionStatistics, label: Div) -> Div {
    statistics_grid_row(ROW_HEIGHT)
        .child(statistics_label_cell().child(label))
        .children(
            COLUMNS
                .iter()
                .zip(statistics_values(row))
                .map(|(&(_, width), value)| {
                    statistics_cell(width)
                        .child(div().w_full().text_right().truncate().child(value))
                }),
        )
}

fn statistics_grid_row(height: f32) -> Div {
    h_flex()
        .w_full()
        .h(px(height))
        .flex_shrink_0()
        .border_b_1()
        .border_color(crate::component::appearance::border(BORDER))
        .text_size(crate::gui::component::appearance::ui_text_size(12.))
}

fn statistics_label_cell() -> Div {
    h_flex().h_full().w(px(LABEL_WIDTH)).flex_shrink_0().px_2()
}

fn statistics_cell(width: f32) -> Div {
    h_flex()
        .w(px(width))
        .min_w(px(width))
        .h_full()
        .flex_grow_1()
        .flex_shrink_0()
        .px_2()
        .border_l_1()
        .border_color(crate::component::appearance::border(BORDER))
}

fn statistics_values(row: &ExtensionStatistics) -> [String; COLUMNS.len()] {
    let count = row.count.max(1) as f64;
    [
        row.count.to_string(),
        format_size(row.bytes as f64),
        format_size(row.min_bytes as f64),
        format_size(row.max_bytes as f64),
        format_size(row.bytes as f64 / count),
        row.lines.to_string(),
        row.min_lines.to_string(),
        row.max_lines.to_string(),
        format!("{:.1}", row.lines as f64 / count),
    ]
}

fn format_size(mut bytes: f64) -> String {
    for unit in ["B", "kB", "MB", "GB", "TB"] {
        if bytes < 1000. || unit == "TB" {
            return if unit == "B" && bytes.fract() == 0. {
                format!("{bytes:.0} {unit}")
            } else {
                format!("{bytes:.1} {unit}")
            };
        }
        bytes /= 1000.;
    }
    unreachable!()
}

fn extension_label(row: &ExtensionStatistics) -> String {
    if row.extension == "[no extension]" {
        "无扩展名".to_owned()
    } else {
        format!(".{}", row.extension)
    }
}

fn statistics_table_text(snapshot: &StatisticsDataContextSnapshot) -> String {
    use std::fmt::Write as _;

    let columns = COLUMNS.map(|(title, _)| title).join("\t");
    let mut text = format!("扩展名\t{columns}\n");
    for row in &snapshot.extensions {
        let _ = writeln!(
            text,
            "{}\t{}",
            extension_label(row),
            statistics_values(row).join("\t"),
        );
    }
    let _ = writeln!(
        text,
        "合计\t{}",
        statistics_values(&snapshot.total).join("\t")
    );
    text
}
