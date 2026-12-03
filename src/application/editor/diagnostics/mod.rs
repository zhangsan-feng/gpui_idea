mod core;
mod external;

use crate::domain::language_server::DocumentDiagnostic;
use std::ops::Range;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ResolvedDiagnostic {
    pub(crate) range: Range<usize>,
    pub(crate) diagnostic: DocumentDiagnostic,
}

pub(crate) use external::{diagnostics_for_path, resolve_ranges, subscribe, sync_document};
