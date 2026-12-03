#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct LanguageServerInfo {
    pub(crate) id: u64,
    pub(crate) language: String,
    pub(crate) name: String,
    pub(crate) version: Option<String>,
    pub(crate) root: std::path::PathBuf,
    pub(crate) initialized: bool,
    pub(crate) phase: LanguageServerPhase,
    pub(crate) detail: String,
    pub(crate) selection_note: Option<String>,
    pub(crate) install_directory: Option<std::path::PathBuf>,
    pub(crate) executable: Option<std::path::PathBuf>,
    pub(crate) install_progress: Option<InstallProgress>,
    pub(crate) runtime_status: Option<LanguageServerStatus>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct InstallProgress {
    pub(crate) received_bytes: u64,
    pub(crate) total_bytes: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum LanguageServerPhase {
    Installing,
    #[default]
    Starting,
    Ready,
    Failed,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum LanguageServerStatus {
    #[default]
    Stopped,
    Starting,
    Preparing(String),
    Indexing,
    Warming,
    Ready,
    Warning(String),
    Error(String),
}

pub(crate) fn family(language: &str) -> Option<&'static str> {
    match language {
        "rust" => Some("rust"),
        "python" => Some("python"),
        "php" => Some("php"),
        "javascript" | "javascriptreact" | "typescript" | "typescriptreact" | "tsx" => {
            Some("javascript")
        }
        "go" => Some("go"),
        "java" => Some("java"),
        "toml" => Some("toml"),
        "yaml" => Some("yaml"),
        "markdown" => Some("markdown"),
        "html" => Some("html"),
        "css" => Some("css"),
        "json" => Some("json"),
        _ => None,
    }
}

pub(crate) fn language_for_path(path: &std::path::Path) -> Option<&'static str> {
    match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "rs" => Some("rust"),
        "py" | "pyw" | "pyi" => Some("python"),
        "php" | "phtml" | "php3" | "php4" | "php5" | "php7" | "php8" | "phps" => Some("php"),
        "js" | "mjs" | "cjs" => Some("javascript"),
        "jsx" => Some("javascriptreact"),
        "ts" | "mts" | "cts" => Some("typescript"),
        "tsx" => Some("typescriptreact"),
        "go" => Some("go"),
        "java" => Some("java"),
        "toml" => Some("toml"),
        "yaml" | "yml" => Some("yaml"),
        "md" | "markdown" | "mdown" | "mkd" => Some("markdown"),
        "html" | "htm" => Some("html"),
        "css" => Some("css"),
        "json" => Some("json"),
        _ => None,
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ManagedServer {
    pub(crate) key: String,
    pub(crate) name: String,
    pub(crate) languages: String,
    pub(crate) pinned: Option<String>,
    pub(crate) configuration_error: Option<String>,
    pub(crate) versions: Vec<ManagedVersion>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ManagedVersion {
    pub(crate) in_use: bool,
    pub(crate) directory: String,
    pub(crate) version: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum DiagnosticSeverity {
    #[default]
    Error,
    Warning,
    Information,
    Hint,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DiagnosticRelatedInfo {
    pub(crate) path: Option<std::path::PathBuf>,
    pub(crate) line: u32,
    pub(crate) character: u32,
    pub(crate) message: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DocumentDiagnostic {
    pub(crate) start_line: u32,
    pub(crate) start_character: u32,
    pub(crate) end_line: u32,
    pub(crate) end_character: u32,
    pub(crate) severity: DiagnosticSeverity,
    pub(crate) code: Option<String>,
    pub(crate) source: Option<String>,
    pub(crate) message: String,
    pub(crate) related: Vec<DiagnosticRelatedInfo>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DiagnosticUpdate {
    Publish {
        server_id: u64,
        path: std::path::PathBuf,
        diagnostics: Vec<DocumentDiagnostic>,
    },
    ClearServer(u64),
}

/// Status and inventory read together by a single render pass.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct LanguageServerDataContextSnapshot {
    pub(crate) status: LanguageServerStatus,
    pub(crate) servers: std::sync::Arc<[LanguageServerInfo]>,
}

#[derive(Clone)]
pub(crate) enum ServerManagementAction {
    Refresh,
    CleanHistory,
    Delete {
        key: String,
        directory: String,
    },
    Update(String),
    Select {
        key: String,
        directory: Option<String>,
    },
}
