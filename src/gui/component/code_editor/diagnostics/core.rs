use super::{EditorDiagnostics, HoverDiagnostic};
use crate::{
    application::editor::diagnostics::{self, ResolvedDiagnostic},
    data_context::DATA_CONTEXT,
    domain::language_server::DiagnosticSeverity,
};
use gpui_kit::component::input::{
    OverviewRulerDecoration, OverviewRulerLane, RangeDecoration, RangeDecorationStyle,
    TextDecoration,
};
use gpui_kit::{Context, HighlightStyle, Hsla, ScrollHandle, UnderlineStyle, Window, px, rgb};
use std::{ops::Range, time::Duration};

const HOVER_DELAY: Duration = Duration::from_millis(160);
const HIDE_GRACE_DELAY: Duration = Duration::from_millis(320);
const SYNC_DEBOUNCE: Duration = Duration::from_millis(350);

pub(super) fn is_dark_theme() -> bool {
    DATA_CONTEXT
        .settings
        .snapshot()
        .general
        .appearance
        .theme
        == crate::domain::settings::ColorTheme::Dark
}

fn wavy_color(severity: DiagnosticSeverity, dark: bool) -> Hsla {
    rgb(match (severity, dark) {
        (DiagnosticSeverity::Error, true) => 0xf87171,
        (DiagnosticSeverity::Error, false) => 0xdc2626,
        (DiagnosticSeverity::Warning, true) => 0xfbbf24,
        (DiagnosticSeverity::Warning, false) => 0xd97706,
        (DiagnosticSeverity::Information, true) => 0x60a5fa,
        (DiagnosticSeverity::Information, false) => 0x2563eb,
        (DiagnosticSeverity::Hint, true) => 0x94a3b8,
        (DiagnosticSeverity::Hint, false) => 0x64748b,
    })
    .into()
}

fn highlight_fill(severity: DiagnosticSeverity, dark: bool) -> Option<Hsla> {
    let (hex, alpha) = match (severity, dark) {
        (DiagnosticSeverity::Error, true) => (0xef4444, 0.16),
        (DiagnosticSeverity::Error, false) => (0xef4444, 0.10),
        (DiagnosticSeverity::Warning, true) => (0xf59e0b, 0.14),
        (DiagnosticSeverity::Warning, false) => (0xf59e0b, 0.10),
        (DiagnosticSeverity::Information | DiagnosticSeverity::Hint, _) => return None,
    };
    let mut color: Hsla = rgb(hex).into();
    color.a = alpha;
    Some(color)
}

fn ruler_color(severity: DiagnosticSeverity, dark: bool) -> Option<Hsla> {
    match severity {
        DiagnosticSeverity::Error | DiagnosticSeverity::Warning | DiagnosticSeverity::Information => {
            Some(wavy_color(severity, dark))
        }
        DiagnosticSeverity::Hint => None,
    }
}

fn underline_thickness(severity: DiagnosticSeverity) -> gpui_kit::Pixels {
    match severity {
        DiagnosticSeverity::Error => px(1.25),
        DiagnosticSeverity::Warning => px(1.2),
        DiagnosticSeverity::Information => px(1.1),
        DiagnosticSeverity::Hint => px(1.0),
    }
}

impl EditorDiagnostics {
    pub(super) fn refresh(&mut self, force: bool, cx: &mut Context<Self>) {
        let Some(editor) = self.editor.upgrade() else {
            return;
        };
        let dark = is_dark_theme();
        let (revision, raw) = diagnostics::diagnostics_for_path(&self.path);
        if !force && revision == self.last_revision && dark == self.last_dark {
            return;
        }
        self.last_revision = revision;
        self.last_dark = dark;
        let text = editor.read(cx).text().clone();
        let resolved = diagnostics::resolve_ranges(&text, &raw);
        tracing::debug!(
            path = %self.path.display(),
            revision,
            raw_count = raw.len(),
            resolved_count = resolved.len(),
            "editor diagnostics refreshed"
        );
        self.resolved = resolved;
        self.apply_decorations(dark, cx);
        if let Some(current) = &self.hover {
            let offset = current.anchor_range.start;
            let matches = self.diagnostics_at(offset);
            if matches.is_empty() {
                self.dismiss_hover(cx);
            } else {
                let anchor_range = anchor_range_for(&matches);
                self.hover = Some(HoverDiagnostic {
                    anchor_range,
                    items: matches,
                    scroll: current.scroll.clone(),
                });
                cx.notify();
            }
        }
    }

    pub(super) fn check_theme_change(&mut self, cx: &mut Context<Self>) {
        let dark = is_dark_theme();
        if dark != self.last_dark {
            self.last_dark = dark;
            self.apply_decorations(dark, cx);
            if self.hover.is_some() {
                cx.notify();
            }
        }
    }

