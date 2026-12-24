use super::{ServerState, WindowIpc};
use anyhow::{Context as _, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::hash_map::RandomState,
    fs::{self, File},
    hash::{BuildHasher as _, Hasher as _},
    io::{BufRead as _, BufReader, Read as _, Write as _},
    net::{SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::sync::mpsc;

const CONNECT_TIMEOUT: Duration = Duration::from_millis(300);
const IO_TIMEOUT: Duration = Duration::from_secs(2);
const MAX_MESSAGE_BYTES: usize = 64 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
struct WindowEndpoint {
    pid: u32,
    port: u16,
    token: String,
    project_root: Option<PathBuf>,
    last_active_ms: u64,
}

#[derive(Debug, Serialize, Deserialize)]
struct OpenFileRequest {
    token: String,
    path: PathBuf,
}

impl WindowIpc {
    /// Atomically checks for an existing live window to open `path`.
    /// Returns `Ok(true)` if forwarded to an existing window, or `Ok(false)` after
    /// registering this process as a new standalone receiver window.
    pub(super) fn forward_or_listen(&self, path: &Path) -> Result<bool> {
        let _lock = lock_coordination()?;
        if try_forward_locked(path) {
            return Ok(true);
        }
        self.start_server_locked(None)?;
        Ok(false)
    }

    pub(super) fn start_server(&self, project_root: Option<PathBuf>) -> Result<()> {
        let _lock = lock_coordination()?;
        self.start_server_locked(project_root)
    }

    pub(super) fn touch_active(&self) -> Result<()> {
        let endpoint = {
            let guard = self.state.lock().unwrap_or_else(|error| error.into_inner());
            let Some(server) = guard.as_ref() else {
                return Ok(());
            };
            if server.shutdown.load(Ordering::SeqCst) {
                return Ok(());
            }
            (
                server.endpoint_path.clone(),
                WindowEndpoint {
                    pid: server.pid,
                    port: server.port,
                    token: server.token.clone(),
                    project_root: server.project_root.clone(),
                    last_active_ms: now_ms(),
                },
            )
        };
        let _lock = lock_coordination()?;
        // Recheck shutdown after acquiring the lock so we never recreate a removed file.
        let active = {
            let guard = self.state.lock().unwrap_or_else(|error| error.into_inner());
            guard
                .as_ref()
                .is_some_and(|server| !server.shutdown.load(Ordering::SeqCst))
        };
        if active {
            write_endpoint(&endpoint.0, &endpoint.1)?;
        }
        Ok(())
    }

    pub(super) fn set_accepting(&self, accepting: bool) {
        let guard = self.state.lock().unwrap_or_else(|error| error.into_inner());
        if let Some(server) = guard.as_ref() {
            if !server.shutdown.load(Ordering::SeqCst) {
                server.accepting.store(accepting, Ordering::SeqCst);
            }
        }
    }

    pub(super) fn stop_server(&self) {
        let server = self
            .state
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take();
        if let Some(server) = server {
            server.stop();
            tracing::info!(pid = server.pid, port = server.port, "window IPC server stopped");
        }
    }

    pub(super) fn take_receiver(&self) -> Option<mpsc::UnboundedReceiver<PathBuf>> {
        self.receiver
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take()
    }

    fn start_server_locked(&self, project_root: Option<PathBuf>) -> Result<()> {
        let mut guard = self.state.lock().unwrap_or_else(|error| error.into_inner());
        if guard.is_some() {
            return Ok(());
        }
        let listener =
            TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0))).context("无法绑定窗口通信端口")?;
        let port = listener.local_addr()?.port();
        let pid = std::process::id();
        let token = generate_token(pid, port);
        let endpoint_path = ipc_directory().join(format!("{pid}.json"));
        let accepting = Arc::new(AtomicBool::new(true));
        let shutdown = Arc::new(AtomicBool::new(false));
        let (sender, receiver) = mpsc::unbounded_channel();

        let endpoint = WindowEndpoint {
            pid,
            port,
            token: token.clone(),
            project_root: project_root.clone(),
            last_active_ms: now_ms(),
        };
        write_endpoint(&endpoint_path, &endpoint)?;

        let server_token = token.clone();
        let server_accepting = Arc::clone(&accepting);
        let server_shutdown = Arc::clone(&shutdown);
        std::thread::Builder::new()
            .name("window-ipc".to_owned())
            .spawn(move || {
                accept_loop(listener, server_token, server_accepting, server_shutdown, sender);
            })
            .context("无法启动窗口通信监听线程")?;

        *self
            .receiver
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = Some(receiver);
        *guard = Some(ServerState {
            endpoint_path,
            pid,
            port,
            token,
            project_root,
            accepting,
            shutdown,
        });
        tracing::info!(pid, port, "window IPC server listening for single-file requests");
        Ok(())
    }
}

