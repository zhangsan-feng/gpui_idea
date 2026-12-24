use super::WindowIpc;
use anyhow::Result;
use std::path::PathBuf;
use tokio::sync::mpsc;

impl WindowIpc {
    pub(crate) async fn forward_single_file_or_listen(&self, path: PathBuf) -> Result<bool> {
        tokio::task::spawn_blocking(move || {
            crate::infrastructure::INFRASTRUCTURE
                .window_ipc
                .forward_or_listen(&path)
        })
        .await?
    }

    pub(crate) async fn start(&self, project_root: Option<PathBuf>) -> Result<()> {
        tokio::task::spawn_blocking(move || {
            crate::infrastructure::INFRASTRUCTURE
                .window_ipc
                .start_server(project_root)
        })
        .await?
    }

    pub(crate) async fn mark_active(&self) -> Result<()> {
        tokio::task::spawn_blocking(|| {
            crate::infrastructure::INFRASTRUCTURE
                .window_ipc
                .touch_active()
        })
        .await?
    }

    pub(crate) fn set_accepting_requests(&self, accepting: bool) {
        self.set_accepting(accepting);
    }

    pub(crate) fn take_file_receiver(&self) -> Option<mpsc::UnboundedReceiver<PathBuf>> {
        self.take_receiver()
    }

    pub(crate) async fn shutdown(&self) {
        let _ = tokio::task::spawn_blocking(|| {
            crate::infrastructure::INFRASTRUCTURE
                .window_ipc
                .stop_server()
        })
        .await;
    }
}
