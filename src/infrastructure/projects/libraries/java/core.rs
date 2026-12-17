use super::{archive, build_tools};
use crate::domain::file_tree::{FileTreeSource, LibraryRoot};
use anyhow::{Context as _, Result};
use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
};

pub(in crate::infrastructure::projects::libraries) fn is_project(root: &Path) -> bool {
    root.join("pom.xml").is_file()
        || build_tools::is_gradle(root)
        || root.join(".classpath").is_file()
        || contains_java(root, 0)
        || contains_java(&root.join("src"), 8)
}

fn contains_java(directory: &Path, remaining_depth: u8) -> bool {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return false;
    };
    entries.filter_map(Result::ok).any(|entry| {
        entry.file_type().is_ok_and(|kind| {
            let path = entry.path();
            (kind.is_file() && path.extension() == Some(OsStr::new("java")))
                || (remaining_depth > 0
                    && kind.is_dir()
                    && contains_java(&path, remaining_depth - 1))
        })
    })
}

pub(in crate::infrastructure::projects::libraries) async fn resolve(
    root: &Path,
    source: FileTreeSource,
) -> Result<Vec<LibraryRoot>> {
    if source == FileTreeSource::Sdk {
        return sdk(root).await;
    }
    let artifacts = build_tools::classpath(root).await?;
    tokio::task::spawn_blocking(move || {
        let mut libraries = Vec::new();
        for artifact in artifacts {
            let Some(filename) = artifact.file_name().and_then(OsStr::to_str) else { continue; };
            if !artifact.is_file() || artifact.extension() != Some(OsStr::new("jar")) {
                continue;
            }
            let source = build_tools::sources_for(&artifact);
            let path = if let Some(source) = source {
                match archive::source_directory(&source) {
                    Ok(directory) => directory,
                    Err(error) => {
                        tracing::warn!(archive = %source.display(), %error, "Java dependency sources could not be opened");
                        artifact.clone()
                    }
                }
            } else {
                artifact.clone()
            };
            libraries.push(LibraryRoot { name: filename.to_owned(), path });
        }
        Ok(libraries)
    }).await?
}

async fn sdk(root: &Path) -> Result<Vec<LibraryRoot>> {
    let config = root.to_owned();
    let java = tokio::task::spawn_blocking(move || {
        let launcher = if cfg!(windows) { "java.exe" } else { "java" };
        let configured = build_tools::gradle_java_home(&config);
        if let Some(home) = configured {
            let java = home.join("bin").join(launcher);
            anyhow::ensure!(
                java.is_file(),
                "项目指定的 Gradle JDK 不可用：{}",
                home.display()
            );
            return Ok(java);
        }
        std::env::var_os("JAVA_HOME")
            .map(PathBuf::from)
            .map(|home| home.join("bin").join(launcher))
            .filter(|java| java.is_file())
            .or_else(|| build_tools::on_path(launcher))
            .context("未找到 JDK，请检查 JAVA_HOME 或 PATH")
    })
    .await??;
    let settings = super::super::toolchain::run(
        &java,
        &["-XshowSettings:properties", "-version"],
        Some(root),
        &[],
    )
    .await?;
    let property = |name: &str| {
        settings.lines().find_map(|line| {
            let (key, value) = line.split_once(" = ")?;
            (key.trim() == name).then_some(value.trim())
        })
    };
    let home = PathBuf::from(property("java.home").context("JDK 未报告安装目录")?);
    let version = property("java.version")
        .context("JDK 未报告版本")?
        .to_owned();
    tokio::task::spawn_blocking(move || {
        let home = if home.file_name().is_some_and(|name| name == "jre") {
            home.parent().unwrap_or(&home).to_owned()
        } else {
            home
        };
        let paths = [home.join("lib/src.zip"), home.join("src.zip")];
        let sources = paths.into_iter().find(|path| path.is_file());
        let path = match sources {
            Some(source) => archive::source_directory(&source)?,
            None => home,
        };
        Ok(vec![LibraryRoot {
            name: format!("JDK {version}"),
            path,
        }])
    })
    .await?
}
