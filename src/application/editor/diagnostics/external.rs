use super::{ResolvedDiagnostic, core};
use crate::domain::language_server::DocumentDiagnostic;
use ropey::Rope;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use tokio::sync::watch;

pub(crate) fn diagnostics_for_path(path: &Path) -> (u64, Arc<[DocumentDiagnostic]>) {
    core::diagnostics_for_path(path)
}

pub(crate) fn subscribe() -> watch::Receiver<u64> {
    core::subscribe()
}

pub(crate) fn resolve_ranges(
    text: &Rope,
    diagnostics: &[DocumentDiagnostic],
) -> Vec<ResolvedDiagnostic> {
    core::resolve_ranges(text, diagnostics)
}

pub(crate) fn sync_document(path: PathBuf, text: Rope) {
    core::sync_document(path, text);
}
