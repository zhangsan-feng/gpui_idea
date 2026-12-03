mod core;
mod external;

use std::ops::Range;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum HoverSection {
    Code { language: String, code: String },
    Text(String),
    Divider,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct HoverInfo {
    pub(crate) range: Range<usize>,
    pub(crate) sections: Vec<HoverSection>,
}

pub(crate) use external::{identifier_range_at, resolve};
