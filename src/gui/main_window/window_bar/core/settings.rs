use crate::gui::main_window::window_bar::WindowBar;
use gpui_kit::{AppContext as _, Context, Window, px, size};

impl WindowBar {
    pub(in crate::gui) fn open_settings(
        &mut self,
        window: &mut Window,
        cx: &mut Context<WindowBar>,
    ) {
        if self.state.closing || self.state.close_prompt_open || self.state.settings_window_opening
        {
            return;
        }
        if let Some(handle) = self.state.settings_window {
            if handle
                .update(cx, |_, window, _| window.activate_window())
                .is_ok()
            {
                return;
            }
        }
        self.state.settings_window_opening = true;
        let opening = crate::gui::external::open_tool_window(
            "设置",
            size(px(1120.), px(680.)),
            window,
            cx,
            |window, cx| cx.new(|cx| crate::gui::settings_window::SettingsWindow::new(window, cx)),
        );
        cx.spawn(async move |this, cx| {
            let result = opening.await;
            let _ = this.update(cx, |this, _| {
                this.state.settings_window_opening = false;
                match result {
                    Ok((handle, _)) => this.state.settings_window = Some(handle),
                    Err(error) => {
                        this.send(crate::event_bus::gui_event::GuiEvent::BottomSidebar(
                            crate::gui::main_window::bottom_sidebar::Event::Notice(Some(format!(
                                "无法打开配置窗口：{error:#}"
                            ))),
                        ));
                        crate::event_bus::EVENT_BUS
                            .refresh_gui
                            .notify(&[crate::event_bus::refresh_gui::GuiComponent::BottomSidebar]);
                    }
                }
            });
        })
        .detach();
    }
}
