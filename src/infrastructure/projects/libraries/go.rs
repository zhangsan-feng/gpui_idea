use super::{executable, toolchain};
use crate::domain::{
    file_tree::{FileTreeSource, LibraryRoot},
    project_creation::ProjectLanguage,
};
use anyhow::Result;
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Module {
    path: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    main: bool,
    dir: Option<PathBuf>,
    replace: Option<Box<Module>>,
}

pub(super) async fn resolve(root: &Path, source: FileTreeSource) -> Result<Vec<LibraryRoot>> {
    let go = executable(ProjectLanguage::Go).await?;
    let offline = [
        ("GOPROXY".into(), "off".into()),
        ("GOSUMDB".into(), "off".into()),
    ];
    let env = toolchain::run(
        &go,
        &[
            "env",
            "-json",
            "GOROOT",
            "GOVERSION",
            "GOWORK",
            "GOMOD",
            "GOFLAGS",
        ],
        Some(root),
        &offline,
    )
    .await?;
    let env: BTreeMap<String, String> = serde_json::from_str(&env)?;
    if source == FileTreeSource::Sdk {
        let path = Path::new(&env["GOROOT"]).join("src");
        return Ok(vec![LibraryRoot {
            name: env["GOVERSION"].clone(),
            path,
        }]);
    }
    let manifest = if env["GOWORK"].is_empty() || env["GOWORK"] == "off" {
        &env["GOMOD"]
    } else {
        &env["GOWORK"]
    };
    if !env["GOFLAGS"]
        .split_whitespace()
        .any(|flag| flag == "-mod=mod" || flag == "-mod=readonly")
    {
        if let Some(parent) = Path::new(manifest).parent() {
            let vendor = parent.join("vendor");
            match tokio::fs::read_to_string(vendor.join("modules.txt")).await {
                Ok(modules) => return Ok(vendored(&vendor, &modules)),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            }
        }
    }
    let modules = toolchain::run(
        &go,
        &["list", "-mod=readonly", "-m", "-json", "all"],
        Some(root),
        &offline,
    )
    .await?;
    let mut libraries = Vec::new();
    for module in serde_json::Deserializer::from_str(&modules).into_iter::<Module>() {
        let module = module?;
        if !module.main {
            let directory = module
                .replace
                .and_then(|replacement| replacement.dir)
                .or(module.dir);
            if let Some(path) = directory {
                libraries.push(LibraryRoot {
                    name: module_name(&module.path, &module.version),
                    path,
                });
            }
        }
    }
    Ok(libraries)
}

fn module_name(path: &str, version: &str) -> String {
    format!("{path} {version}").trim_end().to_owned()
}

fn vendored(vendor: &Path, contents: &str) -> Vec<LibraryRoot> {
    let mut current = None;
    let mut modules = BTreeMap::new();
    for line in contents.lines() {
        if let Some(header) = line.strip_prefix("# ") {
            let mut fields = header.split_whitespace();
            current = fields.next().map(|module| {
                (
                    module,
                    fields
                        .next()
                        .filter(|version| *version != "=>")
                        .unwrap_or_default(),
                )
            });
        } else if !line.starts_with('#') {
            if let Some((module, version)) = current {
                if line == module
                    || line
                        .strip_prefix(module)
                        .is_some_and(|suffix| suffix.starts_with('/'))
                {
                    modules.insert(module, version);
                }
            }
        }
    }
    modules
        .into_iter()
        .map(|(module, version)| LibraryRoot {
            name: module_name(module, version),
            path: vendor.join(module),
        })
        .collect()
}
