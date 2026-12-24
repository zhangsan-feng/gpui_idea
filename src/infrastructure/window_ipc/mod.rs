mod core;
mod external;

use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use tokio::sync::mpsc;

pub(crate) struct WindowIpc {
    state: Mutex<Option<ServerState>>,
    receiver: Mutex<Option<mpsc::UnboundedReceiver<PathBuf>>>,
}

impl WindowIpc {
    pub(crate) fn new() -> Self {
        Self {
            state: Mutex::new(None),
            receiver: Mutex::new(None),
        }
    }
}

struct ServerState {
    endpoint_path: PathBuf,
    pid: u32,
    port: u16,
    token: String,
    project_root: Option<PathBuf>,
    accepting: Arc<AtomicBool>,
    shutdown: Arc<AtomicBool>,
}

impl ServerState {
    fn stop(&self) {
        self.accepting.store(false, Ordering::SeqCst);
        self.shutdown.store(true, Ordering::SeqCst);
        let _ = std::fs::remove_file(&self.endpoint_path);
        let _ = std::net::TcpStream::connect_timeout(
            &std::net::SocketAddr::from(([127, 0, 0, 1], self.port)),
            std::time::Duration::from_millis(100),
        );
    }
}
