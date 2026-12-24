use crate::application::APPLICATION;
use crate::data_context::DATA_CONTEXT;
use crate::gui::main_window::FileTreeMenuAction;
use crate::gui::main_window::TreeRow;
use crate::gui::main_window::content_area::file_tree::FileTree;
use crate::{
    application::lifecycle::run_application,
    domain::{
        file_tree::FileTreeSource,
        project::{DirectoryDataContextSnapshot, ProjectEntry},
    },
};
use gpui_kit::{Context, Window};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
};

impl FileTree {
    pub(in crate::gui) fn toggle_directory(&mut self, path: PathBuf, cx: &mut Context<FileTree>) {
        if !self.state.expanded_directories.remove(&path) {
            self.state.expanded_directories.insert(path.clone());
            let (_, snapshots) = DATA_CONTEXT.project.file_tree.snapshots();
            if !snapshots
                .get(&path)
                .is_some_and(|snapshot| snapshot.error.is_none())
            {
                self.load_directory(path.clone(), cx);
            }
        } else {
            self.state
                .expanded_directories
                .retain(|directory| !directory.starts_with(&path));
        }
        tracing::debug!(directory = %path.display(), expanded = self.state.expanded_directories.contains(&path), "project directory toggled");
        self.send(crate::event_bus::gui_event::GuiEvent::WindowBar(
            crate::gui::main_window::window_bar::Event::ScheduleSave,
        ));
        self.rebuild_tree();
        crate::event_bus::EVENT_BUS.refresh_gui.notify(&[
            crate::event_bus::refresh_gui::GuiComponent::FileTree,
            crate::event_bus::refresh_gui::GuiComponent::Editor,
            crate::event_bus::refresh_gui::GuiComponent::BottomSidebar,
            crate::event_bus::refresh_gui::GuiComponent::WindowBar,
        ]);
    }

    pub(in crate::gui) fn refresh_project(&mut self, cx: &mut Context<FileTree>) {
        let mut paths: Vec<_> = self.state.expanded_directories.iter().cloned().collect();
        paths.push(PathBuf::new());
        self.refresh_directories(paths, cx);
        self.refresh_libraries(cx);
    }

    pub(in crate::gui) fn refresh_directory(
        &mut self,
        directory: PathBuf,
        cx: &mut Context<FileTree>,
    ) {
        if !DATA_CONTEXT.has_project() {
            return;
        }
        if directory.as_os_str().is_empty() {
            self.refresh_project(cx);
            return;
        }
        let mut paths: Vec<_> = self
            .state
            .expanded_directories
            .iter()
            .filter(|path| path.starts_with(&directory))
            .cloned()
            .collect();
        if let Some(parent) = directory.parent() {
            paths.push(parent.to_owned());
        }
        paths.push(directory);
        self.refresh_directories(paths, cx);
    }

    fn refresh_directories(&mut self, directories: Vec<PathBuf>, cx: &mut Context<FileTree>) {
        if !DATA_CONTEXT.has_project() {
            return;
        }
        let mut requested = Vec::new();
        for path in directories {
            if self.state.loading_directories.insert(path.clone()) {
                requested.push(path);
            }
        }
        if requested.is_empty() {
            return;
        }
        tracing::info!(
            count = requested.len(),
            "project directories refresh requested"
        );
        self.rebuild_tree();
        crate::event_bus::EVENT_BUS.refresh_gui.notify(&[
            crate::event_bus::refresh_gui::GuiComponent::FileTree,
            crate::event_bus::refresh_gui::GuiComponent::Editor,
            crate::event_bus::refresh_gui::GuiComponent::BottomSidebar,
            crate::event_bus::refresh_gui::GuiComponent::WindowBar,
        ]);
        let completed = requested.clone();
        cx.spawn(async move |this, cx| {
            let result = run_application(async move {
                APPLICATION.project.refresh_directories(requested).await
            })
            .await;
            let _ = this.update(cx, |this, _cx| {
                for path in completed {
                    this.state.loading_directories.remove(&path);
                }
                if let Err(error) = result {
                    this.send(crate::event_bus::gui_event::GuiEvent::BottomSidebar(
                        crate::gui::main_window::bottom_sidebar::Event::Notice(Some(format!(
                            "目录读取失败：{error:#}"
                        ))),
                    ));
                }
                this.rebuild_tree();
                crate::event_bus::EVENT_BUS.refresh_gui.notify(&[
                    crate::event_bus::refresh_gui::GuiComponent::FileTree,
                    crate::event_bus::refresh_gui::GuiComponent::Editor,
                    crate::event_bus::refresh_gui::GuiComponent::BottomSidebar,
                    crate::event_bus::refresh_gui::GuiComponent::WindowBar,
                ]);
            });
        })
        .detach();
    }

