use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub(crate) enum FileTreeSource {
    Project,
    Sdk,
    Dependency,
}

impl FileTreeSource {
    pub(crate) const PACKAGES: [Self; 2] = [Self::Sdk, Self::Dependency];

    pub(crate) fn section_label(self) -> &'static str {
        match self {
            Self::Project => "Project",
            Self::Sdk => "SDK",
            Self::Dependency => "依赖包",
        }
    }
}

pub(crate) struct LibraryRoot {
    pub(crate) name: String,
    pub(crate) path: PathBuf,
}

#[derive(Default)]
pub(crate) struct ProjectLibraries {
    pub(crate) roots: Vec<LibraryRoot>,
    pub(crate) errors: Vec<String>,
}

pub(crate) fn selection_roots(mut paths: Vec<PathBuf>) -> Vec<PathBuf> {
    paths.sort_by(|left, right| {
        left.components()
            .count()
            .cmp(&right.components().count())
            .then(left.cmp(right))
    });
    let mut roots: Vec<PathBuf> = Vec::new();
    for path in paths {
        if !roots.iter().any(|parent| path.starts_with(parent)) {
            roots.push(path);
        }
    }
    roots
}

pub(crate) struct FileTreeBatchOutcome {
    pub(crate) completed: Vec<FileTreeOutcome>,
    pub(crate) failure: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ProjectClipboard {
    pub kind: String,
    pub project_root: PathBuf,
    #[serde(default)]
    pub sources: Vec<PathBuf>,
}

pub enum FileTreeOperation {
    CreateDirectory {
        directory: PathBuf,
        name: String,
    },
    Create {
        directory: PathBuf,
        name: String,
    },
    Rename {
        source: PathBuf,
        name: String,
    },
    Delete {
        source: PathBuf,
    },
    Reveal {
        source: PathBuf,
    },
    Copy {
        sources: Vec<PathBuf>,
    },
    Paste {
        clipboard: ProjectClipboard,
        directory: PathBuf,
    },
}

pub enum FileTreeOutcome {
    DirectoryCreated(PathBuf),
    Created(PathBuf),
    Renamed {
        source: PathBuf,
        destination: PathBuf,
    },
    Deleted(PathBuf),
    Revealed,
    Copied(ProjectClipboard),
    Pasted(Vec<PathBuf>),
}
