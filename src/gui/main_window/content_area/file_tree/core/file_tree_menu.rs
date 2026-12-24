use crate::gui::component::path::display_path;
use crate::gui::main_window::content_area::file_tree::FileTree;
use crate::gui::main_window::{FileTreeMenuAction, ProjectFile, TreeRow};
use crate::{
    application::lifecycle::run_application,
    data_context::DATA_CONTEXT,
    domain::file_tree::{FileTreeOperation, FileTreeOutcome, ProjectClipboard},
};
use gpui_kit::component::WindowExt as _;
use gpui_kit::{App, ClipboardItem, Context, Window};
use std::path::{Path, PathBuf};

impl FileTree {
    pub(in crate::gui) fn file_tree_menu_action(
        &mut self,
        action: FileTreeMenuAction,
        path: PathBuf,
        is_directory: bool,
        window: &mut Window,
        cx: &mut Context<FileTree>,
    ) {
        if self.peer_window_bar(cx).read(cx).state.closing
            || self.peer_window_bar(cx).read(cx).state.close_prompt_open
            || self.state.file_operation_running
            || self.state.moving_path.is_some()
        {
            return;
        }
        let directory = if is_directory {
            path.clone()
        } else {
            path.parent().unwrap_or(Path::new("")).to_owned()
        };
        match action {
            FileTreeMenuAction::OpenTerminal => {
                self.send(crate::event_bus::gui_event::GuiEvent::BottomPanel(
                    crate::gui::main_window::content_area::bottom_panel::Event::OpenTerminal(
                        directory,
                    ),
                ));
            }
            FileTreeMenuAction::Run => {
                self.send(crate::event_bus::gui_event::GuiEvent::BottomPanel(
                    crate::gui::main_window::content_area::bottom_panel::Event::RunFile(path),
                ));
            }
            FileTreeMenuAction::Refresh => {
                self.refresh_directory(directory, cx);
            }
            FileTreeMenuAction::NewFile
            | FileTreeMenuAction::NewDirectory
            | FileTreeMenuAction::Rename => {
                self.begin_inline_file_edit(action, path, directory, is_directory, window, cx);
            }
            FileTreeMenuAction::Delete => {
                let paths = if self.state.project_selection.contains(&path) {
                    self.state.project_selection.iter().cloned().collect()
                } else {
                    vec![path]
                };
                self.delete_project_entries_dialog(paths, window, cx);
            }
            FileTreeMenuAction::Reveal => {
                self.run_file_tree_operation(FileTreeOperation::Reveal { source: path }, window, cx)
            }
            FileTreeMenuAction::CopyName
            | FileTreeMenuAction::CopyProjectPath
            | FileTreeMenuAction::CopyAbsolutePath => {
                let mut paths: Vec<_> = if self.state.project_selection.contains(&path) {
                    self.state.project_selection.iter().cloned().collect()
                } else {
                    vec![path]
                };
                paths.sort();
                let absolute = matches!(action, FileTreeMenuAction::CopyAbsolutePath);
                let name = matches!(action, FileTreeMenuAction::CopyName);
                let text = paths
                    .iter()
                    .map(|path| {
                        if name {
                            let target = if path.as_os_str().is_empty() {
                                DATA_CONTEXT.project_root()
                            } else {
                                path.as_path()
                            };
                            target
                                .file_name()
                                .map(|name| name.to_string_lossy().into_owned())
                                .unwrap_or_else(|| display_path(target))
                        } else if absolute {
                            display_path(&DATA_CONTEXT.project_root().join(path))
                        } else if path.as_os_str().is_empty() {
                            ".".to_owned()
                        } else {
                            path.to_string_lossy().into_owned()
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                self.send(crate::event_bus::gui_event::GuiEvent::BottomSidebar(
                    crate::gui::main_window::bottom_sidebar::Event::Notice(Some(format!(
                        "已复制 {} 项{}",
                        paths.len(),
                        if name {
                            "名称"
                        } else if absolute {
                            "全盘路径"
                        } else {
                            "项目路径"
                        }
                    ))),
                ));
                crate::event_bus::EVENT_BUS.refresh_gui.notify(&[
                    crate::event_bus::refresh_gui::GuiComponent::FileTree,
                    crate::event_bus::refresh_gui::GuiComponent::Editor,
                    crate::event_bus::refresh_gui::GuiComponent::BottomSidebar,
                ]);
            }
            FileTreeMenuAction::Copy => {
                let sources = if self.state.project_selection.contains(&path) {
                    self.state.project_selection.iter().cloned().collect()
                } else {
                    vec![path]
                };
                self.run_file_tree_operation(FileTreeOperation::Copy { sources }, window, cx)
            }
            FileTreeMenuAction::Paste => {
                if let Some(clipboard) = self.read_project_clipboard(cx) {
                    self.run_file_tree_operation(
                        FileTreeOperation::Paste {
                            clipboard,
                            directory,
                        },
                        window,
                        cx,
                    );
                } else {
                    self.send(crate::event_bus::gui_event::GuiEvent::BottomSidebar(
                        crate::gui::main_window::bottom_sidebar::Event::Notice(Some(
                            "请先在项目文件树中复制文件或目录".into(),
                        )),
                    ));
                    crate::event_bus::EVENT_BUS.refresh_gui.notify(&[
                        crate::event_bus::refresh_gui::GuiComponent::FileTree,
                        crate::event_bus::refresh_gui::GuiComponent::Editor,
                        crate::event_bus::refresh_gui::GuiComponent::BottomSidebar,
                    ]);
                }
            }
        }
    }

    pub(in crate::gui) fn run_file_tree_operation(
        &mut self,
        operation: FileTreeOperation,
        window: &mut Window,
        cx: &mut Context<FileTree>,
    ) {
        if self.state.file_operation_running
            || self.peer_window_bar(cx).read(cx).state.closing
            || self.peer_window_bar(cx).read(cx).state.close_prompt_open
            || self.state.moving_path.is_some()
        {
            return;
        }
        if let FileTreeOperation::Rename { source, .. } | FileTreeOperation::Delete { source } =
            &operation
        {
            if self
                .peer_editor(cx)
                .read(cx)
                .state
                .loading_files
                .iter()
                .any(|file| file.relative_path().starts_with(source))
                || self
                    .peer_editor(cx)
                    .read(cx)
                    .state
                    .saving_files
                    .iter()
                    .any(|file| file.relative_path().starts_with(source))
            {
                let message = "相关文件正在加载或保存，请稍后再操作".to_owned();
                if matches!(&operation, FileTreeOperation::Rename { .. }) {
                    self.inline_file_edit_failed(message.clone(), window, cx);
                }
                self.send(crate::event_bus::gui_event::GuiEvent::BottomSidebar(
                    crate::gui::main_window::bottom_sidebar::Event::Notice(Some(message)),
                ));
                crate::event_bus::EVENT_BUS.refresh_gui.notify(&[
                    crate::event_bus::refresh_gui::GuiComponent::FileTree,
                    crate::event_bus::refresh_gui::GuiComponent::Editor,
                    crate::event_bus::refresh_gui::GuiComponent::BottomSidebar,
                ]);
                return;
            }
        }
        self.state.file_operation_running = true;
        let inline_operation = matches!(
            &operation,
            FileTreeOperation::Create { .. }
                | FileTreeOperation::CreateDirectory { .. }
                | FileTreeOperation::Rename { .. }
        ) && self.state.inline_file_edit.is_some();
        self.send(crate::event_bus::gui_event::GuiEvent::BottomSidebar(
            crate::gui::main_window::bottom_sidebar::Event::Notice(Some(
                "正在处理文件操作…".into(),
            )),
        ));
        crate::event_bus::EVENT_BUS.refresh_gui.notify(&[
            crate::event_bus::refresh_gui::GuiComponent::FileTree,
            crate::event_bus::refresh_gui::GuiComponent::Editor,
            crate::event_bus::refresh_gui::GuiComponent::BottomSidebar,
        ]);
        cx.spawn_in(window, async move |this, cx| {
            let result = run_application(async move { crate::application::APPLICATION.project.file_tree_operation(operation).await }).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.state.file_operation_running = false;
                match result {
                    Ok(FileTreeOutcome::DirectoryCreated(path)) => {
                        if inline_operation {
                            this.complete_inline_file_edit();
                        }
                        this.state.expanded_directories.insert(path.parent().unwrap_or(Path::new("")).to_owned());
                        this.state.expanded_directories.insert(path);
                        this.send(crate::event_bus::gui_event::GuiEvent::BottomSidebar(crate::gui::main_window::bottom_sidebar::Event::Notice(Some(
                            "文件夹已新建".into(),
                        ))));
                    }
                    Ok(FileTreeOutcome::Created(path)) => {
                        if inline_operation {
                            this.complete_inline_file_edit();
                        }
                        this.state.expanded_directories.insert(path.parent().unwrap_or(Path::new("")).to_owned());
                        this.send(crate::event_bus::gui_event::GuiEvent::Editor(crate::gui::main_window::content_area::editor::Event::SelectFile(ProjectFile(path))));
                        this.send(crate::event_bus::gui_event::GuiEvent::BottomSidebar(crate::gui::main_window::bottom_sidebar::Event::Notice(Some(
                            "文件已新建".into(),
                        ))));
                    }
                    Ok(FileTreeOutcome::Renamed { source, destination }) => {
                        if inline_operation {
                            this.complete_inline_file_edit();
                        }
                        this.apply_project_move(&source, &destination, window, cx);
                        this.send(crate::event_bus::gui_event::GuiEvent::BottomSidebar(crate::gui::main_window::bottom_sidebar::Event::Notice(Some(
                            "重命名完成".into(),
                        ))));
                    }
                    Ok(FileTreeOutcome::Deleted(source)) => {
                        this.remove_deleted_entries(&source, window, cx);
                        this.send(crate::event_bus::gui_event::GuiEvent::BottomSidebar(crate::gui::main_window::bottom_sidebar::Event::Notice(Some(
                            "删除完成".into(),
                        ))));
                    }
                    Ok(FileTreeOutcome::Revealed) => {
                        this.send(crate::event_bus::gui_event::GuiEvent::BottomSidebar(crate::gui::main_window::bottom_sidebar::Event::Notice(Some(
                            "已打开文件所在目录".into(),
                        ))));
                    }
                    Ok(FileTreeOutcome::Copied(clipboard)) => {
                        let count = clipboard.sources.len();
                        let text = clipboard
                            .sources
                            .iter()
                            .map(|source| display_path(&DATA_CONTEXT.project_root().join(source)))
                            .collect::<Vec<_>>()
                            .join("\n");
                        cx.write_to_clipboard(ClipboardItem::new_string_with_json_metadata(
                            text,
                            clipboard,
                        ));
                        let notice = if count == 1 {
                            "已复制，可在目标目录粘贴".into()
                        } else {
                            format!("已复制 {count} 项，可在目标目录粘贴")
                        };
                        this.send(crate::event_bus::gui_event::GuiEvent::BottomSidebar(
                            crate::gui::main_window::bottom_sidebar::Event::Notice(Some(notice)),
                        ));
                    }
                    Ok(FileTreeOutcome::Pasted(paths)) => {
                        for path in &paths {
                            this.state
                                .expanded_directories
                                .insert(path.parent().unwrap_or(Path::new("")).to_owned());
                        }
                        let notice = if paths.len() == 1 {
                            format!("已粘贴 {}", paths[0].display())
                        } else {
                            format!("已粘贴 {} 项", paths.len())
                        };
                        this.send(crate::event_bus::gui_event::GuiEvent::BottomSidebar(
                            crate::gui::main_window::bottom_sidebar::Event::Notice(Some(notice)),
                        ));
                    }
                    Err(error) => {
                        if inline_operation {
                            this.inline_file_edit_failed(format!("{error:#}"), window, cx);
                        }
                        tracing::warn!(error = %format!("{error:#}"), "project context menu operation failed");
                        this.send(crate::event_bus::gui_event::GuiEvent::BottomSidebar(crate::gui::main_window::bottom_sidebar::Event::Notice(Some(format!(
                            "文件操作失败：{error:#}"
                        )))));
                    }
                }
                this.rebuild_tree();
                this.send(crate::event_bus::gui_event::GuiEvent::WindowBar(crate::gui::main_window::window_bar::Event::ScheduleSave));
                crate::event_bus::EVENT_BUS.refresh_gui.notify(&[
                    crate::event_bus::refresh_gui::GuiComponent::FileTree,
                    crate::event_bus::refresh_gui::GuiComponent::Editor,
                    crate::event_bus::refresh_gui::GuiComponent::BottomSidebar,
                ]);
            });
        })
        .detach();
    }
}

impl FileTree {
    pub(in crate::gui) fn read_project_clipboard(&self, cx: &App) -> Option<ProjectClipboard> {
        cx.read_from_clipboard()
            .and_then(|item| {
                item.metadata()
                    .and_then(|metadata| serde_json::from_str::<ProjectClipboard>(metadata).ok())
            })
            .filter(|item| {
                item.kind == "gpui-idea-project-entry"
                    && item.project_root == DATA_CONTEXT.project_root()
                    && !item.sources.is_empty()
            })
    }

