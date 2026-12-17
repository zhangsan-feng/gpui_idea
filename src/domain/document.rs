use encoding_rs::Encoding;
use ropey::Rope;
use std::{path::PathBuf, sync::Arc};

#[derive(Clone, Copy, Debug)]
pub enum LineEnding {
    Lf,
    CrLf,
}

#[derive(Clone, Copy, Debug)]
pub struct TextFormat {
    pub encoding: TextEncoding,
    pub line_ending: LineEnding,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextEncoding {
    pub codec: &'static Encoding,
    pub bom: bool,
}

impl TextEncoding {
    pub fn label(self) -> &'static str {
        match (self.codec.name(), self.bom) {
            ("UTF-8", true) => "UTF-8 BOM",
            ("UTF-16LE", true) => "UTF-16 LE BOM",
            ("UTF-16BE", true) => "UTF-16 BE BOM",
            ("UTF-16LE", false) => "UTF-16 LE",
            ("UTF-16BE", false) => "UTF-16 BE",
            (name, _) => name,
        }
    }
}

#[derive(Clone)]
pub struct DocumentDataContextSnapshot {
    pub path: PathBuf,
    pub scope_root: PathBuf,
    pub text: Rope,
    pub(crate) saved_text: Rope,
    pub revision: u64,
    pub(crate) formatted_revision: Option<u64>,
    pub saved_revision: u64,
    pub saving: bool,
    pub save_error: Option<String>,
    pub disk_bytes: Arc<[u8]>,
    pub format: TextFormat,
    pub(crate) encoding_override: Option<&'static Encoding>,
}
impl DocumentDataContextSnapshot {
    pub fn dirty(&self) -> bool {
        self.revision != self.saved_revision && self.text != self.saved_text
    }
}
