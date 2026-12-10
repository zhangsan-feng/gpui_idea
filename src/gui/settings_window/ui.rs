use super::*;
use crate::gui::component::icon::sized as settings_icon;
use gpui_kit::{
    assets::IconName,
    component::{
        Disableable as _,
        button::{Button, ButtonVariants as _},
        checkbox::Checkbox,
        h_flex,
        input::{Input, Textarea},
        scroll::Scrollbar,
        v_flex,
    },
    prelude::*,
    *,
};

const BACKGROUND: u32 = 0xf7f8fa;
const BORDER: u32 = 0xe5e7eb;
const TEXT: u32 = 0x20242b;
const MUTED: u32 = 0x6b7280;

impl SettingsWindow {
    pub(in crate::gui) fn render_view(&self, cx: &mut Context<Self>) -> Div {
        v_flex()
            .flex_1()
            .min_h_0()
            .bg(crate::component::appearance::background(BACKGROUND))
            .text_size(crate::gui::component::appearance::ui_text_size(13.))
            .text_color(crate::component::appearance::foreground(TEXT))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .items_start()
                    .child(self.sidebar(cx))
                    .child(match self.page {
                        SettingsPage::LanguageServers => self.render_servers(cx),
                        SettingsPage::System => self.render_system(cx),
                        SettingsPage::General => self.content(cx),
                        SettingsPage::Editor => self.editor_content(cx),
                        SettingsPage::Appearance => self.render_appearance(cx),
                        SettingsPage::Fonts => self.render_fonts(cx),
                    }),
            )
            .when_some(self.error.clone(), |content, error| {
                content.child(
                    div()
                        .px_5()
                        .py_2()
                        .text_color(crate::component::appearance::foreground(0xd44352))
                        .child(error),
                )
            })
            .child(self.footer(cx))
    }

    fn matches_search(&self, cx: &Context<Self>) -> bool {
        let query = self.search.read(cx).value().trim().to_lowercase();
        query.is_empty() || GENERAL_SEARCH_TERMS.contains(&query)
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> Div {
        let matches = self.matches_search(cx);
        let query = self.search.read(cx).value().trim().to_lowercase();
        let matches_editor = query.is_empty() || EDITOR_SEARCH_TERMS.contains(&query);
        let matches_appearance = query.is_empty() || APPEARANCE_SEARCH_TERMS.contains(&query);
        let matches_fonts = query.is_empty() || FONT_SEARCH_TERMS.contains(&query);
        let matches_system = query.is_empty()
            || "系统设置 windows 右键 菜单 文件管理器 集成 explorer 默认应用 文件关联 txt py go js ts".contains(&query);
        let matches_lsp = query.is_empty()
            || "lsp 管理 语言服务器 server 版本 安装 更新 rust go java toml markdown python javascript typescript html css json yaml php intelephense pyright taplo marksman".contains(&query)
            || self.servers.iter().any(|server| format!("{} {}", server.name, server.languages).to_lowercase().contains(&query));
        v_flex()
            .w(px(220.))
            .h_full()
            .flex_shrink_0()
            .min_h_0()
            .bg(crate::component::appearance::background(0xf8fafc))
            .border_r_1()
            .border_color(crate::component::appearance::border(BORDER))
            .child(
                div()
                    .p_3()
                    .child(Input::new(&self.search).prefix(settings_icon(IconName::Search, 14.))),
            )
            .child(crate::gui::component::scroll::vertical_scroll_view(
                &self.sidebar_scroll,
                v_flex()
                    .id("settings-category-list")
                    .size_full()
                    .min_w_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.sidebar_scroll)
                    .pl_2()
                    .pr(px(8.) + Scrollbar::width())
                    .pb_3()
                    .gap_1()
                    .when(matches_appearance, |list| {
                        list.child(
                            h_flex()
                                .id("appearance-settings-category")
                                .h(px(36.))
                                .flex_shrink_0()
                                .items_center()
                                .gap_2()
                                .px_3()
                                .rounded_md()
                                .cursor_pointer()
                                .when(self.page == SettingsPage::Appearance, |row| {
                                    row.bg(crate::component::appearance::background(0xe8efff))
                                        .text_color(crate::component::appearance::foreground(
                                            0x1d4ed8,
                                        ))
                                })
                                .hover(|row| {
                                    row.bg(crate::component::appearance::background(0xeef2f7))
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.select_page(SettingsPage::Appearance, cx);
                                    cx.notify();
                                }))
                                .child(settings_icon(IconName::Palette, 15.))
                                .child("外观"),
                        )
                    })
                    .when(matches_fonts, |list| {
                        list.child(
                            h_flex()
                                .id("font-settings-category")
                                .h(px(36.))
                                .flex_shrink_0()
                                .items_center()
                                .gap_2()
                                .px_3()
                                .rounded_md()
                                .cursor_pointer()
                                .when(self.page == SettingsPage::Fonts, |row| {
                                    row.bg(crate::component::appearance::background(0xe8efff))
                                        .text_color(crate::component::appearance::foreground(
                                            0x1d4ed8,
                                        ))
                                })
                                .hover(|row| {
                                    row.bg(crate::component::appearance::background(0xeef2f7))
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.select_page(SettingsPage::Fonts, cx)
                                }))
                                .child(settings_icon(IconName::Type, 15.))
                                .child("字体"),
                        )
                    })
                    .when(matches, |list| {
                        list.child(
                            h_flex()
                                .id("general-settings-category")
                                .h(px(36.))
                                .flex_shrink_0()
                                .items_center()
                                .gap_2()
                                .px_3()
                                .rounded_md()
                                .text_color(crate::component::appearance::foreground(0x4b5563))
                                .when(self.page == SettingsPage::General, |row| {
                                    row.bg(crate::component::appearance::background(0xe8efff))
                                        .text_color(crate::component::appearance::foreground(
                                            0x1d4ed8,
                                        ))
                                        .font_weight(FontWeight::SEMIBOLD)
                                })
                                .cursor_pointer()
                                .hover(|row| {
                                    row.bg(crate::component::appearance::background(0xeef2f7))
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.select_page(SettingsPage::General, cx);
                                    cx.notify();
                                }))
                                .child(settings_icon(IconName::SlidersHorizontal, 15.))
                                .child("常规配置"),
                        )
                    })
                    .when(matches_editor, |list| {
                        list.child(
                            h_flex()
                                .id("editor-settings-category")
                                .h(px(36.))
                                .flex_shrink_0()
                                .items_center()
                                .gap_2()
                                .px_3()
                                .rounded_md()
                                .text_color(crate::component::appearance::foreground(0x4b5563))
                                .when(self.page == SettingsPage::Editor, |row| {
                                    row.bg(crate::component::appearance::background(0xe8efff))
                                        .text_color(crate::component::appearance::foreground(
                                            0x1d4ed8,
                                        ))
                                        .font_weight(FontWeight::SEMIBOLD)
                                })
                                .cursor_pointer()
                                .hover(|row| {
                                    row.bg(crate::component::appearance::background(0xeef2f7))
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.select_page(SettingsPage::Editor, cx);
                                    cx.notify();
                                }))
                                .child(settings_icon(IconName::Code, 15.))
                                .child("编辑器配置"),
                        )
                    })
                    .when(matches_lsp, |list| {
                        list.child(
                            h_flex()
                                .id("lsp-settings-category")
                                .h(px(36.))
                                .flex_shrink_0()
                                .items_center()
                                .px_3()
                                .font_weight(FontWeight::SEMIBOLD)
                                .rounded_md()
                                .text_color(crate::component::appearance::foreground(0x4b5563))
                                .gap_2()
                                .when(self.page == SettingsPage::LanguageServers, |row| {
                                    row.bg(crate::component::appearance::background(0xe8efff))
                                        .text_color(crate::component::appearance::foreground(
                                            0x1d4ed8,
                                        ))
                                })
                                .cursor_pointer()
                                .hover(|row| {
                                    row.bg(crate::component::appearance::background(0xeef2f7))
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.select_page(SettingsPage::LanguageServers, cx);
                                    cx.notify();
                                }))
                                .child(settings_icon(IconName::Code, 15.))
                                .child("LSP 管理"),
                        )
                    })
                    .when(matches_system, |list| {
                        list.child(
                            h_flex()
                                .id("system-settings-category")
                                .h(px(36.))
                                .flex_shrink_0()
                                .items_center()
                                .gap_2()
                                .px_3()
                                .rounded_md()
                                .text_color(crate::component::appearance::foreground(0x4b5563))
                                .when(self.page == SettingsPage::System, |row| {
                                    row.bg(crate::component::appearance::background(0xe8efff))
                                        .text_color(crate::component::appearance::foreground(
                                            0x1d4ed8,
                                        ))
                                        .font_weight(FontWeight::SEMIBOLD)
                                })
                                .cursor_pointer()
                                .hover(|row| {
                                    row.bg(crate::component::appearance::background(0xeef2f7))
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.select_page(SettingsPage::System, cx);
                                    this.manage_context_menu(
                                        crate::domain::settings::ContextMenuAction::Refresh,
                                        cx,
                                    );
                                    cx.notify();
                                }))
                                .child(settings_icon(IconName::Settings, 15.))
                                .child("系统设置"),
                        )
                    })
                    .when(
                        !matches
                            && !matches_editor
                            && !matches_lsp
                            && !matches_system
                            && !matches_appearance
                            && !matches_fonts,
                        |list| {
                            list.child(
                                div()
                                    .px_4()
                                    .py_3()
                                    .text_color(crate::component::appearance::foreground(MUTED))
                                    .child("未找到匹配的设置"),
                            )
                        },
                    ),
            ))
    }

    fn content(&self, cx: &mut Context<Self>) -> Div {
        v_flex()
            .h_full()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .child(crate::gui::component::panel::settings_header("常规配置"))
            .child(
                div()
                    .h(px(1.))
                    .mx_4()
                    .flex_shrink_0()
                    .bg(crate::component::appearance::border(BORDER)),
            )
            .child(crate::gui::component::scroll::vertical_scroll_view(
                &self.general_scroll,
                v_flex()
                    .id("general-settings-content")
                    .size_full()
                    .min_w_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.general_scroll)
                    .pt_5()
                    .pb_4()
                    .pl_4()
                    .pr(px(16.) + Scrollbar::width())
                    .gap_3()
                    .when(self.matches_search(cx), |content| {
                        content
                            .child(self.directory_filter_settings())
                            .child(self.proxy_settings(cx))
                    }),
            ))
    }

    fn directory_filter_settings(&self) -> Div {
        v_flex()
            .p_4().gap_3().rounded_lg()
            .bg(crate::component::appearance::background(0xffffff))
            .border_1().border_color(crate::component::appearance::border(BORDER))
            .child(div().font_weight(FontWeight::SEMIBOLD).child("忽略目录"))
            .child(div().text_color(crate::component::appearance::foreground(MUTED))
                .child("文件监听、项目统计和代码内容搜索会跳过匹配的目录及其子目录。"))
            .child(Textarea::new(&self.ignored_directories)
                .disabled(self.saving || self.system_busy || self.themes.busy()))
            .child(div().text_size(crate::gui::component::appearance::ui_text_size(12.))
                .text_color(crate::component::appearance::foreground(MUTED))
                .child("多个目录名称使用 ; 分隔；匹配项目内任意层级。不支持路径和通配符，留空清除自定义规则。"))
            .child(div().text_size(crate::gui::component::appearance::ui_text_size(12.))
                .text_color(crate::component::appearance::foreground(MUTED))
                .child("点击“应用”后立即生效，并刷新文件树及已加载的统计；不会隐藏文件树中的目录。"))
    }

    fn proxy_settings(&self, cx: &mut Context<Self>) -> Div {
        v_flex()
            .mt_4()
            .p_4()
            .gap_3()
            .rounded_lg()
            .bg(crate::component::appearance::background(0xffffff))
            .border_1()
            .border_color(crate::component::appearance::border(BORDER))
            .child(div().font_weight(FontWeight::SEMIBOLD).child("下载代理"))
            .child(
                Checkbox::new("lsp-download-proxy")
                    .checked(self.draft.lsp_proxy.enabled)
                    .disabled(self.saving || self.system_busy || self.themes.busy())
                    .label("为 LSP 下载使用代理")
                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                        this.draft.lsp_proxy.enabled = *checked;
                        this.error = None;
                        cx.notify();
                    })),
            )
            .child(
                v_flex()
                    .gap_2()
                    .pl_6()
                    .child(
                        div()
                            .text_color(crate::component::appearance::foreground(MUTED))
                            .child("代理地址"),
                    )
                    .child(
                        Input::new(&self.proxy_url)
                            .disabled(self.saving || !self.draft.lsp_proxy.enabled),
                    )
                    .child(
                        div()
                            .text_size(crate::gui::component::appearance::ui_text_size(12.))
                            .text_color(crate::component::appearance::foreground(MUTED))
                            .child("支持 HTTP / HTTPS 代理，包含协议、主机和端口。"),
                    ),
            )
            .child(
                div()
                    .pl_6()
                    .text_size(crate::gui::component::appearance::ui_text_size(12.))
                    .text_color(crate::component::appearance::foreground(MUTED))
                    .child("范围：LSP 版本检查、安装与更新下载，包含 npm 和 Go 安装。"),
            )
            .child(
                div()
                    .pl_6()
                    .text_size(crate::gui::component::appearance::ui_text_size(12.))
                    .text_color(crate::component::appearance::foreground(MUTED))
                    .child("应用后对新请求生效；关闭后沿用系统环境代理设置。"),
            )
    }

    fn footer(&self, cx: &mut Context<Self>) -> Div {
        h_flex()
            .h(px(52.))
            .flex_shrink_0()
            .px_5()
            .bg(crate::component::appearance::background(0xffffff))
            .gap_2()
            .items_center()
            .border_t_1()
            .border_color(crate::component::appearance::border(BORDER))
            .child(div().flex_1())
            .when(self.saving, |row| {
                row.child(
                    div()
                        .text_color(crate::component::appearance::foreground(MUTED))
                        .child("正在保存…"),
                )
            })
            .child(
                Button::new("settings-ok")
                    .primary()
                    .w(px(76.))
                    .label("确定")
                    .disabled(self.saving || self.system_busy || self.themes.busy())
                    .on_click(cx.listener(|this, _, window, cx| this.apply(true, window, cx))),
            )
            .child(
                Button::new("settings-cancel")
                    .w(px(76.))
                    .label("取消")
                    .disabled(self.saving || self.system_busy || self.themes.busy())
                    .on_click(|_, window, _| window.remove_window()),
            )
            .child(
                Button::new("settings-apply")
                    .w(px(76.))
                    .label("应用")
                    .disabled(
                        self.saving
                            || self.system_busy
                            || self.themes.busy()
                            || self.draft == self.saved,
                    )
                    .on_click(cx.listener(|this, _, window, cx| this.apply(false, window, cx))),
            )
    }
}