    fn apply_decorations(&self, dark: bool, cx: &mut Context<Self>) {
        if self.resolved.is_empty() {
            self.wavy_decorations.clear(cx);
            self.highlight_decorations.clear(cx);
            self.ruler_decorations.clear(cx);
            return;
        }
        // Paint lower severities first so errors always win on overlapping spans.
        let mut paint_order: Vec<&ResolvedDiagnostic> = self.resolved.iter().collect();
        paint_order.sort_by(|left, right| {
            right
                .diagnostic
                .severity
                .cmp(&left.diagnostic.severity)
                .then_with(|| left.range.start.cmp(&right.range.start))
        });

        let mut wavy = Vec::with_capacity(paint_order.len());
        let mut highlights = Vec::new();
        let mut ruler = Vec::new();
        for entry in paint_order {
            let severity = entry.diagnostic.severity;
            wavy.push(TextDecoration::new(
                entry.range.clone(),
                HighlightStyle {
                    underline: Some(UnderlineStyle {
                        color: Some(wavy_color(severity, dark)),
                        thickness: underline_thickness(severity),
                        wavy: true,
                    }),
                    ..Default::default()
                },
            ));
            if let Some(fill) = highlight_fill(severity, dark) {
                highlights.push(
                    RangeDecoration::new(entry.range.clone())
                        .with_style(RangeDecorationStyle::Fill)
                        .with_color(fill),
                );
            }
            if let Some(color) = ruler_color(severity, dark) {
                ruler.push(
                    OverviewRulerDecoration::new(entry.range.clone())
                        .with_lane(OverviewRulerLane::Right)
                        .with_color(color),
                );
            }
        }
        self.wavy_decorations.set(wavy, cx);
        self.highlight_decorations.set(highlights, cx);
        self.ruler_decorations.set(ruler, cx);
    }

    pub(super) fn on_document_change(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dismiss_hover(cx);
        if !self.resolved.is_empty() && self.wavy_decorations.get_ranges(cx).is_empty() {
            // `EditorState::set_value` clears all decoration collections; restore them.
            self.refresh(true, cx);
        }
        let Some(editor) = self.editor.upgrade() else {
            return;
        };
        let text = editor.read(cx).text().clone();
        let path = self.path.clone();
        self.sync_generation = self.sync_generation.wrapping_add(1);
        let generation = self.sync_generation;
        let executor = cx.background_executor().clone();
        self.sync_task = Some(cx.spawn_in(window, async move |this, cx| {
            executor.timer(SYNC_DEBOUNCE).await;
            let current = this
                .read_with(cx, |this, _| this.sync_generation == generation)
                .unwrap_or(false);
            if !current {
                return;
            }
            diagnostics::sync_document(path, text);
        }));
    }

    pub(super) fn diagnostics_at(&self, offset: usize) -> Vec<ResolvedDiagnostic> {
        let mut matches: Vec<ResolvedDiagnostic> = self
            .resolved
            .iter()
            .filter(|entry| entry.range.start <= offset && offset < entry.range.end)
            .cloned()
            .collect();
        matches.sort_by(|left, right| {
            left.diagnostic
                .severity
                .cmp(&right.diagnostic.severity)
                .then_with(|| left.range.len().cmp(&right.range.len()))
                .then_with(|| left.range.start.cmp(&right.range.start))
        });
        matches
    }

    pub(super) fn keep_hover_open(&mut self) {
        self.hide_generation = self.hide_generation.wrapping_add(1);
        self.hide_task = None;
        self.hover_generation = self.hover_generation.wrapping_add(1);
        self.hover_task = None;
    }

    pub(super) fn schedule_dismiss_hover(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.hover_generation = self.hover_generation.wrapping_add(1);
        self.hover_task = None;
        if self.hover.is_none() || self.hide_task.is_some() {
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
                this.dismiss_hover(cx);
            });
        }));
    }

    pub(super) fn update_hover(
        &mut self,
        offset: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(offset) = offset else {
            self.schedule_dismiss_hover(window, cx);
            return;
        };
        let matches = self.diagnostics_at(offset);
        if matches.is_empty() {
            self.schedule_dismiss_hover(window, cx);
            return;
        }
        if self
            .hover
            .as_ref()
            .is_some_and(|current| current.items == matches)
        {
            self.keep_hover_open();
            return;
        }
        let anchor_range = anchor_range_for(&matches);
        self.hover_generation = self.hover_generation.wrapping_add(1);
        let generation = self.hover_generation;
        if self.hover.is_some() {
            self.keep_hover_open();
            self.hover = Some(HoverDiagnostic {
                anchor_range,
                items: matches,
                scroll: ScrollHandle::new(),
            });
            cx.notify();
            return;
        }
        let executor = cx.background_executor().clone();
        self.hover_task = Some(cx.spawn_in(window, async move |this, cx| {
            executor.timer(HOVER_DELAY).await;
            let _ = this.update(cx, |this, cx| {
                if this.hover_generation != generation {
                    return;
                }
                this.keep_hover_open();
                this.hover = Some(HoverDiagnostic {
                    anchor_range,
                    items: matches,
                    scroll: ScrollHandle::new(),
                });
                cx.notify();
            });
        }));
    }

    pub(super) fn dismiss_hover(&mut self, cx: &mut Context<Self>) {
        self.hover_generation = self.hover_generation.wrapping_add(1);
        self.hide_generation = self.hide_generation.wrapping_add(1);
        self.hover_task = None;
        self.hide_task = None;
        self.popup_bounds.set(None);
        self.trigger_bounds.set(None);
        if self.hover.take().is_some() {
            cx.notify();
        }
    }

    pub(super) fn has_hover(&self) -> bool {
        self.hover.is_some()
    }
}

fn anchor_range_for(items: &[ResolvedDiagnostic]) -> Range<usize> {
    items
        .iter()
        .min_by_key(|item| item.range.len())
        .map(|item| item.range.clone())
        .unwrap_or(0..0)
}
