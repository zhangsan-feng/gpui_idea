mod core;
mod external;
mod insertion;
mod keywords;
mod semantic;
mod snippet;

use crate::infrastructure::CompletionResolver;
use lsp_types::CompletionItem;

#[derive(Clone)]
pub(crate) struct CompletionCandidate {
    pub(crate) item: CompletionItem,
    resolution: Option<(CompletionResolver, CompletionItem)>,
}

impl CompletionCandidate {
    pub(crate) fn needs_resolution(&self) -> bool {
        self.resolution.is_some()
    }
}

pub(crate) use external::{complete, prepare_insertion, should_auto_trigger};
