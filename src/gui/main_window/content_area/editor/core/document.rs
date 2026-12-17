use crate::application::APPLICATION;
use crate::data_context::DATA_CONTEXT;
use crate::gui::main_window::ProjectFile;
use crate::gui::main_window::content_area::editor::Editor;
use crate::{
    application::lifecycle::run_application, domain::document::DocumentDataContextSnapshot,
};
use gpui_kit::component::input::{EditorState, InputEvent, Position, RopeExt as _, TabSize};
use gpui_kit::{AppContext as _, Context, Window, point, px};
use std::{sync::Arc, time::Instant};

impl Editor {
    pub(in crate::gui::main_window::content_area::editor) fn document_for(
        &self,
        file: &ProjectFile,
    ) -> Option<Arc<DocumentDataContextSnapshot>> {
        DATA_CONTEXT
            .documents
            .snapshot(&file.path(DATA_CONTEXT.project_root()))
    }

    pub(in crate::gui) fn select_file(
        &mut self,
        file: ProjectFile,
        window: &mut Window,
        cx: &mut Context<Editor>,
    ) {
        if self.peer_window_bar(cx).read(cx).state.closing
            || self.peer_window_bar(cx).read(cx).state.close_prompt_open
        {
            return;
        }
        if !self.can_select_file(&file, cx) {
            self.send(crate::event_bus::gui_event::GuiEvent::BottomSidebar(
                crate::gui::main_window::bottom_sidebar::Event::Notice(Some(
                    "文件正在移动，请稍后打开".into(),
                )),
            ));
            crate::event_bus::EVENT_BUS.refresh_gui.notify(&[
                crate::event_bus::refresh_gui::GuiComponent::Editor,
                crate::event_bus::refresh_gui::GuiComponent::FileTree,
                crate::event_bus::refresh_gui::GuiComponent::BottomSidebar,
                crate::event_bus::refresh_gui::GuiComponent::WindowBar,
            ]);
            return;
        }
        let activated = Instant::now();
        if !self.state.open_files.contains(&file) {
            let side = self.side_for(&self.state.selected_file);
            self.assign_editor_side(&file, side);
            self.state.open_files.push(file.clone());
        }
        self.record_file_activation(&file, cx);
        self.reveal_editor_tab(&file);
        self.touch_editor(&file);
        self.prune_editors();
        self.focus_file(&file, window, cx);
        if crate::domain::image_preview::PreviewImageFormat::for_path(file.relative_path())
            .is_some()
        {
            self.open_image_preview(file, window, cx);
            return;
        }
        if self.state.editors.contains_key(&file) {
            tracing::debug!(
                file = %file.relative_path().display(),
                elapsed_us = activated.elapsed().as_micros(),
                "document activated from editor cache"
            );
            self.sync_documents(window, cx);
            crate::event_bus::EVENT_BUS.refresh_gui.notify(&[
                crate::event_bus::refresh_gui::GuiComponent::Editor,
                crate::event_bus::refresh_gui::GuiComponent::FileTree,
                crate::event_bus::refresh_gui::GuiComponent::BottomSidebar,
                crate::event_bus::refresh_gui::GuiComponent::WindowBar,
            ]);
            return;
        }
        self.load_editor_file(file, None, window, cx);
    }

    pub(super) fn can_select_file(&self, file: &ProjectFile, cx: &gpui_kit::App) -> bool {
        !self.peer_window_bar(cx).read(cx).state.closing
            && !self.peer_window_bar(cx).read(cx).state.close_prompt_open
            && !self.is_renaming_temporary_file(file, cx)
            && !self
                .peer_file_tree(cx)
                .read(cx)
                .state
                .project_batch_paths
                .iter()
                .any(|source| file.relative_path().starts_with(source))
            && !self
                .peer_file_tree(cx)
                .read(cx)
                .state
                .moving_path
                .as_ref()
                .is_some_and(|source| file.relative_path().starts_with(source))
    }

    pub(super) fn record_file_activation(&mut self, file: &ProjectFile, cx: &gpui_kit::App) {
        if !self.state.navigating
            && self.state.navigation.get(self.state.navigation_index) != Some(file)
        {
            if !self.state.navigation.is_empty() {
                self.state
                    .navigation
                    .truncate(self.state.navigation_index + 1);
            }
            self.state.navigation.push(file.clone());
            if self.state.navigation.len() > 100 {
                self.state.navigation.remove(0);
            }
            self.state.navigation_index = self.state.navigation.len() - 1;
        }
        self.state.selected_file = file.clone();
        self.remember_pane_selection(file);
        self.send(crate::event_bus::gui_event::GuiEvent::WindowBar(
            crate::gui::main_window::window_bar::Event::ScheduleSave,
        ));
        if self.peer_window_bar(cx).read(cx).state.session_ready {
            self.send(crate::event_bus::gui_event::GuiEvent::BottomSidebar(
                crate::gui::main_window::bottom_sidebar::Event::Notice(None),
            ));
        }
    }

