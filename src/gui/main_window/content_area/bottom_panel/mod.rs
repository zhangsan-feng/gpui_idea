mod core;
mod external;
mod ui;
use super::git_panel::GitPanel;
use crate::gui::main_window::Workspace;
use crate::gui::main_window::ui::*;
use std::collections::HashMap;
pub(in crate::gui) struct State {
    pub(in crate::gui) run_config_revision: u64,

    pub(in crate::gui) run_configuration_window: Option<AnyWindowHandle>,
    run_configuration_window_opening: bool,

    pub(in crate::gui) terminal_tabs: Vec<TerminalTab>,
    pub(in crate::gui) active_terminal: usize,
    pub(in crate::gui) terminal_sequence: u64,
    pub(in crate::gui) run_views: HashMap<
        crate::domain::terminal::TerminalId,
        Entity<crate::gui::component::terminal::TerminalView>,
    >,
    pub(in crate::gui) statistics_loading: bool,
    pub(in crate::gui) statistics_scroll: UniformListScrollHandle,
    statistics_horizontal_scroll: ScrollHandle,
    statistics_horizontal_overflow: bool,
    pub(in crate::gui) active_tool: ToolWindow,
    pub(in crate::gui) run_terminal: Entity<crate::gui::component::terminal::TerminalView>,
}

pub(crate) struct BottomPanel {
    pub(in crate::gui) state: State,
    git_panel: Entity<GitPanel>,
    workspace: gpui_kit::WeakEntity<Workspace>,
    subscription: Option<gpui_kit::Task<()>>,
}

pub(in crate::gui) fn init_component_data(
    cx: &mut App,
    session: &Option<crate::domain::history::WorkspaceSession>,
) -> State {
    State {
        run_config_revision: DATA_CONTEXT.project.run_configuration().request,

        run_configuration_window: None,
        run_configuration_window_opening: false,

        terminal_tabs: vec![TerminalTab {
            id: crate::domain::terminal::TerminalId::Shell,
            label: "Local".into(),
            view: cx.new(|cx| {
                crate::gui::component::terminal::TerminalView::new(
                    crate::domain::terminal::TerminalId::Shell,
                    cx,
                )
            }),
        }],
        active_terminal: 0,
        terminal_sequence: 0,
        run_views: HashMap::new(),
        statistics_loading: false,
        statistics_scroll: UniformListScrollHandle::new(),
        statistics_horizontal_scroll: ScrollHandle::new(),
        statistics_horizontal_overflow: false,
        active_tool: session
            .as_ref()
            .map_or(ToolWindow::Run, |saved| saved.active_tool),
        run_terminal: cx.new(|cx| {
            crate::gui::component::terminal::TerminalView::new(
                crate::domain::terminal::TerminalId::Run,
                cx,
            )
        }),
    }
}

pub(in crate::gui) struct TerminalTab {
    pub(in crate::gui) id: crate::domain::terminal::TerminalId,
    pub(in crate::gui) label: String,
    pub(in crate::gui) view: Entity<crate::gui::component::terminal::TerminalView>,
}

pub(super) use crate::domain::history::ToolWindow;
impl ToolWindow {
    pub(in crate::gui) fn label(self) -> &'static str {
        match self {
            Self::Run => "运行",
            Self::Statistics => "统计",
            Self::Git => "Git",
            Self::Terminal => "终端",
        }
    }
}

#[derive(Clone)]
pub(crate) enum Event {
    Initialize,
    ToggleTool(ToolWindow),
    RefreshGit,
    GitAction(crate::domain::git::GitAction),
    OpenRunConfiguration,
    ResetRunAutomatic,
    StartExecution(crate::domain::run::RunAction),
    RunFile(std::path::PathBuf),
    OpenTerminal(std::path::PathBuf),
    StopRun,
    SetRunProfile(String),
}

impl BottomPanel {
    pub(in crate::gui::main_window) fn new(
        workspace: gpui_kit::WeakEntity<Workspace>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let session = DATA_CONTEXT.startup().session.clone();
        let mut this = Self {
            state: init_component_data(cx, &session),
            git_panel: cx.new(|cx| GitPanel::new(workspace.clone(), window, cx)),
            workspace,
            subscription: None,
        };
        this.start_subscribe(window, cx);
        this
    }
    fn start_subscribe(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut refresh = crate::event_bus::EVENT_BUS
            .refresh_gui
            .subscribe(crate::event_bus::refresh_gui::GuiComponent::BottomPanel);
        let mut events = crate::event_bus::EVENT_BUS.gui_event.subscribe(
            self.workspace.entity_id(),
            crate::event_bus::refresh_gui::GuiComponent::BottomPanel,
        );
        self.subscription = Some(cx.spawn_in(window, async move |view, cx| {
            loop {
                let event = tokio::select! {
                    changed = refresh.changed() => { if changed.is_err() { break; } None }
                    event = events.receiver.recv() => { let Some(event) = event else { break; }; Some(event) }
                };
                if view
                    .update_in(cx, |this, window, cx| {
                        if let Some(event) = event {
                            this.handle_event(event, window, cx);
                        } else {
                            this.sync_run_configuration(window, cx);
                            this.sync_run_views(cx);
                            this.git_panel.update(cx, |_, cx| cx.notify());
                        }
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        }));
    }
    fn handle_event(
        &mut self,
        event: crate::event_bus::gui_event::GuiEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let crate::event_bus::gui_event::GuiEvent::BottomPanel(event) = event {
            match event {
                Event::Initialize => {
                    self.initialize(cx);
                }
                Event::ToggleTool(value) => {
                    self.toggle_tool(value, cx);
                }
                Event::GitAction(action) => self.git_panel.update(cx, |git, cx| {
                    git.git_action(action, window, cx);
                }),
                Event::RefreshGit => {
                    self.git_panel.update(cx, |git, cx| git.refresh_git(cx));
                }
                Event::OpenRunConfiguration => {
                    self.open_run_configuration(window, cx);
                }
                Event::ResetRunAutomatic => {
                    self.reset_run_automatic(window, cx);
                }
                Event::StartExecution(value) => {
                    self.start_execution(value, window, cx);
                }
                Event::RunFile(file) => self.run_file(file, cx),
                Event::OpenTerminal(directory) => self.open_terminal(directory, cx),
                Event::StopRun => {
                    self.stop_run(cx);
                }
                Event::SetRunProfile(value) => {
                    self.set_run_profile(value, window, cx);
                }
            }
        }
    }
}
impl Render for BottomPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.render_tool_panel(cx)
    }
}
