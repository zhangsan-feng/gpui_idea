use super::{OccurrenceMatches, OccurrenceSelection};
use gpui_kit::{Context, component::input::EditorState};
use ropey::{Rope, extra::esoterica::ropes_are_instances};
use std::ops::Range;

impl OccurrenceSelection {
    pub(super) fn clear_if_changed(&mut self, editor: &EditorState) {
        if self.matches.as_ref().is_some_and(|matches| {
            matches.primary != editor.selected_range()
                || !ropes_are_instances(&matches.text, editor.text())
        }) {
            self.matches = None;
        }
    }

    pub(super) fn select_next(&mut self, editor: &mut EditorState, cx: &mut Context<EditorState>) {
        let primary = editor.selected_range();
        if primary.is_empty() {
            self.matches = None;
            if let Some(word) = word_at(editor.text(), primary.start) {
                editor.set_selected_range(word, cx);
            }
            return;
        }

        self.clear_if_changed(editor);
        if self.matches.is_none() {
            self.matches = Some(OccurrenceMatches::new(editor.text(), primary));
        }
        if let Some(next) = self
            .matches
            .as_mut()
            .and_then(|matches| matches.pending.pop_front())
        {
            editor.add_selection(next, cx);
        }
    }
}

impl OccurrenceMatches {
    fn new(rope: &Rope, primary: Range<usize>) -> Self {
        let text = rope.to_string();
        let query = &text[primary.clone()];
        let whole_word = query.chars().all(word_character) && has_word_boundaries(&text, &primary);
        let mut candidates: Vec<_> = text[..primary.start]
            .match_indices(query)
            .chain(
                text[primary.end..]
                    .match_indices(query)
                    .map(|(start, matched)| (primary.end + start, matched)),
            )
            .map(|(start, matched)| start..start + matched.len())
            .filter(|range| !whole_word || has_word_boundaries(&text, range))
            .collect();
        let after_primary = candidates.partition_point(|range| range.start < primary.start);
        candidates.rotate_left(after_primary);

        let mut previous = primary.clone();
        candidates.retain(|range| {
            // GPUI merges touching selections. Leave a gap between editable carets.
            if touches(range, &primary) || touches(range, &previous) {
                return false;
            }
            previous = range.clone();
            true
        });
        Self {
            text: rope.clone(),
            primary,
            pending: candidates.into(),
        }
    }
}

fn word_at(text: &Rope, cursor: usize) -> Option<Range<usize>> {
    let before: usize = text
        .chars_at(cursor)
        .reversed()
        .take_while(|&ch| word_character(ch))
        .map(char::len_utf8)
        .sum();
    let after: usize = text
        .chars_at(cursor)
        .take_while(|&ch| word_character(ch))
        .map(char::len_utf8)
        .sum();
    (before + after > 0).then_some(cursor - before..cursor + after)
}

fn word_character(ch: char) -> bool {
    ch.is_alphanumeric() || matches!(ch, '_' | '$')
}

fn has_word_boundaries(text: &str, range: &Range<usize>) -> bool {
    !text[..range.start]
        .chars()
        .next_back()
        .is_some_and(word_character)
        && !text[range.end..].chars().next().is_some_and(word_character)
}

fn touches(a: &Range<usize>, b: &Range<usize>) -> bool {
    a.start <= b.end && b.start <= a.end
}
