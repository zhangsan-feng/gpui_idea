use crate::data_context::DATA_CONTEXT;
use crate::gui::main_window::ProjectFile;
use crate::gui::main_window::content_area::editor::Editor;
use gpui_kit::{Context, ExternalPaths, Window};
use std::path::{Path, PathBuf};

const MAX_DROP_FILES: usize = 16;

impl Editor {
    pub(in crate::gui) fn open_external_file(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Editor>,
    ) {
        if self.peer_window_bar(cx).read(cx).state.closing
            || self.peer_window_bar(cx).read(cx).state.close_prompt_open
        {
            return;
        }
        tracing::info!(file = %path.display(), "opening external single file in existing window");
        let file = self.resolve_external_file(&path);
        self.select_file(file, window, cx);
        window.activate_window();
        crate::event_bus::EVENT_BUS.refresh_gui.notify(&[
            crate::event_bus::refresh_gui::GuiComponent::Editor,
            crate::event_bus::refresh_gui::GuiComponent::FileTree,
            crate::event_bus::refresh_gui::GuiComponent::BottomSidebar,
            crate::event_bus::refresh_gui::GuiComponent::WindowBar,
        ]);
    }

    pub(in crate::gui) fn open_dropped_files(
        &mut self,
        paths: &ExternalPaths,
        window: &mut Window,
        cx: &mut Context<Editor>,
    ) {
        if self.peer_window_bar(cx).read(cx).state.closing
            || self.peer_window_bar(cx).read(cx).state.close_prompt_open
        {
            return;
        }
        tracing::info!(
            count = paths.paths().len(),
            "external files dropped into workspace"
        );
        for path in paths.paths().iter().take(MAX_DROP_FILES) {
            let file = self.resolve_external_file(path);
            self.select_file(file, window, cx);
        }
        if paths.paths().len() > MAX_DROP_FILES {
            self.send(crate::event_bus::gui_event::GuiEvent::BottomSidebar(
                crate::gui::main_window::bottom_sidebar::Event::Notice(Some(
                    "一次最多打开 16 个拖入文件，其余文件未打开".into(),
                )),
            ));
        }
        crate::event_bus::EVENT_BUS.refresh_gui.notify(&[
            crate::event_bus::refresh_gui::GuiComponent::Editor,
            crate::event_bus::refresh_gui::GuiComponent::FileTree,
            crate::event_bus::refresh_gui::GuiComponent::BottomSidebar,
            crate::event_bus::refresh_gui::GuiComponent::WindowBar,
        ]);
    }

    fn resolve_external_file(&self, path: &Path) -> ProjectFile {
        let root = DATA_CONTEXT.project_root();
        let target_identity = crate::domain::history::project_identity(path);
        if let Some(existing) = self.state.open_files.iter().find(|opened| {
            crate::domain::history::project_identity(&opened.path(root)) == target_identity
        }) {
            return existing.clone();
        }
        ProjectFile(project_relative_or_absolute(root, path))
    }
}

fn project_relative_or_absolute(root: &Path, path: &Path) -> PathBuf {
    if root.as_os_str().is_empty() {
        return path.to_owned();
    }
    let root_normalized = strip_verbatim(root);
    let path_normalized = strip_verbatim(path);
    let root_parts: Vec<_> = root_normalized.components().collect();
    let path_parts: Vec<_> = path_normalized.components().collect();
    let in_project = path_parts.len() > root_parts.len()
        && root_parts.iter().zip(&path_parts).all(|(root, path)| {
            #[cfg(windows)]
            {
                root.as_os_str()
                    .to_string_lossy()
                    .eq_ignore_ascii_case(&path.as_os_str().to_string_lossy())
            }
            #[cfg(not(windows))]
            {
                root == path
            }
        });
    if in_project {
        path_parts[root_parts.len()..]
            .iter()
            .map(|part| part.as_os_str())
            .collect()
    } else {
        path.to_owned()
    }
}

fn strip_verbatim(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        let text = path.to_string_lossy();
        if let Some(network) = text.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{network}"));
        }
        if let Some(local) = text.strip_prefix(r"\\?\") {
            return PathBuf::from(local);
        }
    }
    path.to_owned()
}
