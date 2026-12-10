use super::CompletionDropdown;
use crate::application::{completion, lifecycle::run_application};
use gpui_kit::component::input::{EditorState, InputEditsEvent, InputEvent};
use gpui_kit::{Context, Entity, Focusable as _, Window};
use lsp_types::CompletionItem;
use std::time::Duration;

impl CompletionDropdown {
    pub(crate) fn new(
        editor: &Entity<EditorState>,
        language: &'static str,
        path: std::path::PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let changes = cx.subscribe_in(
            editor,
            window,
            |this, editor, event: &InputEditsEvent, window, cx| {
                let skip = std::mem::take(&mut this.skip_next_change);
                this.dismiss(cx);
                let state = editor.read(cx);
                let offset = state.cursor();
                // Continue gopls directory candidates after accepting a completion.
                if skip {
                    if this.language == "go"
                        && state.text().chars_at(offset).reversed().next() == Some('/')
                    {
                        this.request(false, window, cx);
                    }
                    return;
                }
                // Map the caret back through batched edits to find the edit that
                // inserted the character immediately before it.
                let mut edit_offset = offset;
                for (edit, _) in event.edits().iter().rev() {
                    if edit_offset <= edit.start_byte {
                        continue;
                    }
                    if edit_offset <= edit.new_end_byte {
                        this.request(false, window, cx);
                        break;
                    }
                    edit_offset = edit.old_end_byte + (edit_offset - edit.new_end_byte);
                }
            },
        );
        let blur = cx.subscribe(editor, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Blur) {
                this.dismiss(cx);
            }
        });
        let movement = cx.observe(editor, |this, editor, cx| {
            let editor = editor.read(cx);
            if editor.cursor() != this.offset
                || !editor.selected_range().is_empty()
                || !editor.is_editable()
            {
                this.dismiss(cx);
            }
        });
        Self {
            editor: editor.downgrade(),
            language,
            path,
            cancellation: None,
            items: vec![],
            selected: 0,
            offset: editor.read(cx).cursor(),
            generation: 0,
            skip_next_change: false,
            scroll: Default::default(),
            request: None,
            pending: false,
            _subscriptions: vec![changes, blur, movement],
        }
    }

    pub(crate) fn dismiss(&mut self, cx: &mut Context<Self>) {
        if let Some(cancelled) = self.cancellation.take() {
            cancelled.send_replace(true);
        }
        self.generation = self.generation.wrapping_add(1);
        self.request = None;
        self.pending = false;
        if !self.items.is_empty() {
            self.items.clear();
            cx.notify();
        }
    }

    pub(crate) fn request(&mut self, manual: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.dismiss(cx);
        let Some(editor) = self.editor.upgrade() else {
            return;
        };
        let state = editor.read(cx);
        if !state.is_editable()
            || !state.focus_handle(cx).is_focused(window)
            || !state.selected_range().is_empty()
        {
            return;
        }
        let offset = state.cursor();
        if !manual && !completion::should_auto_trigger(self.language, state.text(), offset) {
            return;
        }
        let text = state.text().clone();
        self.offset = offset;
        let generation = self.generation;
        let language = self.language;
        let path = self.path.clone();
        tracing::debug!(language, %offset, manual, path = %path.display(), "code completion requested");
        let (cancelled, cancellation) = tokio::sync::watch::channel(false);
        self.cancellation = Some(cancelled);
        let executor = cx.background_executor().clone();
        self.pending = true;
        self.request = Some(cx.spawn_in(window, async move |this, cx| {
            executor.timer(Duration::from_millis(100)).await;
            let result = run_application(async move {
                completion::complete(path, text, offset, language, cancellation).await
            })
            .await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.generation != generation {
                    return;
                }
                this.pending = false;
                let Some(editor) = this.editor.upgrade() else {
                    return;
                };
                let editor = editor.read(cx);
                if editor.cursor() != offset
                    || !editor.is_editable()
                    || !editor.focus_handle(cx).is_focused(window)
                    || !editor.selected_range().is_empty()
                {
                    return;
                }
                match result {
                    Ok(items) => {
                        this.items = items;
                        this.selected = 0;
                        this.scroll
                            .set_offset(gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(0.)));
                        cx.notify();
                    }
                    Err(error) => {
                        tracing::debug!(%error, language, "code completion request failed")
                    }
                }
            });
        }));
    }

    pub(crate) fn choose(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(candidate) = self.items.get(index).cloned() else {
            return;
        };
        if !candidate.needs_resolution() {
            self.insert(candidate.item, window, cx);
            return;
        }
        let Some(editor) = self.editor.upgrade() else {
            return;
        };
        let text = editor.read(cx).text().clone();
        self.dismiss(cx);
        let generation = self.generation;
        let (cancelled, cancellation) = tokio::sync::watch::channel(false);
        self.cancellation = Some(cancelled);
        self.pending = true;
        self.request = Some(cx.spawn_in(window, async move |this, cx| {
            let result = run_application(candidate.resolve(text, cancellation)).await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.generation != generation {
                    return;
                }
                match result {
                    Ok(item) => this.insert(item, window, cx),
                    Err(error) => {
                        tracing::debug!(%error, "Completion item resolution failed");
                        this.dismiss(cx);
                    }
                }
            });
        }));
    }

    fn insert(&mut self, item: CompletionItem, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.editor.upgrade() else {
            self.dismiss(cx);
            return;
        };
        let state = editor.read(cx);
        if state.cursor() != self.offset
            || !state.is_editable()
            || !state.focus_handle(cx).is_focused(window)
            || !state.selected_range().is_empty()
        {
            self.dismiss(cx);
            return;
        }
        let Some((item, caret)) = completion::prepare_insertion(item, state.text(), self.offset)
        else {
            self.dismiss(cx);
            return;
        };
        self.skip_next_change = true;
        self.dismiss(cx);
        let offset = self.offset;
        editor.update(cx, |editor, cx| {
            editor.insert_completion(&item, offset..offset, window, cx);
            if let Some(selection) = caret {
                editor.set_selected_range(selection, cx);
            }
        });
    }

    pub(crate) fn move_selection(&mut self, down: bool, cx: &mut Context<Self>) -> bool {
        if self.items.is_empty() {
            return false;
        }
        self.selected = if down {
            (self.selected + 1) % self.items.len()
        } else {
            (self.selected + self.items.len() - 1) % self.items.len()
        };
        self.scroll.scroll_to_item(self.selected);
        cx.notify();
        true
    }
}