fn accept_loop(
    listener: TcpListener,
    token: String,
    accepting: Arc<AtomicBool>,
    shutdown: Arc<AtomicBool>,
    sender: mpsc::UnboundedSender<PathBuf>,
) {
    for incoming in listener.incoming() {
        if shutdown.load(Ordering::SeqCst) {
            break;
        }
        let Ok(stream) = incoming else {
            continue;
        };
        if shutdown.load(Ordering::SeqCst) {
            break;
        }
        handle_connection(stream, &token, &accepting, &sender);
    }
}

fn handle_connection(
    mut stream: TcpStream,
    expected_token: &str,
    accepting: &AtomicBool,
    sender: &mpsc::UnboundedSender<PathBuf>,
) {
    let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(IO_TIMEOUT));

    let mut line = String::new();
    let read_ok = {
        let mut reader = BufReader::new(&stream);
        let mut limited = reader.by_ref().take(MAX_MESSAGE_BYTES as u64);
        limited.read_line(&mut line).is_ok()
    };
    if !read_ok || line.is_empty() {
        return;
    }
    let Ok(request) = serde_json::from_str::<OpenFileRequest>(line.trim()) else {
        let _ = stream.write_all(b"invalid\n");
        let _ = stream.flush();
        return;
    };
    if request.token != expected_token {
        let _ = stream.write_all(b"unauthorized\n");
        let _ = stream.flush();
        return;
    }
    if !accepting.load(Ordering::SeqCst) {
        let _ = stream.write_all(b"busy\n");
        let _ = stream.flush();
        return;
    }
    tracing::info!(file = %request.path.display(), "received single-file open request from another instance");
    if sender.send(request.path).is_ok() {
        let _ = stream.write_all(b"ok\n");
    } else {
        let _ = stream.write_all(b"busy\n");
    }
    let _ = stream.flush();
}

fn try_forward_locked(path: &Path) -> bool {
    let directory = ipc_directory();
    let Ok(entries) = fs::read_dir(&directory) else {
        return false;
    };
    let current_pid = std::process::id();
    let mut candidates = Vec::<(PathBuf, WindowEndpoint)>::new();

    for entry in entries.flatten() {
        let entry_path = entry.path();
        if entry_path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        let Ok(bytes) = fs::read(&entry_path) else {
            continue;
        };
        let Ok(endpoint) = serde_json::from_slice::<WindowEndpoint>(&bytes) else {
            let _ = fs::remove_file(&entry_path);
            continue;
        };
        if endpoint.pid == current_pid {
            continue;
        }
        if !process_alive(endpoint.pid) {
            tracing::debug!(pid = endpoint.pid, "pruning stale window IPC endpoint");
            let _ = fs::remove_file(&entry_path);
            continue;
        }
        candidates.push((entry_path, endpoint));
    }

    // Prefer a window whose project contains the file (deepest root first),
    // then fall back to the most recently active window.
    candidates.sort_by(|(_, left), (_, right)| {
        let left_match = matching_project_depth(left.project_root.as_deref(), path);
        let right_match = matching_project_depth(right.project_root.as_deref(), path);
        right_match
            .cmp(&left_match)
            .then_with(|| right.last_active_ms.cmp(&left.last_active_ms))
    });

    for (entry_path, endpoint) in candidates {
        allow_foreground(endpoint.pid);
        match send_open_request(&endpoint, path) {
            SendOutcome::Accepted => {
                tracing::info!(
                    pid = endpoint.pid,
                    port = endpoint.port,
                    file = %path.display(),
                    "forwarded single-file open request to existing window"
                );
                return true;
            }
            SendOutcome::Busy => {
                tracing::debug!(
                    pid = endpoint.pid,
                    "existing window is busy or closing; trying next candidate"
                );
            }
            SendOutcome::Unreachable => {
                tracing::debug!(
                    pid = endpoint.pid,
                    port = endpoint.port,
                    "window IPC endpoint unreachable; pruning if exited"
                );
                if !process_alive(endpoint.pid) {
                    let _ = fs::remove_file(&entry_path);
                }
            }
        }
    }
    false
}

enum SendOutcome {
    Accepted,
    Busy,
    Unreachable,
}

