use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::{
    fmt, fs,
    path::{Path, PathBuf},
};

pub(crate) const ELEVATED_SAVE_ARG: &str = "--elevated-save";

#[derive(Debug)]
pub(crate) struct ElevationCancelledError;

impl fmt::Display for ElevationCancelledError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("已取消管理员授权，文件未保存")
    }
}

impl std::error::Error for ElevationCancelledError {}

#[derive(Serialize, Deserialize)]
struct ElevatedSaveRequest {
    root: PathBuf,
    relative: PathBuf,
    content_file: PathBuf,
    expected_file: PathBuf,
    result_file: PathBuf,
}

#[derive(Serialize, Deserialize)]
struct ElevatedSaveResult {
    ok: bool,
    error: Option<String>,
}

pub(crate) fn can_elevate_save(path: &Path, error: &anyhow::Error) -> bool {
    #[cfg(windows)]
    {
        let process_elevated = is_process_elevated();
        let permission_denied = is_permission_denied(error);
        let readonly = fs::metadata(path)
            .map(|metadata| metadata.permissions().readonly())
            .ok();
        let result = !process_elevated && permission_denied;
        tracing::debug!(
            path = %path.display(),
            process_elevated,
            permission_denied,
            readonly = ?readonly,
            error = %format!("{error:#}"),
            result,
            "evaluated whether save error should retry automatically with administrator privileges"
        );
        result
    }
    #[cfg(not(windows))]
    {
        let _ = (path, error);
        false
    }
}

#[cfg(windows)]
fn is_permission_denied(error: &anyhow::Error) -> bool {
    error.chain().any(|cause| {
        cause.downcast_ref::<std::io::Error>().is_some_and(|io| {
            io.kind() == std::io::ErrorKind::PermissionDenied || io.raw_os_error() == Some(5)
        })
    })
}

pub(super) fn save_elevated(
    root: &Path,
    relative: &Path,
    contents: &[u8],
    expected: &[u8],
) -> Result<()> {
    #[cfg(windows)]
    {
        save_elevated_windows(root, relative, contents, expected)
    }
    #[cfg(not(windows))]
    {
        let _ = (root, relative, contents, expected);
        bail!("当前系统不支持管理员提权保存")
    }
}

pub(crate) fn try_run_elevated_save_from_args() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    let mut request_path = None;
    while let Some(arg) = args.next() {
        if arg == ELEVATED_SAVE_ARG {
            request_path = args.next().map(PathBuf::from);
            break;
        }
    }
    let request_path = request_path?;
    Some(match execute_elevated_save(&request_path) {
        Ok(()) => 0,
        Err(_) => 1,
    })
}

struct ReadonlyRestoreGuard {
    path: PathBuf,
}

impl ReadonlyRestoreGuard {
    fn clear_if_readonly(path: &Path) -> Result<Option<Self>> {
        let mut permissions = fs::metadata(path)
            .context("无法读取目标文件属性")?
            .permissions();
        if !permissions.readonly() {
            return Ok(None);
        }
        permissions.set_readonly(false);
        fs::set_permissions(path, permissions).context("无法临时取消文件只读属性")?;
        Ok(Some(Self {
            path: path.to_path_buf(),
        }))
    }
}

impl Drop for ReadonlyRestoreGuard {
    fn drop(&mut self) {
        if let Ok(metadata) = fs::metadata(&self.path) {
            let mut permissions = metadata.permissions();
            permissions.set_readonly(true);
            let _ = fs::set_permissions(&self.path, permissions);
        }
    }
}

fn execute_elevated_save(request_path: &Path) -> Result<()> {
    let raw = fs::read_to_string(request_path).context("无法读取提权保存请求")?;
    let request: ElevatedSaveRequest =
        serde_json::from_str(&raw).context("提权保存请求格式无效")?;
    let outcome = (|| -> Result<()> {
        let contents = fs::read(&request.content_file).context("无法读取待保存文件内容")?;
        let expected = fs::read(&request.expected_file).context("无法读取文件基线内容")?;
        let target = super::super::core::path::resolve(&request.root, &request.relative, false)?;
        let _readonly_guard = ReadonlyRestoreGuard::clear_if_readonly(&target)?;
        super::super::core::write_file(&request.root, &request.relative, &contents, &expected)
    })();
    let result_payload = match &outcome {
        Ok(()) => ElevatedSaveResult {
            ok: true,
            error: None,
        },
        Err(error) => ElevatedSaveResult {
            ok: false,
            error: Some(format!("{error:#}")),
        },
    };
    if let Ok(serialized) = serde_json::to_vec(&result_payload) {
        let _ = fs::write(&request.result_file, serialized);
    }
    outcome
}