    pub(in crate::gui) fn load_directory(&mut self, path: PathBuf, cx: &mut Context<FileTree>) {
        if !DATA_CONTEXT.has_project() {
            return;
        }
        if !self.state.loading_directories.insert(path.clone()) {
            return;
        }
        tracing::info!(directory = %path.display(), "project directory load requested");

        let relative = path.clone();
        self.rebuild_tree();
        crate::event_bus::EVENT_BUS.refresh_gui.notify(&[
            crate::event_bus::refresh_gui::GuiComponent::FileTree,
            crate::event_bus::refresh_gui::GuiComponent::Editor,
            crate::event_bus::refresh_gui::GuiComponent::BottomSidebar,
            crate::event_bus::refresh_gui::GuiComponent::WindowBar,
        ]);
        cx.spawn(async move |this, cx| {
            let result =
                run_application(async move { APPLICATION.project.load_directory(relative).await })
                    .await;
            let _ = this.update(cx, |this, _cx| {
                {
                    this.state.loading_directories.remove(&path);
                    if let Err(error) = result {
                        this.send(crate::event_bus::gui_event::GuiEvent::BottomSidebar(
                            crate::gui::main_window::bottom_sidebar::Event::Notice(Some(format!(
                                "目录读取失败：{error:#}"
                            ))),
                        ));
                    }
                    // Only directory changes rebuild the projection; typing never scans the tree.
                    this.rebuild_tree();
                    crate::event_bus::EVENT_BUS.refresh_gui.notify(&[
                        crate::event_bus::refresh_gui::GuiComponent::FileTree,
                        crate::event_bus::refresh_gui::GuiComponent::Editor,
                        crate::event_bus::refresh_gui::GuiComponent::BottomSidebar,
                        crate::event_bus::refresh_gui::GuiComponent::WindowBar,
                    ]);
                }
            });
        })
        .detach();
    }

