use crate::{
    data_context::DATA_CONTEXT,
    event_bus::{EVENT_BUS, lsp_event::LspUpdateEvent},
    infrastructure::INFRASTRUCTURE,
};
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::sync::mpsc;

static STARTED: AtomicBool = AtomicBool::new(false);

async fn handle_open_document(
    snapshot: std::sync::Arc<crate::domain::document::DocumentDataContextSnapshot>,
) {
    if !DATA_CONTEXT.has_project() || !snapshot.path.starts_with(DATA_CONTEXT.project_root()) {
        return;
    }
    let Some(language) = crate::domain::language_server::language_for_path(&snapshot.path) else {
        return;
    };
    tracing::debug!(path = %snapshot.path.display(), language, "LSP event: OpenDocument");
    // Warmup (especially Rust semanticTokens) can wait for indexing; run off the
    // ordered queue after preceding close/delete events have already completed.
    tokio::spawn(async move {
        let path = snapshot.path.clone();
        let text = match tokio::task::spawn_blocking(move || snapshot.text.to_string()).await {
            Ok(text) => text,
            Err(error) => {
                tracing::warn!(%error, "Preparing LSP document warmup failed");
                return;
            }
        };
        if let Err(error) = INFRASTRUCTURE
            .language_servers
            .warm_document(
                DATA_CONTEXT.project_root().to_owned(),
                path.clone(),
                text,
                language,
            )
            .await
        {
            tracing::warn!(path = %path.display(), %error, "LSP document warmup failed");
        }
    });
}

async fn handle_change_document(path: std::path::PathBuf, text: ropey::Rope) {
    if !DATA_CONTEXT.has_project() || !path.starts_with(DATA_CONTEXT.project_root()) {
        return;
    }
    let Some(language) = crate::domain::language_server::language_for_path(&path) else {
        return;
    };
    tracing::debug!(path = %path.display(), language, "LSP event: ChangeDocument");
    let source = match tokio::task::spawn_blocking(move || text.to_string()).await {
        Ok(source) => source,
        Err(error) => {
            tracing::warn!(%error, "Preparing LSP document sync failed");
            return;
        }
    };
    if let Err(error) = INFRASTRUCTURE
        .language_servers
        .sync_document(
            DATA_CONTEXT.project_root().to_owned(),
            path.clone(),
            source,
            language,
        )
        .await
    {
        tracing::debug!(path = %path.display(), %error, "LSP document sync skipped");
    }
}

async fn handle_save_document(
    snapshot: std::sync::Arc<crate::domain::document::DocumentDataContextSnapshot>,
) {
    if !DATA_CONTEXT.has_project() || !snapshot.path.starts_with(DATA_CONTEXT.project_root()) {
        return;
    }
    let Some(language) = crate::domain::language_server::language_for_path(&snapshot.path) else {
        return;
    };
    tracing::debug!(path = %snapshot.path.display(), language, "LSP event: SaveDocument");
    let path = snapshot.path.clone();
    let text = match tokio::task::spawn_blocking(move || snapshot.text.to_string()).await {
        Ok(text) => text,
        Err(error) => {
            tracing::warn!(%error, "Preparing LSP didSave notification failed");
            return;
        }
    };
    if let Err(error) = INFRASTRUCTURE
        .language_servers
        .did_save_document(
            DATA_CONTEXT.project_root().to_owned(),
            path.clone(),
            text,
            language,
        )
        .await
    {
        tracing::debug!(path = %path.display(), %error, "LSP didSave notification skipped");
    }
}

async fn handle_close_document(path: std::path::PathBuf) {
    if !DATA_CONTEXT.has_project() || !path.starts_with(DATA_CONTEXT.project_root()) {
        return;
    }
    tracing::debug!(path = %path.display(), "LSP event: CloseDocument");
    DATA_CONTEXT.language_servers.clear_path_diagnostics(&path);
    if let Err(error) = INFRASTRUCTURE
        .language_servers
        .close_document(DATA_CONTEXT.project_root().to_owned(), path.clone())
        .await
    {
        tracing::debug!(path = %path.display(), %error, "LSP didClose notification skipped");
    }
}