fn send_open_request(endpoint: &WindowEndpoint, path: &Path) -> SendOutcome {
    let address = SocketAddr::from(([127, 0, 0, 1], endpoint.port));
    let Ok(mut stream) = TcpStream::connect_timeout(&address, CONNECT_TIMEOUT) else {
        return SendOutcome::Unreachable;
    };
    let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(IO_TIMEOUT));

    let payload = match serde_json::to_string(&OpenFileRequest {
        token: endpoint.token.clone(),
        path: path.to_owned(),
    }) {
        Ok(payload) => payload,
        Err(_) => return SendOutcome::Unreachable,
    };
    if stream.write_all(payload.as_bytes()).is_err()
        || stream.write_all(b"\n").is_err()
        || stream.flush().is_err()
    {
        return SendOutcome::Unreachable;
    }

    let mut response = String::new();
    let mut reader = BufReader::new(&stream);
    if reader.read_line(&mut response).is_err() {
        return SendOutcome::Unreachable;
    }
    match response.trim() {
        "ok" => SendOutcome::Accepted,
        "busy" => SendOutcome::Busy,
        _ => SendOutcome::Unreachable,
    }
}

fn matching_project_depth(project_root: Option<&Path>, file: &Path) -> usize {
    let Some(root) = project_root.filter(|root| !root.as_os_str().is_empty()) else {
        return 0;
    };
    let root_normalized = strip_verbatim(root);
    let file_normalized = strip_verbatim(file);
    let root_parts: Vec<_> = root_normalized.components().collect();
    let file_parts: Vec<_> = file_normalized.components().collect();
    if file_parts.len() <= root_parts.len() {
        return 0;
    }
    let matches = root_parts.iter().zip(&file_parts).all(|(left, right)| {
        #[cfg(windows)]
        {
            left.as_os_str()
                .to_string_lossy()
                .eq_ignore_ascii_case(&right.as_os_str().to_string_lossy())
        }
        #[cfg(not(windows))]
        {
            left == right
        }
    });
    if matches { root_parts.len() } else { 0 }
}

fn strip_verbatim(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        let text = path.to_string_lossy();
        if let Some(network) = text.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{network}"));
        }
        if let Some(local) = text.strip_prefix(r"\\?\") {
            return PathBuf::from(local);
        }
    }
    path.to_owned()
}

fn write_endpoint(path: &Path, endpoint: &WindowEndpoint) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    let bytes = serde_json::to_vec(endpoint)?;
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, path).or_else(|_| {
        let _ = fs::remove_file(path);
        fs::rename(&tmp, path)
    })?;
    Ok(())
}

fn lock_coordination() -> Result<File> {
    let directory = ipc_directory();
    fs::create_dir_all(&directory)
        .with_context(|| format!("无法创建窗口通信目录 {}", directory.display()))?;
    let file = File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(directory.join("open.lock"))
        .context("无法打开窗口通信锁文件")?;
    file.lock().context("无法锁定窗口通信锁文件")?;
    Ok(file)
}

fn ipc_directory() -> PathBuf {
    #[cfg(windows)]
    let user_data = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(not(windows))]
    let user_data = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state")));

    user_data
        .filter(|path| path.is_absolute())
        .map(|path| path.join("gpui_idea"))
        .unwrap_or_else(|| crate::infrastructure::paths::get().data.clone())
        .join("window-ipc")
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn generate_token(pid: u32, port: u16) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let mut first = RandomState::new().build_hasher();
    first.write_u32(pid);
    first.write_u16(port);
    first.write_u128(nanos);
    let mut second = RandomState::new().build_hasher();
    second.write_u128(nanos.rotate_left(37));
    second.write_u32(pid ^ 0xa5a5_5a5a);
    format!("{:016x}{:016x}", first.finish(), second.finish())
}

#[cfg(windows)]
fn process_alive(pid: u32) -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    const STILL_ACTIVE: u32 = 259;
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        let mut code = 0u32;
        let alive = GetExitCodeProcess(handle, &mut code).is_ok() && code == STILL_ACTIVE;
        let _ = CloseHandle(handle);
        alive
    }
}

#[cfg(not(windows))]
fn process_alive(_pid: u32) -> bool {
    true
}

#[cfg(windows)]
fn allow_foreground(pid: u32) {
    use windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;
    unsafe {
        let _ = AllowSetForegroundWindow(pid);
    }
}

#[cfg(not(windows))]
fn allow_foreground(_pid: u32) {}
