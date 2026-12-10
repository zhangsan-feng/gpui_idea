use super::GitPanel;
use crate::domain::history::ToolWindow;
use crate::event_bus::{EVENT_BUS, gui_event::GuiEvent};
use crate::gui::main_window::content_area::bottom_panel::Event;

impl GitPanel {
    pub(super) fn send(&self, event: GuiEvent) {
        EVENT_BUS.gui_event.send(self.workspace.entity_id(), event);
    }

    pub(super) fn close(&self) {
        self.send(GuiEvent::BottomPanel(Event::ToggleTool(ToolWindow::Git)));
    }
}
