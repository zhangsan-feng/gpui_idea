use super::{
    core::{output, run},
    operations::file_argument,
};
use crate::domain::git::GitMergeAction;
use anyhow::{Context as _, Result, bail, ensure};
use std::path::Path;

pub(super) async fn in_progress(root: &Path) -> Result<bool> {
    let path = run(root, &["rev-parse", "--git-path", "MERGE_HEAD"]).await?;
    let path = std::str::from_utf8(&path)?.trim_end_matches(['\r', '\n']);
    tokio::fs::try_exists(root.join(path))
        .await
        .context("无法读取 Git 合并状态")
}

pub(super) async fn operate(root: &Path, action: GitMergeAction) -> Result<String> {
    if !matches!(action, GitMergeAction::Start { .. }) {
        ensure!(in_progress(root).await?, "当前没有正在进行的合并");
    }
    match action {
        GitMergeAction::Start { source, target } => start(root, &source, &target).await,
        GitMergeAction::Resolve(path) => {
            let file = file_argument(&path)?;
            let unmerged = run(
                root,
                &[
                    "--literal-pathspecs",
                    "ls-files",
                    "--unmerged",
                    "-z",
                    "--",
                    file,
                ],
            )
            .await?;
            ensure!(!unmerged.is_empty(), "该文件没有待解决的合并冲突");
            run(root, &["--literal-pathspecs", "add", "-A", "--", file]).await?;
            Ok(format!("已标记 {file} 的冲突为已解决"))
        }
        GitMergeAction::Complete => {
            ensure!(
                run(root, &["ls-files", "--unmerged", "-z"])
                    .await?
                    .is_empty(),
                "还有冲突文件，请解决并标记后再完成合并"
            );
            let result = run(root, &["commit", "--no-edit"]).await?;
            Ok(format!(
                "合并已完成\n{}",
                String::from_utf8_lossy(&result).trim()
            ))
        }
        GitMergeAction::Abort => {
            run(root, &["merge", "--abort"]).await?;
            Ok("已中止合并".into())
        }
    }
}

async fn start(root: &Path, source: &str, target: &str) -> Result<String> {
    let branch = run(root, &["branch", "--show-current"]).await?;
    ensure!(
        !target.is_empty() && String::from_utf8_lossy(&branch).trim_end() == target,
        "当前分支已变化，请重新选择要合并的分支"
    );
    ensure!(source != target, "不能将分支合并到自身");
    ensure!(!in_progress(root).await?, "请先完成或中止正在进行的合并");
    let reference = format!("refs/heads/{source}");
    run(root, &["show-ref", "--verify", &reference]).await?;
    ensure!(
        run(
            root,
            &[
                "status",
                "--porcelain=v1",
                "--untracked-files=no",
                "--ignore-submodules=none"
            ]
        )
        .await?
        .is_empty(),
        "请先处理已跟踪文件的改动，再合并分支"
    );
    let result = output(
        root,
        &[
            "merge",
            "--ff",
            "--commit",
            "--no-edit",
            "--no-autostash",
            "--no-overwrite-ignore",
            "--",
            &reference,
        ],
    )
    .await?;
    let message = String::from_utf8_lossy(&result.stdout);
    if result.status.success() {
        return Ok(format!("已将 {source} 合并到 {target}\n{}", message.trim()));
    }
    let error = String::from_utf8_lossy(&result.stderr);
    let details = format!("{}\n{}", message.trim(), error.trim());
    if in_progress(root).await? {
        bail!(
            "合并尚未完成，请在 Git 面板处理后继续或中止合并。\n{}",
            details.trim()
        );
    }
    bail!("合并失败：{}", details.trim());
}