    fn entry_kind(&self, path: &Path) -> Option<(bool, bool)> {
        if path.as_os_str().is_empty() {
            return Some((true, false));
        }
        if let Some(kind) = self.state.tree_rows.iter().find_map(|row| match row {
            TreeRow::Entry(entry, _, _) if entry.relative_path == path => {
                Some((entry.is_directory, entry.is_link))
            }
            _ => None,
        }) {
            return Some(kind);
        }
        let (_, snapshots) = DATA_CONTEXT.project.file_tree.snapshots();
        snapshots
            .get(path.parent().unwrap_or(Path::new("")))
            .and_then(|snapshot| {
                snapshot
                    .entries
                    .iter()
                    .find(|entry| entry.relative_path == path)
                    .map(|entry| (entry.is_directory, entry.is_link))
            })
    }

    pub(in crate::gui) fn copy_selected_entries(
        &mut self,
        window: &mut Window,
        cx: &mut Context<FileTree>,
    ) {
        if !DATA_CONTEXT.has_project()
            || !self.state.project_tree_focus.is_focused(window)
            || self.state.inline_file_edit.is_some()
            || window.has_active_dialog(cx)
        {
            cx.propagate();
            return;
        }
        let sources: Vec<_> = self
            .state
            .project_selection
            .iter()
            .filter(|path| !path.as_os_str().is_empty())
            .cloned()
            .collect();
        if sources.is_empty() {
            return;
        }
        self.run_file_tree_operation(FileTreeOperation::Copy { sources }, window, cx);
    }

