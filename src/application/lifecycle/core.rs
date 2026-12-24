use crate::{
    application::APPLICATION,
    data_context::{DATA_CONTEXT, WorkspaceStartup},
    domain::history::OpenKind,
    infrastructure::INFRASTRUCTURE,
};
use anyhow::{Context as _, Result};

pub enum StartupAction {
    OpenWindow(Option<std::fs::File>),
    Exit,
}

pub(super) fn initialize() -> Result<()> {
    INFRASTRUCTURE.initialize()?;
    std::sync::LazyLock::force(&DATA_CONTEXT);
    std::sync::LazyLock::force(&APPLICATION);
    Ok(())
}

pub(super) async fn prepare_startup() -> Result<StartupAction> {
    APPLICATION.settings.load().await?;
    let mut arguments = std::env::args_os().skip(1).collect::<Vec<_>>().into_iter();
    let mut requested = None;
    let mut requested_file = None;
    while let Some(argument) = arguments.next() {
        if argument == "--project" {
            let path =
                std::path::PathBuf::from(arguments.next().context("--project 缺少项目目录")?);
            requested = Some(INFRASTRUCTURE.projects.validate(path).await?);
        } else if argument == "--file" {
            let path = std::path::PathBuf::from(arguments.next().context("--file 缺少文件路径")?);
            let path = INFRASTRUCTURE
                .history
                .validate_target(OpenKind::File, path)
                .await?;
            requested_file = Some(path);
        }
    }
    if let Some(path) = requested_file {
        match INFRASTRUCTURE
            .window_ipc
            .forward_single_file_or_listen(path.clone())
            .await
        {
            Ok(true) => {
                tracing::info!(file = %path.display(), "single file forwarded to existing main window");
                return Ok(StartupAction::Exit);
            }
            Ok(false) => {}
            Err(error) => {
                tracing::warn!(error = %format!("{error:#}"), "window IPC unavailable; opening standalone file window");
            }
        }
        let notice = match APPLICATION.history.load().await {
            Ok(()) => None,
            Err(error) => {
                tracing::error!(error = %format!("{error:#}"), "standalone file project history load failed");
                Some(format!("无法读取最近项目：{error:#}"))
            }
        };
        tracing::info!(file = %path.display(), "standalone file workspace initialized; project services not started");
        DATA_CONTEXT.set_startup(WorkspaceStartup {
            project_root: std::path::PathBuf::new(),
            session: None,
            notice,
            initial_file: Some(path),
        })?;
        return Ok(StartupAction::OpenWindow(None));
    }
    let restored = if let Some(root) = &requested {
        APPLICATION.history.restore_project(root.clone()).await
    } else {
        APPLICATION.history.restore_session().await
    };
    let (mut session, mut notice) = match restored {
        Ok(session) => (session, None),
        Err(error) => {
            tracing::error!(error = %error, "workspace session restore failed; opening empty workspace");
            (None, Some(format!("无法恢复上次工作区：{error:#}")))
        }
    };
    let explicitly_requested = requested.is_some();
    let mut root = session
        .as_ref()
        .map(|session| session.project_root.clone())
        .or(requested)
        .unwrap_or_default();
    let workspace_lock = if root.as_os_str().is_empty() {
        None
    } else {
        match INFRASTRUCTURE
            .projects
            .try_workspace_lock(root.clone())
            .await
        {
            Ok(Some(lock)) => Some(lock),
            result => {
                let error = result
                    .err()
                    .unwrap_or_else(|| anyhow::anyhow!("项目已在其他工作区打开"));
                tracing::warn!(path = %root.display(), error = %format!("{error:#}"), "project workspace lock unavailable");
                if explicitly_requested {
                    return Err(error);
                }
                root.clear();
                session = None;
                notice = Some(format!("无法恢复上次工作区：{error:#}"));
                None
            }
        }
    };
    let initial_file = if root.as_os_str().is_empty() {
        None
    } else {
        INFRASTRUCTURE
            .filesystem
            .list_directory(root.clone(), std::path::PathBuf::new())
            .await
            .ok()
            .and_then(|entries| {
                entries.into_iter().find(|entry| {
                    !entry.is_directory
                        && !entry.is_link
                        && matches!(entry.name.as_str(), "Cargo.toml" | "README.md")
                })
            })
            .map(|entry| entry.relative_path)
    };
    DATA_CONTEXT.set_startup(WorkspaceStartup {
        project_root: root.clone(),
        session,
        notice,
        initial_file,
    })?;
    if !DATA_CONTEXT.has_project() {
        tracing::info!("empty workspace initialized; project services not started");
        if let Err(error) = INFRASTRUCTURE.window_ipc.start(None).await {
            tracing::warn!(error = %format!("{error:#}"), "window IPC startup failed");
        }
        return Ok(StartupAction::OpenWindow(None));
    }
    if let Err(error) = APPLICATION.project.initialize_run_configuration().await {
        tracing::warn!(error = %format!("{error:#}"), "initial project run configuration unavailable");
    }
    if let Err(error) = APPLICATION
        .history
        .record_opened(OpenKind::Project, root.clone())
        .await
    {
        tracing::warn!(error = %error, "project opened but history could not be persisted");
    }
    tracing::info!(root = %root.display(), "shared workspace state initialized");
    APPLICATION.file_watch.start().await?;
    if let Err(error) = INFRASTRUCTURE.window_ipc.start(Some(root)).await {
        tracing::warn!(error = %format!("{error:#}"), "window IPC startup failed");
    }
    Ok(StartupAction::OpenWindow(workspace_lock))
}
