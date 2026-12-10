use super::{InlineRename, TemporaryFilesPanel};
use crate::application::{APPLICATION, lifecycle::run_application};
use crate::event_bus::{EVENT_BUS, gui_event::GuiEvent, refresh_gui::GuiComponent};
use crate::gui::main_window::{ProjectFile, content_area::editor};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{AppContext as _, Context, Window};
use std::path::PathBuf;

impl TemporaryFilesPanel {
    pub(super) fn begin_rename(
        &mut self,
        source: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy || !self.files.contains(&source) {
            return;
        }
        let name = ProjectFile::for_path(&source).name();
        let selection_end = source
            .file_stem()
            .map_or(name.len(), |stem| stem.to_string_lossy().len());
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("文件名")
                .default_value(name)
        });
        let subscription = cx.subscribe_in(
            &input,
            window,
            |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { .. } => this.submit_rename(window, cx),
                InputEvent::Change => {
                    if let Some(rename) = &mut this.rename {
                        rename.error = None;
                        cx.notify();
                    }
                }
                InputEvent::Blur
                    if this
                        .rename
                        .as_ref()
                        .is_some_and(|rename| rename.error.is_none()) =>
                {
                    this.cancel_rename(cx);
                }
                _ => {}
            },
        );
        self.error = None;
        self.rename = Some(InlineRename {
            source,
            input: input.clone(),
            error: None,
            _subscription: subscription,
        });
        let view = cx.weak_entity();
        window.defer(cx, move |window, cx| {
            if view.upgrade().is_some_and(|view| {
                view.read(cx)
                    .rename
                    .as_ref()
                    .is_some_and(|rename| rename.input == input)
            }) {
                input.update(cx, |state, cx| {
                    state.focus(window, cx);
                    state.set_selected_range(0..selection_end, cx);
                });
            }
        });
        cx.notify();
    }

    pub(super) fn cancel_rename(&mut self, cx: &mut Context<Self>) {
        if !self.busy && self.rename.take().is_some() {
            cx.notify();
        }
    }

    fn submit_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(rename) = self.rename.as_mut().filter(|_| !self.busy) else {
            return;
        };
        let source = rename.source.clone();
        let file = ProjectFile::for_path(&source);
        if self.workspace.upgrade().is_some_and(|workspace| {
            workspace
                .read(cx)
                .editor
                .read(cx)
                .state
                .loading_files
                .contains(&file)
        }) {
            rename.error = Some("文件正在打开，请稍后再重命名".into());
            cx.notify();
            return;
        }
        let name = rename.input.read(cx).value().to_string();
        rename.error = None;
        if !self.start_operation(cx) {
            return;
        }
        EVENT_BUS.refresh_gui.notify(&[GuiComponent::Editor]);
        cx.spawn_in(window, async move |view, cx| {
            let path = source.clone();
            let result = run_application(async move {
                APPLICATION.documents.rename_temporary_file(&path, &name).await
            }).await;
            let _ = view.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(destination) => {
                        this.rename = None;
                        if destination != source {
                            if this.selection.remove(&source) {
                                this.selection.insert(destination.clone());
                            }
                            if let Some(path) = this.files.iter_mut().find(|path| **path == source) {
                                *path = destination.clone();
                            }
                            this.sort_files();
                            EVENT_BUS.gui_event.send(
                                this.workspace.entity_id(),
                                GuiEvent::Editor(editor::Event::RemapFiles(file.0, ProjectFile::for_path(&destination).0)),
                            );
                        }
                    }
                    Err(error) => {
                        tracing::warn!(%error, file = %source.display(), "temporary file rename failed");
                        if let Some(rename) = &mut this.rename {
                            rename.error = Some(format!("{error:#}"));
                            if this.workspace.upgrade().is_some_and(|workspace| {
                                workspace.read(cx).right_sidebar.read(cx).temporary_files_panel().is_some()
                            }) {
                                let input = rename.input.clone();
                                window.defer(cx, move |window, cx| input.update(cx, |input, cx| input.focus(window, cx)));
                            }
                        }
                    }
                }
                EVENT_BUS.refresh_gui.notify(&[GuiComponent::Editor]);
                cx.notify();
            });
        }).detach();
    }
}
