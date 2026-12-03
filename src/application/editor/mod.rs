pub(super) mod code_formatting;
mod core;
pub(crate) mod diagnostics;
pub(super) mod document;
mod external;
pub(crate) mod highlights;
pub(crate) mod hover;
pub(crate) mod markdown;
pub(crate) mod shortcuts;

pub(crate) use external::{web_link_at_offset, web_link_spans};

pub(crate) const DOCUMENT_TAB_SIZE: usize = 4;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum LinkScope {
    Line(usize),
    Markdown,
}
