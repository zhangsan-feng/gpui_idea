use super::CodeSearchWindow;
use crate::application::{
    APPLICATION,
    lifecycle::{run_application, wait_timer},
};
use crate::domain::project::{ContentMatch, ContentReplace, ContentSearchHit};
use gpui_kit::component::WindowExt as _;
use gpui_kit::{Context, Window};
use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

// Keep IDs unique when a window is reopened while its previous search is running.
static NEXT_REQUEST: AtomicU64 = AtomicU64::new(1);

impl CodeSearchWindow {
    pub(super) fn set_query(&mut self, query: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| {
            input.set_value(query.to_owned(), window, cx);
            input.focus(window, cx);
        });
        self.search(cx);
    }

    pub(super) fn search(&mut self, cx: &mut Context<Self>) {
        if self.replacing {
            return;
        }
        self.search_cancel.take();
        let request = NEXT_REQUEST.fetch_add(1, Ordering::Relaxed);
        self.request = request;
        let query = self.input.read(cx).value().to_string();
        self.loading = !query.is_empty();
        self.results.clear();
        self.results_scroll
            .set_offset(gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(0.)));
        self.truncated = false;
        self.error = None;
        tracing::debug!(
            request,
            query_len = query.len(),
            "code search input changed"
        );
        cx.notify();
        if !self.loading {
            return;
        }
        // Dropping the sender cancels the scan when the query changes or the window closes.
        let (sender, cancel) = tokio::sync::watch::channel(());
        self.search_cancel = Some(sender);
        cx.spawn(async move |this, cx| {
            let result = async {
                wait_timer("code-search-debounce", Duration::from_millis(180)).await?;
                if cancel.has_changed().is_err() {
                    return Ok(None);
                }
                run_application(async move {
                    APPLICATION
                        .project
                        .search_content(query, request, cancel)
                        .await
                })
                .await
            }
            .await;
            let _ = this.update(cx, |this, cx| {
                if this.request != request {
                    tracing::debug!(request, "code search stale completion ignored");
                    return;
                }
                this.search_cancel.take();
                this.loading = false;
                match result {
                    Ok(Some(snapshot)) => {
                        this.results = snapshot.matches;
                        this.truncated = snapshot.truncated;
                        this.error = snapshot.error;
                        tracing::debug!(
                            request,
                            matches = this.results.len(),
                            "code search results applied"
                        );
                    }
                    Ok(None) => {}
                    Err(error) => {
                        tracing::warn!(request, %error, "code search failed");
                        this.error = Some(format!("搜索失败：{error:#}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn can_replace(&self, cx: &gpui_kit::App) -> bool {
        !self.loading
            && !self.replacing
            && self.error.is_none()
            && (!self.results.is_empty() || self.truncated)
            && self.input.read(cx).value() != self.replacement.read(cx).value()
    }

    pub(super) fn confirm_replace_all(&self, window: &mut Window, cx: &mut Context<Self>) {
        use gpui_kit::component::{
            button::{Button, ButtonVariants},
            h_flex,
        };
        use gpui_kit::{ParentElement as _, Styled as _};

        if !self.can_replace(cx) || window.has_active_dialog(cx) {
            return;
        }
        let view = cx.weak_entity();
        let request = self.request;
        window.open_dialog(cx, move |dialog, _, _| {
            let view = view.clone();
            dialog
                .title("全部替换")
                .w(gpui_kit::px(420.))
                .child(
                    gpui_kit::div()
                        .child("替换将写入项目中所有匹配的文件。有未保存修改的文件会被跳过。"),
                )
                .footer(
                    h_flex()
                        .gap_2()
                        .child(
                            Button::new("cancel-replace-all")
                                .label("取消")
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        )
                        .child(
                            Button::new("confirm-replace-all")
                                .label("全部替换")
                                .primary()
                                .on_click(move |_, window, cx| {
                                    window.close_dialog(cx);
                                    let _ = view.update(cx, |this, cx| {
                                        if this.request == request {
                                            this.replace(None, cx);
                                        }
                                    });
                                }),
                        ),
                )
        });
    }

    pub(super) fn replace(&mut self, target: Option<ContentSearchHit>, cx: &mut Context<Self>) {
        if !self.can_replace(cx) {
            return;
        }
        let edit = ContentReplace {
            query: self.input.read(cx).value().to_string(),
            replacement: self.replacement.read(cx).value().to_string(),
            target,
        };
        self.replacing = true;
        self.replace_status = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = run_application(APPLICATION.project.replace_content(edit)).await;
            let _ = this.update(cx, |this, cx| {
                this.replacing = false;
                this.replace_status = Some(match result {
                    Ok(outcome) => {
                        let mut message = format!(
                            "已在 {} 个文件中替换 {} 处",
                            outcome.changed_paths.len(),
                            outcome.replacements
                        );
                        if let Some(error) = outcome.first_error {
                            message.push_str(&format!(
                                " · 跳过 {} 个文件（{}）",
                                outcome.skipped, error
                            ));
                        }
                        if outcome.truncated {
                            message.push_str(" · 已达到项目扫描上限");
                        }
                        (message, outcome.skipped > 0 || outcome.truncated)
                    }
                    Err(error) => {
                        tracing::warn!(%error, "code replacement failed");
                        (format!("替换失败：{error:#}"), true)
                    }
                });
                this.search(cx);
            });
        })
        .detach();
    }

    pub(super) fn open_match(
        &mut self,
        result: ContentMatch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(parent) = self.parent.upgrade() else {
            return;
        };
        crate::event_bus::EVENT_BUS.gui_event.send(
            parent.entity_id(),
            crate::event_bus::gui_event::GuiEvent::Editor(
                crate::gui::main_window::content_area::editor::Event::OpenContentMatch(result),
            ),
        );
        let _ = self
            .parent_window
            .update(cx, |_, window, _| window.activate_window());
        window.remove_window();
    }
}
