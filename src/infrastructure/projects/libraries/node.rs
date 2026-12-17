use super::{executable, toolchain};
use crate::domain::{
    file_tree::{FileTreeSource, LibraryRoot},
    project_creation::ProjectLanguage,
};
use anyhow::{Context as _, Result};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::{Component, Path, PathBuf},
};

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Package {
    version: String,
    dependencies: BTreeMap<String, String>,
    dev_dependencies: BTreeMap<String, String>,
    optional_dependencies: BTreeMap<String, String>,
    peer_dependencies: BTreeMap<String, String>,
}

pub(super) async fn resolve(root: &Path, source: FileTreeSource) -> Result<Vec<LibraryRoot>> {
    if source == FileTreeSource::Dependency {
        let root = root.to_owned();
        return tokio::task::spawn_blocking(move || dependencies(&root)).await?;
    }
    let node = executable(ProjectLanguage::JavaScript).await?;
    let sdk = toolchain::run(
        &node,
        &["-p", "JSON.stringify([process.execPath,process.version])"],
        Some(root),
        &[],
    )
    .await?;
    let (path, version): (PathBuf, String) = serde_json::from_str(&sdk)?;
    let bin = path.parent().context("无法定位 Node.js 安装目录")?;
    let mut directories = Vec::new();
    if let Some(prefix) = bin.parent() {
        let headers = prefix.join("include/node");
        if tokio::fs::try_exists(&headers).await? {
            directories.push(LibraryRoot {
                name: format!("Node.js {version}"),
                path: headers,
            });
        }
    }
    if directories.is_empty() {
        anyhow::ensure!(cfg!(windows), "Node.js {version} 未安装可浏览的 SDK 头文件");
        directories.push(LibraryRoot {
            name: format!("Node.js {version}"),
            path: bin.to_owned(),
        });
    }
    Ok(directories)
}

fn dependencies(root: &Path) -> Result<Vec<LibraryRoot>> {
    let manifest = read_package(root)?;
    let mut requests: Vec<_> = names(&manifest)
        .chain(manifest.dev_dependencies.keys())
        .cloned()
        .map(|name| (root.to_owned(), name))
        .collect();
    let mut resolved = HashSet::new();
    let mut libraries = Vec::new();
    while let Some((parent, name)) = requests.pop() {
        let path = Path::new(&name);
        if !path
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
            || name.contains('\\')
        {
            continue;
        }
        let Some(directory) = parent
            .ancestors()
            .map(|ancestor| ancestor.join("node_modules").join(path))
            .find(|candidate| candidate.join("package.json").is_file())
        else {
            continue;
        };
        let directory = directory.canonicalize()?;
        if !resolved.insert(directory.clone()) {
            continue;
        }
        let package = read_package(&directory)?;
        requests.extend(names(&package).map(|name| (directory.clone(), name.clone())));
        libraries.push(LibraryRoot {
            name: format!("{name} {}", package.version).trim_end().to_owned(),
            path: directory,
        });
    }
    Ok(libraries)
}

fn read_package(root: &Path) -> Result<Package> {
    let path = root.join("package.json");
    serde_json::from_slice(&fs::read(&path)?)
        .with_context(|| format!("无法解析 {}", path.display()))
}

fn names(package: &Package) -> impl Iterator<Item = &String> {
    package
        .dependencies
        .keys()
        .chain(package.optional_dependencies.keys())
        .chain(package.peer_dependencies.keys())
}
