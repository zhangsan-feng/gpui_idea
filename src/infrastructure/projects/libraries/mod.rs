mod go;
mod java;
mod node;
mod python;
mod rust;

use super::toolchain;
use crate::domain::{
    file_tree::{FileTreeSource, ProjectLibraries},
    project_creation::ProjectLanguage,
};
use anyhow::Result;
use std::path::{Path, PathBuf};

pub(super) async fn discover(root: &Path, source: FileTreeSource) -> ProjectLibraries {
    let directory = root.to_owned();
    let markers = tokio::task::spawn_blocking(move || {
        [
            directory.join("Cargo.toml").is_file(),
            ["go.mod", "go.work"]
                .iter()
                .any(|name| directory.join(name).is_file()),
            directory.join("package.json").is_file(),
            [
                "pyproject.toml",
                "requirements.txt",
                "Pipfile",
                ".venv/pyvenv.cfg",
                "venv/pyvenv.cfg",
            ]
            .iter()
            .any(|name| directory.join(name).is_file()),
            java::is_project(&directory),
        ]
    })
    .await;
    let mut libraries = ProjectLibraries::default();
    let markers = match markers {
        Ok(markers) => markers,
        Err(error) => {
            libraries.errors.push(error.to_string());
            return libraries;
        }
    };
    let results = tokio::join!(
        async {
            if markers[0] {
                rust::resolve(root, source).await
            } else {
                Ok(Vec::new())
            }
        },
        async {
            if markers[1] {
                go::resolve(root, source).await
            } else {
                Ok(Vec::new())
            }
        },
        async {
            if markers[2] {
                node::resolve(root, source).await
            } else {
                Ok(Vec::new())
            }
        },
        async {
            if markers[3] {
                python::resolve(root, source).await
            } else {
                Ok(Vec::new())
            }
        },
        async {
            if markers[4] {
                java::resolve(root, source).await
            } else {
                Ok(Vec::new())
            }
        },
    );
    for (name, result) in [
        ("Rust", results.0),
        ("Go", results.1),
        ("Node.js", results.2),
        ("Python", results.3),
        ("Java", results.4),
    ] {
        match result {
            Ok(mut roots) => libraries.roots.append(&mut roots),
            Err(error) => {
                tracing::warn!(project = %root.display(), ?source, ecosystem = name, %error, "project library discovery failed");
                libraries.errors.push(format!("{name}：{error:#}"));
            }
        }
    }
    libraries.roots.sort_by(|left, right| {
        left.name
            .cmp(&right.name)
            .then_with(|| left.path.cmp(&right.path))
    });
    let mut paths = std::collections::HashSet::new();
    libraries
        .roots
        .retain(|entry| paths.insert(entry.path.clone()));
    libraries
}

async fn executable(language: ProjectLanguage) -> Result<PathBuf> {
    tokio::task::spawn_blocking(move || toolchain::resolve(language, "")).await?
}