async fn handle_files_changed(root: std::path::PathBuf, changes: crate::event_bus::FileChanges) {
    tracing::debug!(
        root = %root.display(),
        paths = changes.paths.len(),
        tree_paths = changes.tree_paths.len(),
        rescan = changes.rescan,
        "LSP event: FilesChanged"
    );
    let deleted = INFRASTRUCTURE
        .language_servers
        .files_changed(&root, &changes)
        .await;
    for path in deleted {
        DATA_CONTEXT.language_servers.clear_path_diagnostics(&path);
    }
}

async fn consume_updates(mut receiver: mpsc::UnboundedReceiver<LspUpdateEvent>) {
    let mut buffered: Option<LspUpdateEvent> = None;
    loop {
        let next = match buffered.take() {
            Some(event) => Some(event),
            None => receiver.recv().await,
        };
        let Some(event) = next else {
            break;
        };
        match event {
            LspUpdateEvent::OpenDocument { snapshot } => handle_open_document(snapshot).await,
            LspUpdateEvent::ChangeDocument { path, mut text } => {
                // Coalesce consecutive edits for the same file while preserving strict order.
                while let Ok(peek) = receiver.try_recv() {
                    match peek {
                        LspUpdateEvent::ChangeDocument {
                            path: next_path,
                            text: next_text,
                        } if next_path == path => {
                            text = next_text;
                        }
                        other => {
                            buffered = Some(other);
                            break;
                        }
                    }
                }
                handle_change_document(path, text).await;
            }
            LspUpdateEvent::SaveDocument { snapshot } => handle_save_document(snapshot).await,
            LspUpdateEvent::CloseDocument { path } => handle_close_document(path).await,
            LspUpdateEvent::FilesChanged { root, changes } => {
                handle_files_changed(root, changes).await;
            }
        }
    }
}

pub(super) async fn start() -> anyhow::Result<()> {
    if !DATA_CONTEXT.has_project() {
        return Ok(());
    }
    if STARTED.swap(true, Ordering::AcqRel) {
        return Ok(());
    }
    let mut status = INFRASTRUCTURE.language_servers.subscribe_status();
    let mut inventory = INFRASTRUCTURE.language_servers.subscribe_inventory();
    if let Some(updates) = EVENT_BUS.lsp_event.subscribe() {
        tokio::spawn(consume_updates(updates));
    }
    if let Some(mut diagnostics) = INFRASTRUCTURE.language_servers.take_diagnostics_receiver() {
        tokio::spawn(async move {
            while let Some(update) = diagnostics.recv().await {
                match update {
                    crate::domain::language_server::DiagnosticUpdate::Publish {
                        server_id,
                        path,
                        diagnostics,
                    } => {
                        DATA_CONTEXT
                            .language_servers
                            .publish_diagnostics(server_id, &path, diagnostics);
                    }
                    crate::domain::language_server::DiagnosticUpdate::ClearServer(server_id) => {
                        DATA_CONTEXT
                            .language_servers
                            .clear_server_diagnostics(server_id);
                    }
                }
            }
        });
    }
    tokio::spawn(async move {
        loop {
            DATA_CONTEXT
                .language_servers
                .publish_servers(inventory.borrow_and_update().clone());
            crate::application::APPLICATION
                .project
                .schedule_file_run_refresh();
            if inventory.changed().await.is_err() {
                break;
            }
        }
    });
    tokio::spawn(async move {
        loop {
            let current = status.borrow_and_update().clone();
            DATA_CONTEXT.language_servers.publish_status(current);
            if status.changed().await.is_err() {
                break;
            }
        }
    });
    tracing::info!(root = %DATA_CONTEXT.project_root().display(), "Prestarting workspace language server");
    let update_interval_days = DATA_CONTEXT
        .settings
        .snapshot()
        .general
        .lsp_update_interval_days;
    INFRASTRUCTURE
        .language_servers
        .start_workspace(DATA_CONTEXT.project_root().to_owned(), update_interval_days)
        .await
}
