use super::{ProjectManagerWindow, ProjectWindowKind};
use anyhow::Result;
use gpui_kit::{AnyWindowHandle, App, AppContext as _, AsyncApp, Task, px, size};
pub(crate) fn open(
    mode: ProjectWindowKind,
    parent: &gpui_kit::Window,
    cx: &mut App,
) -> Task<Result<AnyWindowHandle>> {
    let started = std::time::Instant::now();
    tracing::info!(mode = mode.title(), "project manager window opening");
    let opening = crate::gui::external::open_tool_window(
        mode.title(),
        if mode == ProjectWindowKind::Create {
            size(px(840.), px(600.))
        } else {
            size(px(640.), px(510.))
        },
        parent,
        cx,
        move |window, cx| cx.new(|cx| ProjectManagerWindow::new(mode, window, cx)),
    );
    cx.spawn(async move |_: &mut AsyncApp| {
        let (window, _) = opening.await?;
        tracing::info!(
            mode = mode.title(),
            elapsed_ms = started.elapsed().as_millis(),
            "project manager window opened"
        );
        Ok(window)
    })
}
