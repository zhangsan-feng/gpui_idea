use super::{Binary, InstallContext, Installed, core};
use anyhow::Result;
use std::{
    cmp::Ordering,
    collections::HashMap,
    fs::{self, File, TryLockError},
    io::{ErrorKind, Read, Seek, Write},
    path::Path,
    sync::{Arc, LazyLock, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

type CheckedRelease = Arc<Mutex<Option<Binary>>>;
static CHECKED: LazyLock<Mutex<HashMap<String, CheckedRelease>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static CACHE_ACCESS: Mutex<()> = Mutex::new(());

// Serialize launch reservations with version removal, independently of network updates.
pub(super) fn cache_access() -> std::sync::MutexGuard<'static, ()> {
    CACHE_ACCESS
        .lock()
        .unwrap_or_else(|error| error.into_inner())
}

pub(super) fn slot(key: &str) -> CheckedRelease {
    CHECKED
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .entry(key.to_owned())
        .or_insert_with(|| Arc::new(Mutex::new(None)))
        .clone()
}

fn existing(key: &str, compatible: &impl Fn(&Path) -> bool) -> Option<Binary> {
    let mut directories = fs::read_dir(core::root())
        .ok()?
        .filter_map(Result::ok)
        .filter(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            name == key || name.starts_with(&format!("{key}--"))
        })
        .filter_map(|entry| {
            let binary = core::cached(&entry.path())?;
            let name = entry.file_name().to_string_lossy().into_owned();
            Some((name, binary))
        })
        .collect::<Vec<_>>();
    directories.sort_by(|(name_a, binary_a), (name_b, binary_b)| {
        compare_release(&binary_b.version, &binary_a.version)
            .then_with(|| compare_release(name_b, name_a))
            .then_with(|| name_b.cmp(name_a))
    });
    directories
        .into_iter()
        .map(|(_, binary)| binary)
        .find(|binary| compatible(&binary.directory))
}

pub(super) fn compare_release(a: &str, b: &str) -> Ordering {
    if let (Ok(a), Ok(b)) = (
        node_semver::Version::parse(a.trim_start_matches('v')),
        node_semver::Version::parse(b.trim_start_matches('v')),
    ) {
        return a.cmp(&b);
    }
    // Date releases and compound TypeScript versions also need numeric ordering.
    let numbers = |value: &str| {
        value
            .split(|c: char| !c.is_ascii_digit())
            .filter(|part| !part.is_empty())
            .filter_map(|part| part.parse::<u64>().ok())
            .collect::<Vec<_>>()
    };
    numbers(a).cmp(&numbers(b))
}

fn local(
    key: &str,
    context: &InstallContext,
    compatible: &impl Fn(&Path) -> bool,
) -> Result<Option<Binary>> {
    let _cache = cache_access();
    if let Some(directory) = super::management::pin(key)? {
        let binary = super::management::selected(key, &directory)?;
        context.target(binary.directory.clone());
        context.selection(format!("使用固定版本 {}", binary.version))?;
        return Ok(Some(binary));
    }
    let binary = existing(key, compatible);
    if let Some(binary) = &binary {
        context.target(binary.directory.clone());
        if let Some(note) = &binary.selection {
            context.selection(note.clone())?;
        }
        tracing::info!(
            key,
            version = binary.version,
            "Using installed LSP release for startup"
        );
    }
    Ok(binary)
}

