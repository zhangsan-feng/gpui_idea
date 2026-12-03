mod core;
mod editing;
mod external;
#[cfg(windows)]
mod paste;

use gpui_kit::{Entity, EntityId, Global};
use ropey::Rope;
use std::{
    collections::{HashMap, VecDeque},
    ops::Range,
};

gpui_kit::actions!(code_editor, [DuplicateLine, SelectNextOccurrence]);
gpui_kit::actions!(code_completion, [ShowCodeCompletions]);
gpui_kit::actions!(
    workspace,
    [
        FormatCode,
        SaveDocument,
        CloseAllDocuments,
        RunEditorFile,
        RevealEditorFile,
        CopyEditorProjectPath,
        CopyEditorAbsolutePath
    ]
);

pub(crate) use external::*;

#[derive(Default)]
struct OccurrenceSelections(HashMap<EntityId, Entity<OccurrenceSelection>>);

impl Global for OccurrenceSelections {}

#[derive(Default)]
struct OccurrenceSelection {
    matches: Option<OccurrenceMatches>,
}

struct OccurrenceMatches {
    text: Rope,
    primary: Range<usize>,
    pending: VecDeque<Range<usize>>,
}

struct OutdentEdit {
    range: Range<usize>,
    replacement: String,
    selection: Range<usize>,
}
