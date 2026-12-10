use crate::gui::main_window::window_bar::WindowBar;
use crate::{
    application::{APPLICATION, lifecycle::run_application},
    gui::project_manager_window::{self, ProjectWindowKind},
};
use gpui_kit::Context;
use std::path::PathBuf;

impl WindowBar {
    pub(in crate::gui) fn open_project_window(
        &mut self,
        mode: ProjectWindowKind,
        parent: &gpui_kit::Window,
        cx: &mut Context<WindowBar>,
    ) {
        if let Some(window) = self.state.project_windows.get(&mode) {
            if window
                .update(cx, |_, window, _| window.activate_window())
                .is_ok()
            {
                return;
            }
        }
        if !self.state.opening_project_windows.insert(mode) {
            return;
        }
        let opening = project_manager_window::open(mode, parent, cx);
        cx.spawn(async move |this, cx| {
            let result = opening.await;
            let _ = this.update(cx, |this, _| {
                this.state.opening_project_windows.remove(&mode);
                match result {
                    Ok(window) => {
                        this.state.project_windows.insert(mode, window);
                    }
                    Err(error) => this.send(crate::event_bus::gui_event::GuiEvent::BottomSidebar(
                        crate::gui::main_window::bottom_sidebar::Event::Notice(Some(format!(
                            "无法打开项目窗口：{error:#}"
                        ))),
                    )),
                }
            });
        })
        .detach();
    }
    pub(in crate::gui) fn open_recent_project(
        &mut self,
        path: PathBuf,
        cx: &mut Context<WindowBar>,
    ) {
        if self.state.closing {
            return;
        }
        cx.spawn(async move |this, cx| {
            let result =
                run_application(async move { APPLICATION.projects.open(path).await }).await;
            let _ = this.update(cx, |this, _cx| {
                if let Err(error) = result {
                    this.send(crate::event_bus::gui_event::GuiEvent::BottomSidebar(
                        crate::gui::main_window::bottom_sidebar::Event::Notice(Some(format!(
                            "无法打开项目：{error:#}"
                        ))),
                    ));
                }
                crate::event_bus::EVENT_BUS
                    .refresh_gui
                    .notify(&[crate::event_bus::refresh_gui::GuiComponent::BottomSidebar]);
            });
        })
        .detach();
    }
    pub(in crate::gui) fn forget_recent_project(
        &mut self,
        path: PathBuf,
        cx: &mut Context<WindowBar>,
    ) {
        if self.state.closing {
            return;
        }
        cx.spawn(async move |this, cx| {
            let result =
                run_application(async move { APPLICATION.projects.forget(path).await }).await;
            let _ = this.update(cx, |this, _cx| {
                if let Err(error) = result {
                    this.send(crate::event_bus::gui_event::GuiEvent::BottomSidebar(
                        crate::gui::main_window::bottom_sidebar::Event::Notice(Some(format!(
                            "无法移除最近项目：{error:#}"
                        ))),
                    ));
                }
                crate::event_bus::EVENT_BUS.refresh_gui.notify(&[
                    crate::event_bus::refresh_gui::GuiComponent::WindowBar,
                    crate::event_bus::refresh_gui::GuiComponent::BottomSidebar,
                ]);
            });
        })
        .detach();
    }
    pub(in crate::gui) fn refresh_recent_projects(&mut self, cx: &mut Context<WindowBar>) {
        if self.state.closing {
            return;
        }
        cx.spawn(async move |_, _| {
            let _ = run_application(async {
                let _ = APPLICATION.history.load().await;
                APPLICATION.projects.refresh_recent_availability().await
            })
            .await;
        })
        .detach();
    }
}
