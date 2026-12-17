use super::{executable, toolchain};
use crate::domain::{
    file_tree::{FileTreeSource, LibraryRoot},
    project_creation::ProjectLanguage,
};
use anyhow::Result;
use std::path::{Path, PathBuf};

pub(super) async fn resolve(root: &Path, source: FileTreeSource) -> Result<Vec<LibraryRoot>> {
    let mut interpreter = None;
    for environment in [".venv", "venv"] {
        let path = root.join(environment).join(if cfg!(windows) {
            "Scripts/python.exe"
        } else {
            "bin/python"
        });
        if tokio::fs::try_exists(&path).await? {
            interpreter = Some(path);
            break;
        }
    }
    let python = match interpreter {
        Some(path) => path,
        None => executable(ProjectLanguage::Python).await?,
    };
    let script = if source == FileTreeSource::Sdk {
        "import json,sys,sysconfig; print(json.dumps([['Python '+sys.version.split()[0],sysconfig.get_path('stdlib')]]))"
    } else {
        include_str!("python_dependencies.py")
    };
    let output = toolchain::run(&python, &["-I", "-c", script], Some(root), &[]).await?;
    let paths: Vec<(String, PathBuf)> = serde_json::from_str(&output)?;
    Ok(paths
        .into_iter()
        .map(|(name, path)| LibraryRoot { name, path })
        .collect())
}
