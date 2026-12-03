use super::{ActiveHover, EditorHover, RenderedHoverSection};
use crate::application::{
    editor::hover::{self, HoverSection},
    lifecycle::run_application,
};
use gpui_kit::{
    Context, HighlightStyle, ScrollHandle, Window,
    component::{ActiveTheme as _, highlighter::SyntaxHighlighter, input::Rope},
};
use std::{ops::Range, time::Duration};

const HOVER_DELAY: Duration = Duration::from_millis(240);
const HIDE_GRACE_DELAY: Duration = Duration::from_millis(320);

fn highlight_code(
    language: &str,
    raw_code: &str,
    cx: &gpui_kit::App,
) -> (String, Vec<(Range<usize>, HighlightStyle)>) {
    let text = raw_code.replace('\t', "    ");
    if text.is_empty() {
        return (text, Vec::new());
    }
    let rope = Rope::from(text.as_str());
    let mut highlighter = SyntaxHighlighter::new(language);
    highlighter.update(None, &rope, None);
    let styles = highlighter.styles(&(0..rope.len()), cx.theme().highlight_theme.as_ref());
    (text, styles)
}

impl EditorHover {
    pub(super) fn keep_open(&mut self) {
        self.hide_generation = self.hide_generation.wrapping_add(1);
        self.hide_task = None;
        self.generation = self.generation.wrapping_add(1);
        self.pending_word = None;
        self.pending_task = None;
        if let Some(cancel) = self.cancellation.take() {
            cancel.send_replace(true);
        }
    }

    pub(super) fn schedule_dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Cancel any pending open request immediately when pointer leaves the symbol.
        self.generation = self.generation.wrapping_add(1);
        self.pending_word = None;
        self.pending_task = None;
        if let Some(cancel) = self.cancellation.take() {
            cancel.send_replace(true);
        }
        if self.active.is_none() {
            return;
        }
        if self.hide_task.is_some() {
            return;
        }
        self.hide_generation = self.hide_generation.wrapping_add(1);
        let hide_generation = self.hide_generation;
        let executor = cx.background_executor().clone();
        self.hide_task = Some(cx.spawn_in(window, async move |this, cx| {
            executor.timer(HIDE_GRACE_DELAY).await;
            let _ = this.update(cx, |this, cx| {
                if this.hide_generation != hide_generation {
                    return;
                }
                this.dismiss(cx);
            });
        }));
    }

    pub(super) fn handle_pointer_offset(
        &mut self,
        offset: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(offset) = offset else {
            self.schedule_dismiss(window, cx);
            return;
        };
        let Some(editor) = self.editor.upgrade() else {
            self.dismiss(cx);
            return;
        };
        if super::super::diagnostics::has_diagnostic_at(&editor, offset, cx) {
            self.dismiss(cx);
            return;
        }
        let text = editor.read(cx).text().clone();
        let Some(word_range) = hover::identifier_range_at(&text, offset) else {
            self.schedule_dismiss(window, cx);
            return;
        };
        if self
            .active
            .as_ref()
            .is_some_and(|active| active.word_range == word_range)
        {
            self.keep_open();
            return;
        }
        if self.pending_word.as_ref() == Some(&word_range) {
            return;
        }

        if let Some(cancel) = self.cancellation.take() {
            cancel.send_replace(true);
        }
        self.pending_task = None;
        self.pending_word = Some(word_range.clone());
        self.generation = self.generation.wrapping_add(1);
        let generation = self.generation;
        let path = self.path.clone();
        let executor = cx.background_executor().clone();
        let (cancel, cancelled) = tokio::sync::watch::channel(false);
        self.cancellation = Some(cancel);
        let delay = if self.active.is_some() {
            Duration::from_millis(120)
        } else {
            HOVER_DELAY
        };

        self.pending_task = Some(cx.spawn_in(window, async move |this, cx| {
            executor.timer(delay).await;
            let still_current = this
                .read_with(cx, |this, _| this.generation == generation)
                .unwrap_or(false);
            if !still_current {
                return;
            }
            let result = run_application(hover::resolve(path, text.clone(), offset, cancelled)).await;
            let _ = this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                this.pending_word = None;
                let Some(editor) = this.editor.upgrade() else {
                    this.dismiss(cx);
                    return;
                };
                if editor.read(cx).text() != &text
                    || super::super::completion::is_open(&editor, cx)
                    || super::super::diagnostics::has_diagnostic_at(&editor, offset, cx)
                {
                    this.dismiss(cx);
                    return;
                }
                match result {
                    Ok(Some(info)) => {
                        this.keep_open();
                        let sections = info
                            .sections
                            .into_iter()
                            .map(|section| match section {
                                HoverSection::Code { language, code } => {
                                    let (code, highlights) = highlight_code(&language, &code, cx);
                                    RenderedHoverSection::Code {
                                        text: code,
                                        highlights,
                                    }
                                }
                                HoverSection::Text(text) => RenderedHoverSection::Text(text),
                                HoverSection::Divider => RenderedHoverSection::Divider,
                            })
                            .collect();
                        this.active = Some(ActiveHover {
                            anchor_range: info.range,
                            word_range,
                            sections,
                            scroll: ScrollHandle::new(),
                        });
                        cx.notify();
                    }
                    Ok(None) => {
                        this.dismiss(cx);
                    }
                    Err(error) => {
                        tracing::debug!(%error, "LSP hover request skipped");
                        this.dismiss(cx);
                    }
                }
            });
        }));
    }

    pub(super) fn dismiss(&mut self, cx: &mut Context<Self>) {
        self.generation = self.generation.wrapping_add(1);
        self.hide_generation = self.hide_generation.wrapping_add(1);
        self.pending_word = None;
        self.pending_task = None;
        self.hide_task = None;
        if let Some(cancel) = self.cancellation.take() {
            cancel.send_replace(true);
        }
        self.popup_bounds.set(None);
        self.trigger_bounds.set(None);
        if self.active.take().is_some() {
            cx.notify();
        }
    }

    pub(super) fn has_active(&self) -> bool {
        self.active.is_some()
    }
}