    pub(in crate::gui) fn paste_into_selection(
        &mut self,
        window: &mut Window,
        cx: &mut Context<FileTree>,
    ) {
        if !DATA_CONTEXT.has_project()
            || !self.state.project_tree_focus.is_focused(window)
            || self.state.inline_file_edit.is_some()
            || window.has_active_dialog(cx)
        {
            cx.propagate();
            return;
        }
        let Some(clipboard) = self.read_project_clipboard(cx) else {
            self.send(crate::event_bus::gui_event::GuiEvent::BottomSidebar(
                crate::gui::main_window::bottom_sidebar::Event::Notice(Some(
                    "请先在项目文件树中复制文件或目录".into(),
                )),
            ));
            crate::event_bus::EVENT_BUS.refresh_gui.notify(&[
                crate::event_bus::refresh_gui::GuiComponent::FileTree,
                crate::event_bus::refresh_gui::GuiComponent::Editor,
                crate::event_bus::refresh_gui::GuiComponent::BottomSidebar,
            ]);
            return;
        };
        let target_path = self
            .state
            .active_selection
            .as_ref()
            .filter(|path| self.state.project_selection.contains(*path))
            .cloned()
            .or_else(|| {
                let mut paths: Vec<_> = self.state.project_selection.iter().cloned().collect();
                paths.sort();
                paths.into_iter().next()
            });
        let mut directory = match target_path {
            None => PathBuf::new(),
            Some(path) => match self.entry_kind(&path) {
                Some((_, true)) => return,
                Some((true, false)) => path,
                Some((false, false)) | None => path.parent().unwrap_or(Path::new("")).to_owned(),
            },
        };
        // Pressing Ctrl+C then Ctrl+V on a selected folder duplicates it beside itself.
        if !directory.as_os_str().is_empty()
            && clipboard.sources.iter().any(|source| source == &directory)
        {
            directory = directory.parent().unwrap_or(Path::new("")).to_owned();
        }
        self.run_file_tree_operation(
            FileTreeOperation::Paste {
                clipboard,
                directory,
            },
            window,
            cx,
        );
    }

    pub(in crate::gui) fn remove_deleted_entries(
        &mut self,
        source: &Path,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) {
        self.state
            .project_selection
            .retain(|path| !path.starts_with(source));
        if self
            .state
            .active_selection
            .as_ref()
            .is_some_and(|path| path.starts_with(source))
        {
            self.state.active_selection = None;
        }
        self.state
            .expanded_directories
            .retain(|path| !path.starts_with(source));
        self.send(crate::event_bus::gui_event::GuiEvent::Editor(
            crate::gui::main_window::content_area::editor::Event::RemoveFiles(vec![source.to_owned()]),
        ));
    }
}
