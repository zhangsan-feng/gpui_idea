use super::core;
pub use super::core::StartupAction;
use crate::infrastructure::INFRASTRUCTURE;
use anyhow::Result;
use std::path::PathBuf;
use tokio::sync::mpsc;

pub fn initialize() -> Result<()> {
    core::initialize()?;
    tracing::info!("application services initialized");
    Ok(())
}

pub async fn prepare_startup() -> Result<StartupAction> {
    run_application(core::prepare_startup()).await
}

pub(crate) async fn mark_window_active() -> Result<()> {
    run_application(async { INFRASTRUCTURE.window_ipc.mark_active().await }).await
}

pub(crate) fn set_accepting_external_files(accepting: bool) {
    INFRASTRUCTURE
        .window_ipc
        .set_accepting_requests(accepting);
}

pub(crate) fn take_external_file_receiver() -> Option<mpsc::UnboundedReceiver<PathBuf>> {
    INFRASTRUCTURE.window_ipc.take_file_receiver()
}

pub(crate) async fn stop_external_file_server() {
    let _ = run_application(async {
        INFRASTRUCTURE.window_ipc.shutdown().await;
        Ok(())
    })
    .await;
}

pub(crate) async fn start_language_server() -> Result<()> {
    run_application(super::language_server::start()).await
}

pub async fn shutdown() {
    INFRASTRUCTURE.window_ipc.shutdown().await;
    if let Err(error) = crate::application::APPLICATION
        .settings
        .flush_editor_font_size()
        .await
    {
        tracing::error!(%error, "failed to save editor font size on shutdown");
    }
    INFRASTRUCTURE.language_servers.shutdown().await;
    crate::application::APPLICATION.file_watch.shutdown().await;
    INFRASTRUCTURE.terminal.shutdown().await;
    INFRASTRUCTURE.timer.shutdown().await;
}

pub async fn wait_timer(name: &'static str, delay: std::time::Duration) -> Result<()> {
    run_application(async move { INFRASTRUCTURE.timer.delay(name, delay).await }).await
}

pub async fn run_application<T: Send + 'static>(
    operation: impl std::future::Future<Output = Result<T>> + Send + 'static,
) -> Result<T> {
    INFRASTRUCTURE.run(operation).await
}