    pub(in crate::gui) fn reopen_file_with_encoding(
        &mut self,
        file: ProjectFile,
        codec: &'static encoding_rs::Encoding,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.state.open_files.contains(&file) && self.can_select_file(&file, cx) {
            self.load_editor_file(file, Some(codec), window, cx);
        }
    }

    fn load_editor_file(
        &mut self,
        file: ProjectFile,
        codec: Option<&'static encoding_rs::Encoding>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.state.loading_files.insert(file.clone()) {
            crate::event_bus::EVENT_BUS.refresh_gui.notify(&[
                crate::event_bus::refresh_gui::GuiComponent::Editor,
                crate::event_bus::refresh_gui::GuiComponent::FileTree,
                crate::event_bus::refresh_gui::GuiComponent::BottomSidebar,
                crate::event_bus::refresh_gui::GuiComponent::WindowBar,
            ]);
            return;
        }
        self.state.load_errors.remove(&file);
        let started = Instant::now();

        let documents = &APPLICATION.documents;
        tracing::info!(file = %file.relative_path().display(), "document open requested");
        crate::event_bus::EVENT_BUS.refresh_gui.notify(&[
            crate::event_bus::refresh_gui::GuiComponent::Editor,
            crate::event_bus::refresh_gui::GuiComponent::FileTree,
            crate::event_bus::refresh_gui::GuiComponent::BottomSidebar,
            crate::event_bus::refresh_gui::GuiComponent::WindowBar,
        ]);
        let relative = file.relative_path().to_owned();
        cx.spawn_in(window, async move |this, cx| {
            let result = run_application(async move {
                if let Some(codec) = codec {
                    documents.reopen_with_encoding(relative, codec).await
                } else if relative.is_absolute() {
                    documents.open_external(relative).await
                } else {
                    documents.open(relative).await
                }
            })
            .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.state.loading_files.remove(&file);
                match result {
                    Ok(opened) => {
                        let initialization = Instant::now();
                        let tab_count = opened.initial_text.bytes().filter(|byte| *byte == b'\t').count();
                        if tab_count > 0 {
                            tracing::debug!(file = %file.relative_path().display(), tab_count, tab_size = 4, "document contains hard tabs; preserving buffer offsets for display");
                        }
                        let editor = cx.new(|cx| {
                            EditorState::new(window, cx)
                                .language(crate::component::code_editor::language_for_path(file.relative_path()))
                                .soft_wrap(DATA_CONTEXT.settings.snapshot().general.soft_wrap)
                                .tab_size(TabSize {
                                    tab_size: crate::application::editor::DOCUMENT_TAB_SIZE,
                                    hard_tabs: false,
                                })
                                .default_value(opened.initial_text)
                        });
                        crate::component::code_editor::attach_completions(&editor, &opened.snapshot.path, window, cx);
                        let path = opened.snapshot.path.clone();
                        if let Some(previous) = this.state.editors.get(&file) {
                            let mut cursor = previous.read(cx).cursor_position();
                            let scroll = previous.read(cx).scroll_offset();
                            editor.update(cx, |state, cx| {
                                cursor.line = cursor.line.min(state.text().lines_len().saturating_sub(1) as u32);
                                let offset = state.text().position_to_offset(&cursor);
                                state.set_selected_range(offset..offset, cx);
                                state.set_scroll_offset(scroll, cx);
                            });
                        }
                        if let Some(view) = this.state.pending_file_views.remove(&path) {
                            editor.update(cx, |state, cx| {
                                let offset = state.text().position_to_offset(&Position::new(view.cursor_line, view.cursor_character));
                                state.set_selected_range(offset..offset, cx);
                                state.set_scroll_offset(point(px(view.scroll_x), px(view.scroll_y)), cx);
                            });
                        }
                        if let Some(mut position) = this.state.pending_search_positions.remove(&path) {
                            let active = this.state.selected_file == file
                                && this.markdown_mode(&file) != Some(crate::domain::history::MarkdownMode::Rendered);
                            editor.update(cx, |state, cx| {
                                position.line = position.line.min(state.text().lines_len().saturating_sub(1) as u32);
                                let offset = state.text().position_to_offset(&position);
                                state.set_selected_range(offset..offset, cx);
                            });
                            if active {
                                Self::position_jump_viewport(&editor, window, cx);
                            }
                        }
                        if let Err(error) = APPLICATION.documents.attach_editor_buffer(&path, editor.read(cx).text().clone(), opened.snapshot.revision) {
                            this.send(crate::event_bus::gui_event::GuiEvent::BottomSidebar(crate::gui::main_window::bottom_sidebar::Event::Notice(Some(format!(
                                "{error:#}"
                            )))));
                        }
                        let focus_file = file.clone();
                        let subscription = cx.subscribe_in(&editor, window, move |this, state, event: &InputEvent, _, cx| {
                            if matches!(event, InputEvent::Focus) {
                                this.activate_visible_file(&focus_file, cx);
                            }
                            if matches!(event, InputEvent::Change) {
                                let committed = Instant::now();
                                let buffer = state.read(cx).text().clone();
                                if DATA_CONTEXT.documents.snapshot(&path).is_some_and(|snapshot| snapshot.text == buffer) {
                                    return;
                                }
                                if let Err(error) = APPLICATION.documents.edit(&path, buffer) {
                                    this.send(crate::event_bus::gui_event::GuiEvent::BottomSidebar(crate::gui::main_window::bottom_sidebar::Event::Notice(Some(format!(
                                        "{error:#}"
                                    )))));
                                    crate::event_bus::EVENT_BUS.refresh_gui.notify(&[
                                        crate::event_bus::refresh_gui::GuiComponent::Editor,
                                        crate::event_bus::refresh_gui::GuiComponent::FileTree,
                                        crate::event_bus::refresh_gui::GuiComponent::BottomSidebar,
                                        crate::event_bus::refresh_gui::GuiComponent::WindowBar,
                                    ]);
                                } else {
                                    if let Some(snapshot) = DATA_CONTEXT.documents.snapshot(&path) {
                                        let file = ProjectFile::for_path(&path);
                                        this.state.editor_revisions.insert(file, snapshot.revision);
                                    }
                                    this.send(crate::event_bus::gui_event::GuiEvent::WindowBar(crate::gui::main_window::window_bar::Event::ScheduleSave));
                                }
                                let elapsed_us = committed.elapsed().as_micros();
                                if elapsed_us > 8_000 {
                                    tracing::warn!(file = %path.display(), elapsed_us, "document snapshot commit exceeded frame budget");
                                }
                            }
                        });
                        this.state.editor_subscriptions.insert(file.clone(), subscription);
                        this.state.editor_revisions.insert(file.clone(), opened.snapshot.revision);
                        this.state.editors.insert(file.clone(), editor);
                        if this.state.selected_file == file && this.state.open_files.contains(&file) {
                            this.focus_file(&file, window, cx);
                            if codec.is_some() {
                                this.send(crate::event_bus::gui_event::GuiEvent::BottomSidebar(
                                    crate::gui::main_window::bottom_sidebar::Event::Notice(None),
                                ));
                            }
                        }
                        this.init_markdown_preview(&file);
                        this.sync_documents(window, cx);
                        this.prune_editors();
                        let initialize_us = initialization.elapsed().as_micros();
                        tracing::debug!(file = %file.relative_path().display(), initialize_us, elapsed_ms = started.elapsed().as_millis(), "document editor ready");
                        crate::infrastructure::logging::log_memory("document_editor_ready");
                        if initialize_us > 16_000 {
                            tracing::warn!(file = %file.relative_path().display(), initialize_us, "editor initialization exceeded frame budget");
                        }
                    }
                    Err(error) => {
                        tracing::error!(file = %file.relative_path().display(), error = %error, "document open failed");
                        if this.state.editors.contains_key(&file) {
                            this.send(crate::event_bus::gui_event::GuiEvent::BottomSidebar(
                                crate::gui::main_window::bottom_sidebar::Event::Notice(Some(format!("{} 重新打开失败：{error:#}", file.name()))),
                            ));
                        } else {
                            this.state.load_errors.insert(file, format!("{error:#}"));
                        }
                    }
                }
                crate::event_bus::EVENT_BUS.refresh_gui.notify(&[
                    crate::event_bus::refresh_gui::GuiComponent::Editor,
                    crate::event_bus::refresh_gui::GuiComponent::FileTree,
                    crate::event_bus::refresh_gui::GuiComponent::BottomSidebar,
                    crate::event_bus::refresh_gui::GuiComponent::WindowBar,
                ]);
            });
        })
        .detach();
    }
}