// Versioned directories keep a running server usable while a new release installs.
// A failed check/download never replaces the previous complete installation.
pub(in crate::infrastructure::language_server) fn ensure(
    key: &str,
    label: &str,
    context: &InstallContext,
    compatible: impl Fn(&Path) -> bool,
    resolve: impl FnOnce() -> Result<String>,
    prepare: impl FnOnce(&Path, &str) -> Result<Installed>,
) -> Result<Binary> {
    context.check()?;
    if context.prefer_installed
        && !context.force_update
        && let Some(binary) = local(key, context, &compatible)?
    {
        return Ok(binary);
    }
    let slot = slot(key);
    let mut checked = slot.lock().unwrap_or_else(|error| error.into_inner());
    context.check()?;
    if !context.force_update {
        if let Some(directory) = super::management::pin(key)? {
            let binary = super::management::selected(key, &directory)?;
            context.target(core::root().join(directory));
            context.selection(format!("使用固定版本 {}", binary.version))?;
            return Ok(binary);
        }
    }
    if let Some(binary) = checked.as_ref().filter(|_| !context.force_update) {
        if binary.path.is_file() && compatible(&binary.directory) {
            if let Some(note) = &binary.selection {
                context.selection(note.clone())?;
            }
            context.target(binary.directory.clone());
            return Ok(binary.clone());
        }
    }
    if let Err(error) = super::network::require_online() {
        tracing::info!(label, "Offline; skipping LSP release check and download");
        if !context.force_update {
            if let Some(binary) = existing(key, &compatible) {
                context.target(binary.directory.clone());
                context.selection(format!(
                    "当前离线，已跳过下载，使用本地 {label} {}",
                    binary.version
                ))?;
                // Do not mark the release checked: a later online start may update it.
                return Ok(binary);
            }
        }
        return Err(error.context(format!("{label} 安装或更新已跳过")));
    }
    context.progress(format!("正在检查 {label} 更新…"))?;
    let result = (|| {
        let version = resolve()?;
        anyhow::ensure!(
            !version.is_empty()
                && version
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c)),
            "无效服务器版本：{version}"
        );
        tracing::info!(label, %version, "LSP latest release resolved");
        core::install(&format!("{key}--{version}"), label, context, |stage| {
            prepare(stage, &version)
        })
    })();
    match result {
        Ok(binary) => {
            if let Some(note) = binary
                .selection
                .as_ref()
                .filter(|_| context.selected_version().is_none())
            {
                context.selection(note.clone())?;
            }
            if context.requested_release.is_none() {
                *checked = Some(binary.clone());
            }
            Ok(binary)
        }
        Err(error) => {
            context.check()?;
            if context.force_update {
                return Err(error);
            }
            if let Some(binary) = existing(key, &compatible) {
                if let Some(note) = &binary.selection {
                    context.selection(note.clone())?;
                }
                tracing::warn!(label, error = %format!("{error:#}"), version = binary.version, "LSP update failed; using cached release");
                context.progress(format!(
                    "{label} 更新失败，继续使用已安装版本 {}",
                    binary.version
                ))?;
                context.target(binary.directory.clone());
                *checked = Some(binary.clone());
                Ok(binary)
            } else {
                Err(error)
            }
        }
    }
}

fn begin_refresh(interval_days: u16) -> Result<Option<File>> {
    let path = core::root().join("auto-update.checked");
    let mut state = match File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)
    {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    match state.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => return Ok(None),
        Err(error) => return Err(error.into()),
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    let mut previous = [0; 8];
    match state.read_exact(&mut previous) {
        Ok(()) => {
            let previous = u64::from_le_bytes(previous);
            if now
                .checked_sub(previous)
                .is_some_and(|elapsed| elapsed < u64::from(interval_days) * 86_400)
            {
                return Ok(None);
            }
        }
        Err(error) if error.kind() == ErrorKind::UnexpectedEof => {}
        Err(error) => return Err(error.into()),
    }
    if !super::network::is_online() {
        tracing::info!("Offline; skipping background LSP updates");
        return Ok(None);
    }
    // Persist the attempt before contacting release servers, even if this workspace exits early.
    state.rewind()?;
    state.write_all(&now.to_le_bytes())?;
    state.sync_data()?;
    Ok(Some(state))
}

pub(in crate::infrastructure::language_server) fn refresh(
    root: std::path::PathBuf,
    inventory: tokio::sync::watch::Sender<Vec<crate::domain::language_server::LanguageServerInfo>>,
    stopping: std::sync::Arc<std::sync::atomic::AtomicBool>,
    interval_days: u16,
) -> Result<()> {
    if stopping.load(std::sync::atomic::Ordering::Acquire) {
        return Ok(());
    }
    let Some(_update_lock) = begin_refresh(interval_days)? else {
        return Ok(());
    };
    // Background maintenance publishes inventory details without overwriting a
    // running session's Ready/Indexing/Warming status.
    let status = crate::infrastructure::language_server::status::StatusRegistry::new().session();
    for language in super::super::languages::managed() {
        let key = language.key;
        let family = language.family;
        if stopping.load(std::sync::atomic::Ordering::Acquire) {
            break;
        }
        if !super::network::is_online() {
            tracing::info!("Offline; skipping background LSP updates");
            break;
        }
        if existing(key, &|_| true).is_none() {
            continue;
        }
        let mut registration =
            super::super::inventory::Registration::new(inventory.clone(), &root, family, None);
        let context = InstallContext::new(
            status.clone(),
            stopping.clone(),
            inventory.clone(),
            registration.id,
        );
        let result = (language.install)(&context);
        if let Err(error) = result {
            tracing::warn!(key, error = %format!("{error:#}"), "Startup LSP update failed");
            registration.failed(&error);
        }
    }
    Ok(())
}