    pub(in crate::gui) fn rebuild_tree(&mut self) {
        let (revision, snapshots) = DATA_CONTEXT.project.file_tree.snapshots();
        if !self.state.file_operation_running {
            self.state.expanded_directories.retain(|path| {
                path.as_os_str().is_empty()
                    || !path
                        .ancestors()
                        .take_while(|ancestor| !ancestor.as_os_str().is_empty())
                        .any(|ancestor| {
                            snapshots
                                .get(ancestor.parent().unwrap_or(Path::new("")))
                                .is_some_and(|snapshot| {
                                    snapshot.error.is_none()
                                        && !snapshot.entries.iter().any(|entry| {
                                            entry.relative_path == ancestor
                                                && entry.is_directory
                                                && !entry.is_link
                                        })
                                })
                        })
            });
            self.state.project_selection.retain(|path| {
                !snapshots
                    .get(path.parent().unwrap_or(Path::new("")))
                    .is_some_and(|snapshot| {
                        snapshot.error.is_none()
                            && !snapshot
                                .entries
                                .iter()
                                .any(|entry| entry.relative_path == *path)
                    })
            });
            if self
                .state
                .active_selection
                .as_ref()
                .is_some_and(|path| !self.state.project_selection.contains(path))
            {
                self.state.active_selection = None;
            }
        }
        let mut rows = Vec::new();
        if self.state.expanded_directories.contains(Path::new("")) {
            append_directory(
                FileTreeSource::Project,
                Path::new(""),
                1,
                &snapshots,
                &self.state.expanded_directories,
                &self.state.loading_directories,
                &mut rows,
            );
        }
        if let Some(edit) = &self.state.inline_file_edit {
            if matches!(
                edit.action,
                FileTreeMenuAction::NewFile | FileTreeMenuAction::NewDirectory
            ) {
                rows.retain(|row| !matches!(row, TreeRow::Message { directory, text, .. } if directory == &edit.directory && text == "空目录"));
                let position = if edit.directory.as_os_str().is_empty() {
                    Some((0, 1))
                } else {
                    rows.iter().enumerate().find_map(|(index, row)| match row {
                        TreeRow::Entry(entry, depth, _)
                            if entry.relative_path == edit.directory =>
                        {
                            Some((index + 1, depth + 1))
                        }
                        _ => None,
                    })
                };
                if let Some((index, depth)) = position {
                    rows.insert(index, TreeRow::InlineFile(depth));
                }
            }
        }
        self.append_libraries(&mut rows);
        self.state.tree_rows = rows;
        self.state.project_revision = revision;
        self.scroll_to_revealed_file();
        self.scroll_to_revealed_library();
    }
}

pub(super) fn append_directory(
    source: FileTreeSource,
    path: &Path,
    depth: usize,
    snapshots: &HashMap<PathBuf, Arc<DirectoryDataContextSnapshot>>,
    expanded: &HashSet<PathBuf>,
    loading: &HashSet<PathBuf>,
    rows: &mut Vec<TreeRow>,
) {
    let message = |text: String, retry: bool| TreeRow::Message {
        source,
        directory: path.to_owned(),
        depth,
        text,
        retry,
    };
    let Some(snapshot) = snapshots.get(path) else {
        rows.push(message("正在读取目录…".into(), false));
        return;
    };
    if loading.contains(path) {
        rows.push(message("正在读取目录…".into(), false));
    }
    if let Some(error) = &snapshot.error {
        rows.push(message(format!("读取失败，点击重试：{error}"), true));
    } else if snapshot.entries.is_empty() && !loading.contains(path) {
        let label = if source != FileTreeSource::Project && path.as_os_str().is_empty() {
            "没有可浏览的目录"
        } else {
            "空目录"
        };
        rows.push(message(label.into(), false));
    }
    for entry in snapshot.entries.iter() {
        rows.push(TreeRow::Entry(ProjectEntry::clone(entry), depth, source));
        if entry.is_directory && !entry.is_link && expanded.contains(&entry.relative_path) {
            append_directory(
                source,
                &entry.relative_path,
                depth + 1,
                snapshots,
                expanded,
                loading,
                rows,
            );
        }
    }
}

impl FileTree {
    pub(in crate::gui) fn apply_project_move(
        &mut self,
        source: &Path,
        destination: &Path,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) {
        let remap = |path: &Path| {
            path.strip_prefix(source)
                .map(|suffix| destination.join(suffix))
                .unwrap_or_else(|_| path.to_owned())
        };
        self.state.project_selection = self
            .state
            .project_selection
            .iter()
            .map(|path| remap(path))
            .collect();
        self.state.active_selection = self.state.active_selection.as_ref().map(|path| remap(path));
        self.state.expanded_directories = self
            .state
            .expanded_directories
            .iter()
            .map(|path| remap(path))
            .collect();
        self.state
            .expanded_directories
            .insert(destination.parent().unwrap_or(Path::new("")).to_owned());
        self.state.expanded_directories.insert(PathBuf::new());
        self.send(crate::event_bus::gui_event::GuiEvent::Editor(
            crate::gui::main_window::content_area::editor::Event::RemapFiles(
                source.to_owned(),
                destination.to_owned(),
            ),
        ));
    }
}
