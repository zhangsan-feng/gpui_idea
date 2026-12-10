use super::CodeSearchWindow;
use crate::application::{
    APPLICATION,
    lifecycle::{run_application, wait_timer},
};
use crate::domain::project::ContentMatch;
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
