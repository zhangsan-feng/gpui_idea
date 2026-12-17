use crate::infrastructure::{paths, projects::toolchain};
use anyhow::{Context as _, Result};
use std::{
    collections::BTreeSet,
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
};

pub(super) fn is_gradle(root: &Path) -> bool {
    [
        "build.gradle",
        "build.gradle.kts",
        "settings.gradle",
        "settings.gradle.kts",
    ]
    .iter()
    .any(|name| root.join(name).is_file())
}

pub(super) fn gradle_java_home(root: &Path) -> Option<PathBuf> {
    if !is_gradle(root) {
        return None;
    }
    let settings = fs::read_to_string(root.join("gradle.properties")).ok()?;
    let home = property(&settings, "org.gradle.java.home")?
        .replace("\\\\", "\\")
        .replace("\\:", ":");
    Some(root.join(home))
}

pub(super) fn on_path(name: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|directory| directory.join(name))
        .find(|candidate| candidate.is_file())
}

pub(super) async fn classpath(root: &Path) -> Result<BTreeSet<PathBuf>> {
    if tokio::fs::try_exists(root.join("pom.xml")).await? {
        return maven_classpath(root).await;
    }
    let directory = root.to_owned();
    if tokio::task::spawn_blocking(move || is_gradle(&directory)).await? {
        return gradle_classpath(root).await;
    }
    Ok(BTreeSet::new())
}

async fn maven_classpath(root: &Path) -> Result<BTreeSet<PathBuf>> {
    let root_path = root.to_owned();
    let maven = tokio::task::spawn_blocking(move || {
        let launcher = if cfg!(windows) { "mvn.cmd" } else { "mvn" };
        let cache = user_directory("MAVEN_USER_HOME", ".m2")?.join("wrapper/dists");
        wrapper_launcher(
            &root_path,
            ".mvn/wrapper/maven-wrapper.properties",
            &cache,
            launcher,
        )
        .or_else(|| on_path(launcher))
        .context("未找到 Maven 或已缓存的 Maven Wrapper")
    })
    .await??;
    let offline = toolchain::run(
        &maven,
        &["-B", "-o", "-Dstyle.color=never", MAVEN_CLASSPATH_GOAL],
        Some(root),
        &[],
    )
    .await;
    let output = match offline {
        Ok(output) => output,
        Err(error) => {
            tracing::debug!(%error, "Maven classpath unavailable offline");
            toolchain::run(
                &maven,
                &["-B", "-Dstyle.color=never", MAVEN_CLASSPATH_GOAL],
                Some(root),
                &[],
            )
            .await?
        }
    };
    Ok(output
        .lines()
        .zip(output.lines().skip(1))
        .filter(|(label, _)| label.trim_end().ends_with("Dependencies classpath:"))
        .flat_map(|(_, line)| {
            std::env::split_paths(OsStr::new(line.trim().trim_start_matches("[INFO] ")))
        })
        .filter(|path| path.is_absolute())
        .collect())
}

const MAVEN_CLASSPATH_GOAL: &str =
    "org.apache.maven.plugins:maven-dependency-plugin:3.8.1:build-classpath";

async fn gradle_classpath(root: &Path) -> Result<BTreeSet<PathBuf>> {
    let root_path = root.to_owned();
    let (gradle, staging) = tokio::task::spawn_blocking(move || {
        let launcher = if cfg!(windows) {
            "gradle.bat"
        } else {
            "gradle"
        };
        let cache = user_directory("GRADLE_USER_HOME", ".gradle")?.join("wrapper/dists");
        let gradle = wrapper_launcher(
            &root_path,
            "gradle/wrapper/gradle-wrapper.properties",
            &cache,
            launcher,
        )
        .or_else(|| on_path(launcher))
        .context("未找到 Gradle 或已缓存的 Gradle Wrapper")?;
        let staging = tempfile::tempdir_in(&paths::get().data)?;
        fs::write(
            staging.path().join("libraries.gradle"),
            include_str!("libraries.gradle"),
        )?;
        Ok::<_, anyhow::Error>((gradle, staging))
    })
    .await??;
    let script = staging.path().join("libraries.gradle");
    let script = script
        .to_str()
        .context("Gradle 初始化脚本的路径不是 Unicode")?;
    let output = toolchain::run(
        &gradle,
        &[
            "--offline",
            "--no-daemon",
            "--no-configuration-cache",
            "--console=plain",
            "-I",
            script,
            ":gpuiIdeaJavaLibraries",
        ],
        Some(root),
        &[],
    )
    .await?;
    let paths = output
        .lines()
        .find_map(|line| line.strip_prefix("GPUI_JAVA_LIBRARIES="))
        .context("Gradle 未返回 Java 依赖路径")?;
    Ok(serde_json::from_str(paths)?)
}

fn user_directory(environment: &str, default: &str) -> Result<PathBuf> {
    std::env::var_os(environment)
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|home| home.join(default)))
        .context("无法定位用户缓存目录")
}

fn wrapper_launcher(
    root: &Path,
    properties: &str,
    cache: &Path,
    launcher: &str,
) -> Option<PathBuf> {
    let settings = fs::read_to_string(root.join(properties)).ok()?;
    let url = property(&settings, "distributionUrl")?;
    let archive = url
        .split(['?', '#'])
        .next()?
        .rsplit('/')
        .next()?
        .strip_suffix(".zip")?;
    let unpacked = archive
        .strip_suffix("-bin")
        .or_else(|| archive.strip_suffix("-all"))
        .unwrap_or(archive);
    if [archive, unpacked]
        .iter()
        .any(|name| name.is_empty() || name == &"." || name == &".." || name.contains(['\\', ':']))
    {
        return None;
    }
    [archive, unpacked]
        .into_iter()
        .filter_map(|directory| fs::read_dir(cache.join(directory)).ok())
        .flatten()
        .filter_map(Result::ok)
        .flat_map(|entry| [entry.path().join(unpacked), entry.path()])
        .map(|directory| directory.join("bin").join(launcher))
        .find(|candidate| candidate.is_file())
}

fn property<'a>(settings: &'a str, key: &str) -> Option<&'a str> {
    settings.lines().find_map(|line| {
        let (name, value) = line.split_once('=')?;
        (name.trim() == key)
            .then_some(value.trim())
            .filter(|value| !value.is_empty())
    })
}

pub(super) fn sources_for(jar: &Path) -> Option<PathBuf> {
    let stem = jar.file_stem()?.to_str()?;
    let source_name = format!("{stem}-sources.jar");
    let adjacent = jar.with_file_name(&source_name);
    if adjacent.is_file() {
        return Some(adjacent);
    }
    if jar.ancestors().any(|directory| {
        directory
            .file_name()
            .is_some_and(|part| part == "files-2.1")
    }) {
        return fs::read_dir(jar.parent()?.parent()?)
            .ok()?
            .filter_map(Result::ok)
            .map(|entry| entry.path().join(&source_name))
            .find(|candidate| candidate.is_file());
    }
    None
}
