use super::{executable, toolchain};
use crate::domain::{
    file_tree::{FileTreeSource, LibraryRoot},
    project_creation::ProjectLanguage,
};
use anyhow::{Context as _, Result};
use serde::Deserialize;
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

#[derive(Deserialize)]
struct CargoMetadata {
    packages: Vec<CargoPackage>,
    workspace_members: HashSet<String>,
    resolve: CargoResolve,
}

#[derive(Deserialize)]
struct CargoResolve {
    nodes: Vec<CargoNode>,
}

#[derive(Deserialize)]
struct CargoNode {
    id: String,
}

#[derive(Deserialize)]
struct CargoPackage {
    id: String,
    name: String,
    version: String,
    manifest_path: PathBuf,
}

pub(super) async fn resolve(root: &Path, source: FileTreeSource) -> Result<Vec<LibraryRoot>> {
    let cargo = executable(ProjectLanguage::Rust).await?;
    let rustc = cargo.with_file_name(if cfg!(windows) { "rustc.exe" } else { "rustc" });
    if source == FileTreeSource::Sdk {
        let sysroot =
            PathBuf::from(toolchain::run(&rustc, &["--print", "sysroot"], Some(root), &[]).await?);
        let version = toolchain::run(&rustc, &["--version"], Some(root), &[]).await?;
        let library = sysroot.join("lib/rustlib/src/rust/library");
        let path = if tokio::fs::try_exists(&library).await? {
            library
        } else {
            sysroot
        };
        return Ok(vec![LibraryRoot {
            name: version,
            path,
        }]);
    }
    let version = toolchain::run(&rustc, &["-vV"], Some(root), &[]).await?;
    let host = version
        .lines()
        .find_map(|line| line.strip_prefix("host: "))
        .context("无法识别 Rust 宿主平台")?;
    let output = toolchain::run(
        &cargo,
        &[
            "metadata",
            "--format-version",
            "1",
            "--offline",
            "--locked",
            "--filter-platform",
            host,
        ],
        Some(root),
        &[],
    )
    .await?;
    let metadata: CargoMetadata = serde_json::from_str(&output)?;
    let resolved: HashSet<_> = metadata
        .resolve
        .nodes
        .into_iter()
        .map(|node| node.id)
        .collect();
    Ok(metadata
        .packages
        .into_iter()
        .filter(|package| {
            resolved.contains(&package.id) && !metadata.workspace_members.contains(&package.id)
        })
        .filter_map(|package| {
            Some(LibraryRoot {
                name: format!("{} {}", package.name, package.version),
                path: package.manifest_path.parent()?.to_owned(),
            })
        })
        .collect())
}
