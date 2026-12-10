use anyhow::{Context, Result, bail};
use std::{
    collections::HashSet,
    fs::{self, File, TryLockError},
    path::{Path, PathBuf},
    process::Command,
};
pub(super) fn directory_exists(path: &Path) -> bool {
    path.is_absolute() && matches!(std::fs::metadata(path), Ok(metadata) if metadata.is_dir())
}
pub(super) fn missing_directories(paths: Vec<PathBuf>) -> HashSet<String> {
    paths
        .into_iter()
        .filter(|path| !directory_exists(path))
        .map(|path| crate::domain::history::project_identity(&path))
        .collect()
}
pub(super) fn validate(path: &Path) -> Result<PathBuf> {
    if !path.is_absolute() {
        bail!("请选择项目的完整目录路径");
    }
    let path = path.canonicalize().context("项目目录不存在或无法访问")?;
    if !path.is_dir() {
        bail!("项目必须是目录");
    }
    Ok(path)
}
pub(super) fn launch(path: &Path) -> Result<()> {
    let path = validate(path)?;
    // The child acquires the lifetime lock before initializing its workspace.
    // Release the preflight lock first so it cannot block its own child.
    drop(try_workspace_lock(&path)?.context("项目已在其他工作区打开")?);
    let executable = std::env::current_exe().context("无法定位应用程序")?;
    let mut command = Command::new(executable);
    command.arg("--project").arg(&path).current_dir(&path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        command.creation_flags(0x08000000);
    }
    let process = command.spawn().context("无法打开新的项目工作区")?;
    tracing::info!(path = %path.display(), pid = process.id(), "project workspace process launched");
    Ok(())
}

pub(in crate::infrastructure) fn try_workspace_lock(root: &Path) -> Result<Option<File>> {
    let directory = workspace_locks_directory();
    fs::create_dir_all(&directory)
        .with_context(|| format!("无法创建项目锁目录 {}", directory.display()))?;
    let key = crate::infrastructure::paths::project_key(root);
    let file = File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(directory.join(format!("{key}.lock")))
        .context("无法打开项目锁文件")?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(error) => Err(error).context("无法锁定项目"),
    }
}

fn workspace_locks_directory() -> PathBuf {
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
        .join("workspace-locks")
}
