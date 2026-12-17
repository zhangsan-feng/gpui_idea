use crate::domain::language_server::LanguageServerStatus;
use crate::gui::main_window::bottom_sidebar::BottomSidebar;
use crate::gui::main_window::ui::*;
use gpui_kit::base::Popover;

mod encoding;
mod lsp;
mod path;

impl BottomSidebar {
    pub(in crate::gui) fn render_status_bar(&self, cx: &Context<BottomSidebar>) -> Div {
        let image = !self.peer_editor(cx).read(cx).state.open_files.is_empty()
            && crate::domain::image_preview::PreviewImageFormat::for_path(
                self.peer_editor(cx)
                    .read(cx)
                    .state
                    .selected_file
                    .relative_path(),
            )
            .is_some();
        let cursor = self
            .peer_editor(cx)
            .read(cx)
            .state
            .editors
            .get(&self.peer_editor(cx).read(cx).state.selected_file)
            .filter(|_| !self.peer_editor(cx).read(cx).state.open_files.is_empty())
            .map(|editor| editor.read(cx).cursor_position());
        let position = cursor
            .map(|point| format!("{}:{}", point.line + 1, point.character + 1))
            .unwrap_or_else(|| "—".into());
        let line_ending = self
            .active_document(cx)
            .map(|doc| match doc.format.line_ending {
                crate::domain::document::LineEnding::Lf => "LF",
                crate::domain::document::LineEnding::CrLf => "CRLF",
            })
            .unwrap_or("LF");
        let autosave_status = if image {
            "图片预览 · 只读"
        } else {
            self.active_document(cx)
                .map(|document| {
                    if self
                        .peer_editor(cx)
                        .read(cx)
                        .state
                        .external_source_files
                        .contains(&self.peer_editor(cx).read(cx).state.selected_file)
                    {
                        "依赖源码 · 只读"
                    } else if document.save_error.is_some() {
                        "自动保存已暂停"
                    } else if document.saving {
                        "保存中"
                    } else if document.dirty() {
                        "等待自动保存"
                    } else {
                        "自动保存"
                    }
                })
                .unwrap_or("自动保存")
        };
        let language_servers = DATA_CONTEXT.language_servers.snapshot();
        let status = &language_servers.status;
        let installation = lsp::installation_detail(&language_servers);
        let installing = installation.is_some();
        let (lsp_label, lsp_color, lsp_detail) = if installing {
            ("LSP 安装中", ACCENT, installation.unwrap_or_default())
        } else {
            match status {
                LanguageServerStatus::Stopped => ("LSP 已停止", MUTED, "语言服务未启动".to_owned()),
                LanguageServerStatus::Starting => {
                    ("LSP 启动中", ACCENT, "正在启动并初始化语言服务".to_owned())
                }
                LanguageServerStatus::Preparing(detail) => ("LSP 准备中", ACCENT, detail.clone()),
                LanguageServerStatus::Indexing => (
                    "LSP 索引中",
                    ACCENT,
                    "语言服务正在加载工作区和索引源码".to_owned(),
                ),
                LanguageServerStatus::Ready => ("LSP 就绪", 0x16a34a, "语言服务已就绪".to_owned()),
                LanguageServerStatus::Warming => (
                    "LSP 预热中",
                    ACCENT,
                    "正在后台分析已打开的 Rust 文档，预热源码跳转缓存".to_owned(),
                ),
                LanguageServerStatus::Warning(detail) => ("LSP 警告", 0xd97706, detail.clone()),
                LanguageServerStatus::Error(detail) => ("LSP 异常", 0xdc2626, detail.clone()),
            }
        };
        let install_detail = installing.then(|| lsp_detail.clone());
        h_flex()
            .w_full()
            .h(px(STATUS_BAR_HEIGHT))
            .flex_shrink_0()
            .items_center()
            .gap(px(10.))
            .px_2()
            .border_t_1()
            .border_color(crate::component::appearance::border(BORDER))
            .bg(crate::component::appearance::themed(
                "statusBar.background",
                crate::component::appearance::background(PANEL_BG),
            ))
            .text_size(crate::gui::component::appearance::ui_text_size(11.))
            .text_color(crate::component::appearance::themed(
                "statusBar.foreground",
                crate::component::appearance::foreground(0x626a76),
            ))
            .child(self.render_file_path(cx))
            .child(
                Popover::new("language-server-popover")
                    .anchor(Anchor::BottomRight)
                    .offset(px(8.))
                    .trigger_with(move |open, _, _| {
                        h_flex()
                            .id("language-server-status")
                            .flex_shrink_0()
                            .items_center()
                            .gap_1p5()
                            .px_1p5()
                            .py_1()
                            .rounded_sm()
                            .cursor_pointer()
                            .hover(|style| {
                                style.bg(crate::component::appearance::background(0xe8eaf0))
                            })
                            .when(open, |indicator| {
                                indicator.bg(crate::component::appearance::background(0xe8eaf0))
                            })
                            .text_color(crate::component::appearance::foreground(lsp_color))
                            .child(
                                div()
                                    .size(px(6.))
                                    .rounded_full()
                                    .bg(crate::component::appearance::background(lsp_color)),
                            )
                            .child(lsp_label)
                            .when_some(install_detail, |indicator, detail| {
                                indicator.child(div().max_w(px(240.)).truncate().child(detail))
                            })
                            .child(icon(
                                if open {
                                    IconName::ChevronDown
                                } else {
                                    IconName::ChevronUp
                                },
                                11.,
                                lsp_color,
                            ))
                            .into_any_element()
                    })
                    .content(move |_, _, _| lsp::details(&lsp_detail, &language_servers)),
            )
            .child(
                div()
                    .max_w(px(360.))
                    .truncate()
                    .child(self.state.notice.clone().unwrap_or_default()),
            )
            .when(!image, |bar| bar.child(div().child(position)))
            .child(div().child(autosave_status))
            .when_some(self.state.modified_file.as_ref(), |bar, path| {
                let time = self.state.modified_times.get(path).map(|time| {
                    chrono::DateTime::<chrono::Local>::from(*time)
                        .format("%Y-%m-%d %H:%M:%S")
                        .to_string()
                });
                bar.child(
                    div()
                        .flex_shrink_0()
                        .relative()
                        .whitespace_nowrap()
                        // Keep the timestamp column the same width while metadata is loading.
                        .child(div().invisible().child("最近修改 0000-00-00 00:00:00"))
                        .child(
                            div()
                                .absolute()
                                .top_0()
                                .left_0()
                                .child(format!("最近修改 {}", time.as_deref().unwrap_or("—"))),
                        ),
                )
            })
            .when(!image, |bar| {
                bar.child(div().child(line_ending))
                    .children(self.encoding_control(cx))
            })
            .when(
                !self.peer_editor(cx).read(cx).state.open_files.is_empty() && !image,
                |bar| {
                    bar.child(
                        div().child(crate::component::code_editor::language_label(
                            self.peer_editor(cx)
                                .read(cx)
                                .state
                                .selected_file
                                .relative_path(),
                        )),
                    )
                },
            )
            .when(!image, |bar| bar.child(div().child("4 spaces")))
    }
}
