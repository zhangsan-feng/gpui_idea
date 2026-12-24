pub(crate) mod assets;
#[cfg(windows)]
pub(crate) mod clipboard;
mod external;
mod git;
mod history;
mod language_server;
pub(crate) use language_server::CompletionResolver;
pub mod logging;
pub(crate) mod paths;
mod process_environment;
mod projects;
mod proxy;
mod runtime;
mod settings;
mod system_integration;
mod timer;
pub(crate) use crate::event_bus::timer_event::TimerRegistration;
mod terminal;
mod window_ipc;
// File-management capabilities are exposed through INFRASTRUCTURE.filesystem.
#[allow(dead_code)]
mod filesystem;
pub(crate) use filesystem::{FileSubscription, LocalChangeGuard, try_run_elevated_save_from_args};

use std::sync::{LazyLock, OnceLock};

pub(crate) static INFRASTRUCTURE: LazyLock<InfrastructureContext> =
    LazyLock::new(InfrastructureContext::new);

pub(crate) struct InfrastructureContext {
    pub(crate) system_integration: system_integration::SystemIntegration,
    pub(crate) proxy: proxy::ProxyStore,
    pub(crate) settings: settings::SettingsStore,
    pub(crate) git: git::Git,
    pub(crate) projects: projects::ProjectStore,
    pub(crate) timer: timer::TimerPipeline,
    pub(crate) terminal: terminal::TerminalStore,
    pub(crate) history: history::HistoryStore,
    pub(crate) filesystem: filesystem::FileSystem,
    pub(crate) language_servers: language_server::LanguageServers,
    pub(crate) window_ipc: window_ipc::WindowIpc,
    runtime: OnceLock<runtime::AppRuntime>,
}

impl InfrastructureContext {
    fn new() -> Self {
        Self {
            system_integration: system_integration::SystemIntegration,
            proxy: proxy::ProxyStore::new(),
            settings: settings::SettingsStore,
            git: git::Git,
            projects: projects::ProjectStore,
            timer: timer::TimerPipeline::new(),
            terminal: terminal::TerminalStore::new(),
            history: history::HistoryStore::new(history::HistoryStore::default_path()),
            filesystem: filesystem::FileSystem::new(),
            language_servers: language_server::LanguageServers::new(),
            window_ipc: window_ipc::WindowIpc::new(),
            runtime: OnceLock::new(),
        }
    }
}
