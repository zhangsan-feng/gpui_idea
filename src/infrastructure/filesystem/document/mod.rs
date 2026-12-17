mod core;
mod elevated;
mod encoding;
mod external;
use crate::domain::document::DocumentDataContextSnapshot;
pub(crate) use elevated::{can_elevate_save, try_run_elevated_save_from_args};
pub use external::{read, save, save_elevated};

const BUFFER_SIZE: usize = 64 * 1024;

struct TextDecoder {
    builder: ropey::RopeBuilder,
    initial_text: String,
    pending_cr: bool,
    lf_count: usize,
    crlf_count: usize,
    line_breaks: usize,
    has_tail: bool,
}

pub struct LoadedFile {
    pub document: DocumentDataContextSnapshot,
    pub initial_text: String,
}
