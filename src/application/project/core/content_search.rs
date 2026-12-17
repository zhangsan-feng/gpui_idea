use super::super::ProjectService;
use crate::{
    application::APPLICATION,
    data_context::DATA_CONTEXT,
    domain::project::{ContentReplace, ContentReplaceOutcome, ContentSearchDataContextSnapshot},
    event_bus::FileChanges,
    infrastructure::INFRASTRUCTURE,
};
use anyhow::{Result, bail, ensure};

impl ProjectService {
    pub(in crate::application::project) async fn replace_content_core(
        &self,
        edit: ContentReplace,
    ) -> Result<ContentReplaceOutcome> {
        let root = DATA_CONTEXT.require_project_root()?.to_owned();
        ensure!(
            !edit.query.is_empty() && edit.query.len() <= 1024,
            "请输入有效的搜索内容"
        );
        ensure!(edit.query != edit.replacement, "替换内容与搜索内容相同");
        ensure!(
            !edit.replacement.contains(['\0', '\r', '\n']),
            "替换内容必须是单行文本"
        );
        let _operation = self.file_operations.lock().await;
        let refresh = APPLICATION.file_watch.lock_refresh().await;
        let outcome = INFRASTRUCTURE
            .filesystem
            .replace_content(root.clone(), edit, |path| {
                DATA_CONTEXT
                    .documents
                    .snapshot(path)
                    .is_none_or(|doc| !doc.dirty() && !doc.saving)
            })
            .await?;
        drop(refresh);
        if !outcome.changed_paths.is_empty() {
            APPLICATION
                .file_watch
                .refresh_data_context(&FileChanges {
                    paths: outcome
                        .changed_paths
                        .iter()
                        .map(|path| root.join(path))
                        .collect(),
                    ..Default::default()
                })
                .await;
        }
        Ok(outcome)
    }

    pub(in crate::application::project) async fn search_content_core(
        &self,
        query: String,
        request: u64,
        mut cancel: tokio::sync::watch::Receiver<()>,
    ) -> Result<Option<ContentSearchDataContextSnapshot>> {
        let started = std::time::Instant::now();
        tracing::debug!(request, query_len = query.len(), "content search started");
        if query.len() > 1024 {
            bail!("搜索文字过长");
        }
        let _permit = tokio::select! {
            biased;
            _ = cancel.changed() => {
                tracing::debug!(request, "content search cancelled before scanning");
                return Ok(None);
            }
            permit = self.reads.acquire() => permit?,
        };
        let result = INFRASTRUCTURE
            .filesystem
            .search_content(
                DATA_CONTEXT.project_root().to_owned(),
                query,
                cancel.clone(),
            )
            .await;
        if cancel.has_changed().is_err() {
            tracing::debug!(
                request,
                elapsed_ms = started.elapsed().as_millis(),
                "content search cancelled"
            );
            return Ok(None);
        }
        match result {
            Ok(Some(mut snapshot)) => {
                snapshot.request = request;
                tracing::debug!(
                    request,
                    matches = snapshot.matches.len(),
                    truncated = snapshot.truncated,
                    elapsed_ms = started.elapsed().as_millis(),
                    "content search completed"
                );
                DATA_CONTEXT.project.set_content_search(snapshot.clone());
                Ok(Some(snapshot))
            }
            Ok(None) => Ok(None),
            Err(error) => {
                DATA_CONTEXT
                    .project
                    .set_content_search(ContentSearchDataContextSnapshot {
                        request,
                        error: Some(format!("{error:#}")),
                        ..Default::default()
                    });
                Err(error)
            }
        }
    }
}
