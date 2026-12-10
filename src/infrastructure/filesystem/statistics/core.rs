use super::super::directory_filter::DirectoryFilter;
use super::{DirectoryScan, ScanResult, ScanTask, StatisticsGroup, measure};
use crate::domain::statistics::{
    DirectoryStatistics, ExtensionStatistics, StatisticsDataContextSnapshot,
};
use anyhow::{Context, Result};
use std::sync::Arc;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::Instant,
};
use tokio::task::JoinSet;

pub(super) async fn scan(
    root: PathBuf,
    filter: Arc<DirectoryFilter>,
) -> Result<StatisticsDataContextSnapshot> {
    let started = Instant::now();
    let root = tokio::task::spawn_blocking(move || root.canonicalize())
        .await
        .context("统计目录解析任务失败")?
        .context("无法读取项目目录")?;
    let concurrency = std::thread::available_parallelism()
        .map(|count| count.get().saturating_mul(2))
        .unwrap_or(4)
        .clamp(4, 32);
    tracing::debug!(path = %root.display(), concurrency, "project statistics scan started");
    let mut pending = vec![ScanTask::Directory(root.clone())];
    let mut running = JoinSet::new();
    let mut project = StatisticsGroup::default();
    let mut groups = BTreeMap::<PathBuf, StatisticsGroup>::new();
    let mut snapshot = StatisticsDataContextSnapshot::default();
    let mut directories = 0_u64;

    loop {
        // Bound both active tasks and open files; collect each result immediately.
        while running.len() < concurrency {
            let Some(task) = pending.pop() else {
                break;
            };
            let filter = filter.clone();
            running.spawn(async move {
                // Native filesystem calls and text decoding must not block Tokio workers.
                tokio::task::spawn_blocking(move || execute(task, &filter)).await
            });
        }
        let Some(result) = running.join_next().await else {
            break;
        };
        match result
            .context("统计扫描协程失败")?
            .context("统计文件读取任务失败")?
        {
            ScanResult::Directory(result) => {
                directories += 1;
                if let Some(directory) = top_level_directory(&root, &result.path) {
                    groups.entry(directory).or_default();
                }
                pending.extend(result.tasks);
                snapshot.skipped_files += result.skipped;
            }
            ScanResult::File {
                directory,
                binary,
                extension,
                bytes,
                lines,
                code,
            } => {
                if let Some(top_level) = top_level_directory(&root, &directory) {
                    groups.entry(top_level).or_default().record(
                        extension.clone(),
                        bytes,
                        lines,
                        code,
                        binary,
                    );
                }
                project.record(extension, bytes, lines, code, binary);
            }
            ScanResult::Skipped => snapshot.skipped_files += 1,
        }
    }
    snapshot.directories = groups
        .into_iter()
        .map(|(path, group)| DirectoryStatistics {
            path,
            extensions: group.extensions.into_values().collect(),
            total: group.total,
        })
        .collect();
    snapshot.extensions = project.extensions.into_values().collect();
    snapshot.total = project.total;
    snapshot.total.extension = "Total".into();
    snapshot.scanned_at = chrono::Local::now().format("%H:%M:%S").to_string();
    tracing::debug!(
        files = snapshot.total.count,
        lines = snapshot.total.lines,
        file_types = snapshot.extensions.len(),
        skipped = snapshot.skipped_files,
        directories,
        root_folders = snapshot.directories.len(),
        concurrency,
        elapsed_ms = started.elapsed().as_millis(),
        "project statistics scan completed"
    );
    Ok(snapshot)
}

impl StatisticsGroup {
    fn record(&mut self, extension: String, bytes: u64, lines: u64, code: u64, binary: bool) {
        self.extensions
            .entry(extension.clone())
            .or_insert_with(|| ExtensionStatistics {
                extension,
                ..Default::default()
            })
            .add(bytes, lines, code, binary);
        self.total.add(bytes, lines, code, binary);
    }
}

fn top_level_directory(root: &Path, directory: &Path) -> Option<PathBuf> {
    directory
        .strip_prefix(root)
        .ok()?
        .components()
        .next()
        .map(|component| PathBuf::from(component.as_os_str()))
}

fn execute(task: ScanTask, filter: &DirectoryFilter) -> ScanResult {
    match task {
        ScanTask::Directory(path) => ScanResult::Directory(read_directory(path, filter)),
        ScanTask::File(path) => match measure::file(&path) {
            Ok((bytes, lines, code, binary)) => ScanResult::File {
                directory: path.parent().unwrap_or(&path).to_owned(),
                binary,
                extension: path
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .filter(|ext| !ext.is_empty())
                    .unwrap_or("[no extension]")
                    .to_ascii_lowercase(),
                bytes,
                lines,
                code,
            },
            Err(error) => {
                tracing::warn!(path = %path.display(), %error, "statistics file skipped");
                ScanResult::Skipped
            }
        },
    }
}

fn read_directory(path: PathBuf, filter: &DirectoryFilter) -> DirectoryScan {
    let mut result = DirectoryScan {
        path: path.clone(),
        ..Default::default()
    };
    let entries = match fs::read_dir(&path) {
        Ok(entries) => entries,
        Err(error) => {
            tracing::warn!(path = %path.display(), %error, "statistics directory skipped");
            result.skipped += 1;
            return result;
        }
    };
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                tracing::warn!(path = %path.display(), %error, "statistics directory entry skipped");
                result.skipped += 1;
                continue;
            }
        };
        let kind = match entry.file_type() {
            Ok(kind) => kind,
            Err(error) => {
                tracing::warn!(path = %entry.path().display(), %error, "statistics file type skipped");
                result.skipped += 1;
                continue;
            }
        };
        if kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            if !filter.matches_name(&entry.file_name()) {
                result.tasks.push(ScanTask::Directory(entry.path()));
            }
        } else if kind.is_file() {
            result.tasks.push(ScanTask::File(entry.path()));
        }
    }
    result
}
