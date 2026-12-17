use std::{path::PathBuf, sync::Arc};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectEntry {
    pub relative_path: PathBuf,
    pub name: String,
    pub is_directory: bool,
    // Links are displayed without following them, avoiding loops and root escapes.
    pub is_link: bool,
    pub is_code_package: bool,
    pub runnable: bool,
}

#[derive(Clone, PartialEq, Eq)]
pub struct DirectoryDataContextSnapshot {
    pub entries: Arc<[ProjectEntry]>,
    pub error: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ContentMatch {
    pub path: PathBuf,
    pub line: u32,
    pub column: u32,
    pub preview: String,
}

#[derive(Clone)]
pub struct ContentSearchHit {
    pub location: ContentMatch,
    pub(crate) offset: usize,
    pub(crate) file_hash: u64,
}

pub(crate) struct ContentReplace {
    pub query: String,
    pub replacement: String,
    pub target: Option<ContentSearchHit>,
}

#[derive(Default)]
pub(crate) struct ContentReplaceOutcome {
    pub replacements: usize,
    pub changed_paths: Vec<PathBuf>,
    pub skipped: usize,
    pub first_error: Option<String>,
    pub truncated: bool,
}

#[derive(Clone, Default)]
pub struct ContentSearchDataContextSnapshot {
    pub request: u64,
    pub matches: Vec<ContentSearchHit>,
    pub truncated: bool,
    pub error: Option<String>,
}
