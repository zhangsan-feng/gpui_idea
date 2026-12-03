use super::{Highlights, Snapshot};
use crate::application::{editor::highlights, lifecycle::run_application};
use gpui_kit::{
    Context, Focusable as _, Window,
    component::input::{EditorState, RangeDecoration, RangeDecorationStyle},
};
use ropey::LineType;
use std::{ops::Range, time::Duration};

fn visible_byte_range(state: &EditorState) -> Option<Range<usize>> {
    let rows = state.visible_row_range()?;
    let text = state.text();
    let lines = text.len_lines(LineType::LF);
    if lines == 0 || rows.start >= lines {
        return None;
    }
    let start = text.line_to_byte_idx(rows.start, LineType::LF);
    let end_row = rows.end.min(lines);
    let end = if end_row < lines {
        text.line_to_byte_idx(end_row, LineType::LF)
    } else {
        text.len()
    };
    (start < end).then_some(start..end)
}

impl Highlights {
    pub(super) fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.editor.upgrade() else {
            return;
        };
        let state = editor.read(cx);
        let visible = visible_byte_range(state);
        let snapshot = Snapshot {
            text: state.text().clone(),
            selection: state.selected_range(),
            cursor: state.cursor(),
            focused: state.focus_handle(cx).is_focused(window),
            dark: crate::data_context::DATA_CONTEXT
                .settings
                .snapshot()
                .general
                .appearance
                .theme
                == crate::domain::settings::ColorTheme::Dark,
        };
        let snapshot_changed = self.snapshot.as_ref() != Some(&snapshot);
        let visible_changed = self.bracket_visible != visible;
        // Decoration updates notify the editor too; ignore those notifications.
        if !snapshot_changed && !visible_changed {
            return;
        }
        let focused = snapshot.focused;
        let selection = snapshot.selection.clone();
        let cursor = snapshot.cursor;
        let text = snapshot.text.clone();
        if snapshot_changed {
            self.snapshot = Some(snapshot);
        }
        self.bracket_visible = visible.clone();

        if snapshot_changed || visible_changed {
            if let Some(cancel) = self.bracket_cancellation.take() {
                cancel.send_replace(true);
            }
            self.bracket_pending = None;
            self.bracket_generation = self.bracket_generation.wrapping_add(1);
            let bracket_generation = self.bracket_generation;
            self.bracket_decorations.clear(cx);
            if focused
                && let Some(visible) = visible
                && highlights::has_bracket_candidate(&text, &selection, cursor, &visible)
            {
                let bracket_path = self.path.clone();
                let bracket_text = text.clone();
                let bracket_selection = selection.clone();
                let (cancel, cancelled) = tokio::sync::watch::channel(false);
                self.bracket_cancellation = Some(cancel);
                self.bracket_pending = Some(cx.spawn_in(window, async move |this, cx| {
                    let result = run_application(async move {
                        highlights::resolve_brackets(
                            bracket_path,
                            bracket_text,
                            bracket_selection,
                            cursor,
                            visible,
                            cancelled,
                        )
                        .await
                    })
                    .await;
                    let _ = this.update_in(cx, |this, window, cx| {
                        if bracket_generation != this.bracket_generation {
                            return;
                        }
                        let Some(editor) = this.editor.upgrade() else {
                            return;
                        };
                        let state = editor.read(cx);
                        let Some(snapshot) = &this.snapshot else {
                            return;
                        };
                        if !state.focus_handle(cx).is_focused(window)
                            || state.text() != &snapshot.text
                            || state.selected_range() != snapshot.selection
                            || state.cursor() != snapshot.cursor
                            || visible_byte_range(state) != this.bracket_visible
                        {
                            return;
                        }
                        match result {
                            Ok(Some([open, close])) => {
                                let mut fill: gpui_kit::Hsla =
                                    gpui_kit::rgb(if snapshot.dark { 0x2dd4bf } else { 0x06b6d4 })
                                        .into();
                                fill.a = if snapshot.dark { 0.22 } else { 0.18 };
                                let mut frame: gpui_kit::Hsla =
                                    gpui_kit::rgb(if snapshot.dark { 0x2dd4bf } else { 0x0891b2 })
                                        .into();
                                frame.a = if snapshot.dark { 0.60 } else { 0.55 };
                                tracing::debug!(
                                    open = ?open,
                                    close = ?close,
                                    "editor bracket highlights applied"
                                );
                                this.bracket_decorations.set(
                                    vec![
                                        RangeDecoration::new(open.clone())
                                            .with_style(RangeDecorationStyle::Fill)
                                            .with_color(fill),
                                        RangeDecoration::new(open)
                                            .with_style(RangeDecorationStyle::Frame)
                                            .with_color(frame),
                                        RangeDecoration::new(close.clone())
                                            .with_style(RangeDecorationStyle::Fill)
                                            .with_color(fill),
                                        RangeDecoration::new(close)
                                            .with_style(RangeDecorationStyle::Frame)
                                            .with_color(frame),
                                    ],
                                    cx,
                                );
                            }
                            Ok(None) => {}
                            Err(error) => {
                                tracing::debug!(%error, "editor bracket highlight request skipped")
                            }
                        }
                    });
                }));
            }
        }

        if !snapshot_changed {
            return;
        }
        if let Some(cancel) = self.cancellation.take() {
            cancel.send_replace(true);
        }
        self.pending = None;
        self.generation = self.generation.wrapping_add(1);
        let generation = self.generation;
        self.decorations.clear(cx);
        if !focused {
            return;
        }
        let path = self.path.clone();
        let executor = cx.background_executor().clone();
        let (cancel, cancelled) = tokio::sync::watch::channel(false);
        self.cancellation = Some(cancel);
        self.pending = Some(cx.spawn_in(window, async move |this, cx| {
            executor
                .timer(Duration::from_millis(if selection.is_empty() {
                    250
                } else {
                    100
                }))
                .await;
            let result = run_application(async move {
                highlights::resolve(path, text, selection, cursor, cancelled).await
            })
            .await;
            let _ = this.update_in(cx, |this, window, cx| {
                if generation != this.generation {
                    return;
                }
                let Some(editor) = this.editor.upgrade() else {
                    return;
                };
                let state = editor.read(cx);
                let Some(snapshot) = &this.snapshot else {
                    return;
                };
                if !state.focus_handle(cx).is_focused(window)
                    || state.text() != &snapshot.text
                    || state.selected_range() != snapshot.selection
                    || state.cursor() != snapshot.cursor
                {
                    return;
                }
                match result {
                    Ok(ranges) => {
                        let mut color: gpui_kit::Hsla =
                            gpui_kit::rgb(if snapshot.dark { 0x60a5fa } else { 0x3b82f6 }).into();
                        color.a = if snapshot.dark { 0.22 } else { 0.14 };
                        tracing::debug!(
                            count = ranges.len(),
                            selected = !snapshot.selection.is_empty(),
                            "editor occurrence highlights applied"
                        );
                        this.decorations.set(
                            ranges
                                .into_iter()
                                .map(|range| {
                                    RangeDecoration::new(range)
                                        .with_style(RangeDecorationStyle::Fill)
                                        .with_color(color)
                                })
                                .collect(),
                            cx,
                        );
                    }
                    Err(error) => {
                        tracing::debug!(%error, "editor occurrence highlight request skipped")
                    }
                }
            });
        }));
    }
}

impl Drop for Highlights {
    fn drop(&mut self) {
        if let Some(cancel) = self.cancellation.take() {
            cancel.send_replace(true);
        }
        if let Some(cancel) = self.bracket_cancellation.take() {
            cancel.send_replace(true);
        }
    }
}
