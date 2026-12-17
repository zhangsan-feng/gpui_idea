use super::*;
use crate::domain::git::{GitAction, GitDiffSnapshot, GitMergeAction};

impl ProjectService {
    pub(in crate::application::project) async fn git_create_core(
        &self,
        project_root: PathBuf,
        request: crate::domain::git::GitCreateRequest,
    ) -> Result<String> {
        let _guard = self.git_operations.lock().await;
        anyhow::ensure!(
            DATA_CONTEXT.require_project_root()? == project_root,
            "项目已切换，请重新打开创建窗口"
        );
        let snapshot = DATA_CONTEXT.project.git();
        let root = if snapshot.is_repository {
            snapshot.root.clone()
        } else {
            project_root
        };
        tracing::info!(root = %root.display(), "Git creation started");
        let result = INFRASTRUCTURE.git.create(root, request).await;
        if let Err(error) = &result {
            tracing::warn!(%error, "Git creation failed");
        }
        if let Err(error) = self.git_status_core().await {
            tracing::warn!(%error, "Git refresh after creation failed");
        }
        result
    }
    pub(in crate::application::project) async fn git_action_core(
        &self,
        action: GitAction,
    ) -> Result<String> {
        let _guard = self.git_operations.lock().await;
        let snapshot = DATA_CONTEXT.project.git();
        anyhow::ensure!(snapshot.is_repository, "当前项目不是 Git 仓库");
        if let GitAction::Ignore { repository, .. } | GitAction::Merge { repository, .. } = &action
        {
            anyhow::ensure!(
                &snapshot.root == repository,
                "项目已切换，请重新选择 Git 操作"
            );
        }
        if let GitAction::Merge { repository, action } = &action {
            let has_pending_edits = match action {
                GitMergeAction::Start { .. } | GitMergeAction::Abort => {
                    DATA_CONTEXT.documents.snapshots().iter().any(|document| {
                        document.path.starts_with(repository)
                            && (document.dirty() || document.saving)
                    })
                }
                GitMergeAction::Resolve(path) => DATA_CONTEXT
                    .documents
                    .snapshot(&repository.join(path))
                    .is_some_and(|document| document.dirty() || document.saving),
                GitMergeAction::Complete => false,
            };
            anyhow::ensure!(
                !has_pending_edits,
                "请先保存编辑器中的文件，等待保存完成后重试"
            );
        }
        tracing::info!(root = %snapshot.root.display(), "Git operation started");
        let result = INFRASTRUCTURE
            .git
            .operate(snapshot.root.clone(), action)
            .await;
        if let Err(error) = &result {
            tracing::warn!(%error, "Git operation failed");
        }
        // Refresh even after an error: hooks or network operations may have changed state.
        let refresh = self.git_status_core().await;
        if let Err(error) = refresh {
            tracing::warn!(%error, "Git refresh after operation failed");
        }
        result
    }

    pub(in crate::application::project) async fn git_diff_core(
        &self,
        key: String,
        path: PathBuf,
        staged: bool,
        commit: Option<String>,
    ) -> Result<()> {
        let _guard = self.git_operations.lock().await;
        let repository = DATA_CONTEXT.project.git();
        anyhow::ensure!(repository.is_repository, "当前项目不是 Git 仓库");
        let original_path = commit.as_ref().and_then(|hash| {
            DATA_CONTEXT
                .project
                .git_details(hash)
                .files
                .iter()
                .find(|file| file.path == path)
                .and_then(|file| file.original_path.clone())
        });
        let result = INFRASTRUCTURE
            .git
            .diff(repository.root.clone(), path, staged, commit, original_path)
            .await;
        let snapshot = match &result {
            Ok(text) => GitDiffSnapshot {
                key,
                lines: text.lines().map(str::to_owned).collect(),
                error: None,
            },
            Err(error) => GitDiffSnapshot {
                key,
                error: Some(format!("{error:#}")),
                ..Default::default()
            },
        };
        DATA_CONTEXT.project.set_git_diff(snapshot);
        result.map(|_| ())
    }
}
