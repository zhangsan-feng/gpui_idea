use super::{LanguageServers, SessionSlot, core, languages};
use anyhow::{Context as _, Result};
use lsp_types::{CompletionItem, CompletionResponse, Position};
use std::{
    path::PathBuf,
    sync::{Arc, Weak, atomic::Ordering},
    time::Duration,
};
use tokio::sync::watch;

#[derive(Clone)]
pub(crate) struct CompletionResolver {
    slot: Weak<SessionSlot>,
    generation: u64,
    server_id: u64,
}

impl CompletionResolver {
    pub(crate) async fn resolve(
        self,
        item: CompletionItem,
        mut cancelled: watch::Receiver<bool>,
    ) -> Result<CompletionItem> {
        let slot = self.slot.upgrade().context("语言服务会话已关闭")?;
        let mut changes = slot.generation.subscribe();
        anyhow::ensure!(
            *changes.borrow() == self.generation && !*cancelled.borrow(),
            "补全已过期"
        );
        let mut session = tokio::select! {
            session = slot.session.lock() => session,
            _ = cancelled.changed() => anyhow::bail!("补全已取消"),
            _ = changes.changed() => anyhow::bail!("补全已过期"),
        };
        anyhow::ensure!(
            *changes.borrow() == self.generation && !*cancelled.borrow(),
            "补全已过期"
        );
        let session = session
            .as_mut()
            .filter(|session| session.completion_resolver_id() == Some(self.server_id))
            .context("补全所属的语言服务会话已关闭")?;
        let result = tokio::select! {
            result = tokio::time::timeout(Duration::from_secs(5), session.resolve_completion(item)) => result.ok(),
            _ = cancelled.changed() => None,
            _ = changes.changed() => None,
        };
        match result {
            Some(result) => result,
            None => {
                session.cancel_current_request().await;
                anyhow::bail!("补全已取消、过期或等待超时");
            }
        }
    }
}

impl LanguageServers {
    pub(crate) fn should_auto_trigger_completion(
        &self,
        language: &'static str,
        line_before: &str,
    ) -> bool {
        crate::domain::language_server::family(language)
            .is_some_and(|family| languages::should_auto_trigger_completion(family, line_before))
    }

    pub(crate) async fn completions(
        &self,
        root: PathBuf,
        path: PathBuf,
        text: String,
        position: Position,
        language: &'static str,
        overlays: Vec<(PathBuf, String)>,
        mut cancelled: watch::Receiver<bool>,
    ) -> Result<(CompletionResponse, Option<CompletionResolver>)> {
        anyhow::ensure!(
            !*cancelled.borrow() && !cancelled.has_changed().is_err(),
            "补全已取消"
        );
        let family = Self::document_family(&path, language)?;
        if family == "go"
            && let Some(items) = languages::json_tag_completions(&text, position)
        {
            anyhow::ensure!(
                !*cancelled.borrow() && cancelled.has_changed().is_ok(),
                "补全已取消"
            );
            tracing::debug!(count = items.len(), "Go JSON tag completions collected");
            return Ok((CompletionResponse::Array(items), None));
        }
        let cell = self.session_slot(root.clone(), family, true).await?;
        // Yield outstanding warmup/requests before synchronizing this snapshot.
        anyhow::ensure!(
            !*cancelled.borrow() && cancelled.has_changed().is_ok(),
            "补全已取消"
        );
        let mut changes = cell.generation.subscribe();
        let mut generation = 0;
        cell.generation.send_modify(|value| {
            *value = value.wrapping_add(1);
            generation = *value;
        });
        anyhow::ensure!(
            *changes.borrow_and_update() == generation,
            "补全已被较新的请求取消"
        );
        let mut session = tokio::select! {
            session = cell.session.lock() => session,
            _ = cancelled.changed() => anyhow::bail!("补全已取消"),
            _ = changes.changed() => anyhow::bail!("补全已被较新的请求取消"),
        };
        anyhow::ensure!(
            !self.stopping.load(Ordering::Acquire)
                && *changes.borrow() == generation
                && !*cancelled.borrow()
                && cancelled.has_changed().is_ok(),
            "补全已取消"
        );
        if session.as_mut().is_some_and(|session| !session.alive()) {
            if let Some(mut dead) = session.take() {
                dead.stop().await;
            }
        }
        if session.is_none() {
            *session = Some(self.start_slot(family, &cell).await?);
        }
        anyhow::ensure!(
            !self.stopping.load(Ordering::Acquire)
                && *changes.borrow() == generation
                && !*cancelled.borrow()
                && cancelled.has_changed().is_ok(),
            "补全已取消"
        );
        let supplement_source = languages::has_completion_supplement(family).then(|| text.clone());
        let operation = session.as_mut().context("语言服务会话不可用")?.completions(
            path,
            text,
            position,
            language,
            overlays
                .into_iter()
                .filter(|(path, _)| family == "rust" || path.starts_with(&root))
                .collect(),
        );
        let result = tokio::select! {
            result = tokio::time::timeout(Duration::from_secs(60), operation) => Some(result),
            _ = cancelled.changed() => None,
            _ = changes.changed() => None,
        };
        let mut result = match result {
            Some(Ok(result)) => result,
            interrupted => {
                if let Some(session) = session.as_mut() {
                    session.cancel_current_request().await;
                }
                anyhow::bail!(if interrupted.is_none() {
                    "补全已取消"
                } else {
                    "补全等待超时"
                });
            }
        };
        if result
            .as_ref()
            .is_err_and(|error| error.is::<core::SessionFault>())
        {
            if let Some(mut failed) = session.take() {
                failed.stop().await;
            }
        }
        if let (Ok(response), Some(source)) = (result.as_mut(), supplement_source.as_deref()) {
            languages::supplement_completions(family, source, position, language, response);
        }
        let resolver = session
            .as_ref()
            .and_then(core::Session::completion_resolver_id)
            .map(|server_id| CompletionResolver {
                slot: Arc::downgrade(&cell),
                generation,
                server_id,
            });
        result.map(|response| (response, resolver))
    }
}