#[cfg(windows)]
fn save_elevated_windows(
    root: &Path,
    relative: &Path,
    contents: &[u8],
    expected: &[u8],
) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows::{
        Win32::{
            Foundation::{CloseHandle, ERROR_CANCELLED, HANDLE, WAIT_OBJECT_0, WIN32_ERROR},
            System::{
                Com::{
                    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx,
                    CoUninitialize,
                },
                Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject},
            },
            UI::{
                Shell::{
                    SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
                },
                WindowsAndMessaging::SW_HIDE,
            },
        },
        core::{PCWSTR, w},
    };

    struct ComGuard(bool);
    impl ComGuard {
        fn init() -> Self {
            let hr = unsafe {
                CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE)
            };
            Self(hr.is_ok())
        }
    }
    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.0 {
                unsafe {
                    CoUninitialize();
                }
            }
        }
    }

    struct HandleGuard(HANDLE);
    impl Drop for HandleGuard {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                unsafe {
                    let _ = CloseHandle(self.0);
                }
            }
        }
    }

    let temp_dir = tempfile::Builder::new()
        .prefix("gpui-elevated-save-")
        .tempdir()
        .context("无法创建提权保存临时目录")?;
    let content_file = temp_dir.path().join("content.bin");
    let expected_file = temp_dir.path().join("expected.bin");
    let request_file = temp_dir.path().join("request.json");
    let result_file = temp_dir.path().join("result.json");

    fs::write(&content_file, contents).context("无法写入待保存临时内容")?;
    fs::write(&expected_file, expected).context("无法写入文件基线临时内容")?;
    let request = ElevatedSaveRequest {
        root: root.to_path_buf(),
        relative: relative.to_path_buf(),
        content_file,
        expected_file,
        result_file: result_file.clone(),
    };
    let request_bytes = serde_json::to_vec(&request).context("无法序列化提权保存请求")?;
    fs::write(&request_file, request_bytes).context("无法写入提权保存请求")?;

    let executable = strip_extended_prefix(
        std::env::current_exe().context("无法定位当前应用程序以发起管理员授权")?,
    );
    let request_arg = strip_extended_prefix(request_file);
    let parameters = format!(
        "{ELEVATED_SAVE_ARG} {}",
        quote_windows_arg(&request_arg.to_string_lossy())
    );

    tracing::info!(
        root = %root.display(),
        relative = %relative.display(),
        bytes = contents.len(),
        "launching elevated save helper via UAC"
    );

    let file_wide: Vec<u16> = executable.as_os_str().encode_wide().chain(Some(0)).collect();
    let params_wide: Vec<u16> = parameters.encode_utf16().chain(Some(0)).collect();

    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(file_wide.as_ptr()),
        lpParameters: PCWSTR(params_wide.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };

    let _com = ComGuard::init();
    if let Err(error) = unsafe { ShellExecuteExW(&mut info) } {
        if WIN32_ERROR::from_error(&error) == Some(ERROR_CANCELLED) {
            tracing::info!(
                root = %root.display(),
                relative = %relative.display(),
                "elevated save cancelled by user in UAC prompt"
            );
            return Err(anyhow::Error::new(ElevationCancelledError));
        }
        bail!("无法启动管理员授权保存进程：{error}");
    }

    let process = HandleGuard(info.hProcess);
    if process.0.is_invalid() {
        bail!("管理员授权进程句柄无效，无法确认保存结果");
    }

    let wait_status = unsafe { WaitForSingleObject(process.0, INFINITE) };
    if wait_status != WAIT_OBJECT_0 {
        bail!("等待管理员保存进程结束失败（状态码 {}）", wait_status.0);
    }

    let mut exit_code = 0u32;
    unsafe { GetExitCodeProcess(process.0, &mut exit_code) }
        .context("无法读取管理员保存进程退出码")?;

    if let Ok(raw_result) = fs::read_to_string(&result_file) {
        if let Ok(result) = serde_json::from_str::<ElevatedSaveResult>(&raw_result) {
            if result.ok && exit_code == 0 {
                tracing::info!(
                    root = %root.display(),
                    relative = %relative.display(),
                    "elevated document save succeeded"
                );
                return Ok(());
            }
            if let Some(message) = result.error {
                bail!("{message}");
            }
        }
    }

    if exit_code == 0 {
        bail!("管理员保存进程未返回保存结果");
    }
    bail!("管理员保存失败（退出码 {exit_code}）");
}

#[cfg(windows)]
fn is_process_elevated() -> bool {
    use windows::Win32::{
        Foundation::{CloseHandle, HANDLE},
        Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation},
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    };

    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut returned = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some((&mut elevation as *mut TOKEN_ELEVATION).cast()),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut returned,
        )
        .is_ok();
        let _ = CloseHandle(token);
        ok && elevation.TokenIsElevated != 0
    }
}

#[cfg(windows)]
fn strip_extended_prefix(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(stripped) = text.strip_prefix(r"\\?\") {
        if !stripped.starts_with("UNC\\") {
            return PathBuf::from(stripped);
        }
    }
    path
}

#[cfg(windows)]
fn quote_windows_arg(value: &str) -> String {
    let mut quoted = String::with_capacity(value.len() + 2);
    quoted.push('"');
    let mut backslashes = 0usize;
    for ch in value.chars() {
        match ch {
            '\\' => backslashes += 1,
            '"' => {
                for _ in 0..backslashes * 2 + 1 {
                    quoted.push('\\');
                }
                backslashes = 0;
                quoted.push('"');
            }
            _ => {
                for _ in 0..backslashes {
                    quoted.push('\\');
                }
                backslashes = 0;
                quoted.push(ch);
            }
        }
    }
    for _ in 0..backslashes * 2 {
        quoted.push('\\');
    }
    quoted.push('"');
    quoted
}
