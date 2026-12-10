use super::SettingsWindow;
use gpui_kit::{
    component::{scroll::Scrollbar, v_flex},
    *,
};

impl SettingsWindow {
    pub(in crate::gui) fn render_appearance(&self, cx: &mut Context<Self>) -> Div {
        v_flex()
            .h_full()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .child(crate::gui::component::panel::settings_header("外观"))
            .child(
                div()
                    .h(px(1.))
                    .mx_4()
                    .flex_shrink_0()
                    .bg(crate::component::appearance::border(0xe5e7eb)),
            )
            .child(crate::gui::component::scroll::vertical_scroll_view(
                &self.appearance_scroll,
                v_flex()
                    .id("appearance-settings-content")
                    .size_full()
                    .min_w_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.appearance_scroll)
                    .pt_4()
                    .pb_4()
                    .pl_8()
                    .pr(px(16.) + Scrollbar::width())
                    .gap_5()
                    .child(self.render_themes(cx)),
            ))
    }
}
