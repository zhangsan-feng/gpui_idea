use super::{RightSidebar, TemporaryFilesPanel};
use crate::application::{APPLICATION, lifecycle::run_application};
use crate::event_bus::{EVENT_BUS, gui_event::GuiEvent};
use crate::gui::main_window::{ProjectFile, content_area::editor};
use gpui_kit::component::{
    WindowExt as _,
    button::{Button, ButtonVariants as _},
    h_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{App, Context, ParentElement as _, Styled as _, Window, div, px};
use std::path::{Path, PathBuf};

impl RightSidebar {
    pub(super) fn toggle_temporary_files(&mut self, cx: &mut Context<Self>) {
        self.panel_open = !self.panel_open;
        if self.panel_open {
            self.panel.update(cx, TemporaryFilesPanel::refresh);
        } else {
            self.panel.update(cx, TemporaryFilesPanel::cancel_rename);
        }
        App::notify(cx, self.workspace.entity_id());
        cx.notify();
    }
}

impl TemporaryFilesPanel {
    pub(super) fn start_operation(&mut self, cx: &mut Context<Self>) -> bool {
        if self.busy {
            return false;
        }
        self.busy = true;
        self.error = None;
        cx.notify();
        true
    }

    fn report_error(&mut self, action: &str, error: anyhow::Error) {
        tracing::warn!(action, %error, "temporary files operation failed");
        self.error = Some(format!("{action}：{error:#}"));
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        if !self.start_operation(cx) {
            return;
        }
        cx.spawn(async move |view, cx| {
            let result = run_application(APPLICATION.documents.list_temporary_files()).await;
            let _ = view.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok(files) => {
                        this.selection.retain(|path| files.contains(path));
                        this.files = files;
                    }
                    Err(error) => this.report_error("读取临时文件失败", error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn open_file(&self, path: &Path) {
        EVENT_BUS.gui_event.send(
            self.workspace.entity_id(),
            GuiEvent::Editor(editor::Event::SelectFile(ProjectFile::for_path(path))),
        );
    }

    pub(super) fn reveal_file_location(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if !self.start_operation(cx) {
            return;
        }
        cx.spawn(async move |view, cx| {
            let result = run_application(APPLICATION.documents.reveal_location(path)).await;
            let _ = view.update(cx, |this, cx| {
                this.busy = false;
                if let Err(error) = result {
                    this.report_error("打开文件所在位置失败", error);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn click_file(
        &mut self,
        path: &Path,
        control: bool,
        double_click: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        if control {
            if !self.selection.remove(path) {
                self.selection.insert(path.to_owned());
            }
        } else {
            self.selection.clear();
            self.selection.insert(path.to_owned());
            if double_click {
                self.open_file(path);
            }
        }
        self.focus.focus(window, cx);
        cx.notify();
    }

    pub(super) fn select_context_file(
        &mut self,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.busy && !self.selection.contains(path) {
            self.click_file(path, false, false, window, cx);
        } else {
            self.focus.focus(window, cx);
        }
    }

    pub(super) fn selected_files(&self) -> Vec<PathBuf> {
        self.files
            .iter()
            .filter(|path| self.selection.contains(*path))
            .cloned()
            .collect()
    }

    pub(super) fn create_file(&mut self, cx: &mut Context<Self>) {
        if !self.start_operation(cx) {
            return;
        }
        cx.spawn(async move |view, cx| {
            let result = run_application(APPLICATION.documents.create_temporary_file()).await;
            let _ = view.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok(path) => {
                        this.open_file(&path);
                        this.selection.clear();
                        this.selection.insert(path.clone());
                        this.files.push(path);
                        this.sort_files();
                    }
                    Err(error) => this.report_error("新建临时文件失败", error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn sort_files(&mut self) {
        self.files.sort_by_cached_key(|path| {
            (
                path.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_lowercase(),
                path.clone(),
            )
        });
    }

    pub(super) fn confirm_delete(
        &self,
        paths: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if paths.is_empty() || self.busy || self.rename.is_some() || window.has_active_dialog(cx) {
            return;
        }
        let count = paths.len();
        let names = paths
            .iter()
            .take(8)
            .map(|path| ProjectFile::for_path(path).name())
            .collect::<Vec<_>>()
            .join("\n");
        let view = cx.weak_entity();
        window.open_dialog(cx, move |dialog, _, _| {
            let paths = paths.clone();
            let view = view.clone();
            dialog
                .title(format!("删除 {count} 个临时文件"))
                .w(px(400.))
                .child(div().child("确定永久删除以下文件？未保存的修改也会丢失。"))
                .child(div().my_3().child(names.clone()))
                .when(count > 8, |dialog| {
                    dialog.child(div().child(format!("以及另外 {} 项", count - 8)))
                })
                .footer(
                    h_flex()
                        .gap_2()
                        .child(
                            Button::new("temporary-file-keep")
                                .label("取消")
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        )
                        .child(
                            Button::new("temporary-file-delete-confirm")
                                .danger()
                                .label("删除")
                                .on_click(move |_, window, cx| {
                                    window.close_dialog(cx);
                                    let _ = view.update(cx, |this, cx| {
                                        this.delete_files(paths.clone(), cx);
                                    });
                                }),
                        ),
                )
        });
    }

    fn delete_files(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        if self.workspace.upgrade().is_some_and(|workspace| {
            let loading = &workspace.read(cx).editor.read(cx).state.loading_files;
            paths
                .iter()
                .any(|path| loading.contains(&ProjectFile::for_path(path)))
        }) {
            self.error = Some("选中的文件正在打开，请稍后再删除".into());
            cx.notify();
            return;
        }
        if !self.start_operation(cx) {
            return;
        }
        cx.spawn(async move |view, cx| {
            let result = run_application(APPLICATION.documents.delete_temporary_files(paths)).await;
            let _ = view.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok((deleted, failure)) => {
                        if !deleted.is_empty() {
                            this.files.retain(|path| !deleted.contains(path));
                            this.selection.retain(|path| !deleted.contains(path));
                            let files = deleted
                                .iter()
                                .map(|path| ProjectFile::for_path(path).0)
                                .collect();
                            EVENT_BUS.gui_event.send(
                                this.workspace.entity_id(),
                                GuiEvent::Editor(editor::Event::RemoveFiles(files)),
                            );
                        }
                        if let Some(error) = failure {
                            this.report_error("删除临时文件失败", error);
                        }
                    }
                    Err(error) => this.report_error("删除临时文件失败", error),
                }
                cx.notify();
            });
        })
        .detach();
    }
}
