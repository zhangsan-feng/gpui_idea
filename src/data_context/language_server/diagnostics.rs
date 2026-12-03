use crate::domain::language_server::DocumentDiagnostic;
use std::{collections::HashMap, path::Path, sync::Arc};

#[derive(Default)]
struct PathDiagnostics {
    by_server: HashMap<u64, Vec<DocumentDiagnostic>>,
    merged: Arc<[DocumentDiagnostic]>,
    revision: u64,
}

#[derive(Default)]
pub(super) struct DiagnosticsStore {
    by_path: HashMap<String, PathDiagnostics>,
    next_revision: u64,
}

fn path_key(path: &Path) -> String {
    let raw = path.to_string_lossy();
    #[cfg(windows)]
    {
        let trimmed = raw
            .strip_prefix("\\\\?\\UNC\\")
            .map(|rest| format!("\\\\{rest}"))
            .or_else(|| raw.strip_prefix("\\\\?\\").map(str::to_owned))
            .unwrap_or_else(|| raw.into_owned());
        trimmed.replace('\\', "/").to_ascii_lowercase()
    }
    #[cfg(not(windows))]
    {
        raw.into_owned()
    }
}

fn merge_sorted(by_server: &HashMap<u64, Vec<DocumentDiagnostic>>) -> Arc<[DocumentDiagnostic]> {
    let mut all: Vec<DocumentDiagnostic> = by_server
        .values()
        .flat_map(|items| items.iter().cloned())
        .collect();
    all.sort_by(|left, right| {
        (
            left.start_line,
            left.start_character,
            left.end_line,
            left.end_character,
            left.severity,
        )
            .cmp(&(
                right.start_line,
                right.start_character,
                right.end_line,
                right.end_character,
                right.severity,
            ))
    });
    all.into()
}

impl DiagnosticsStore {
    pub(super) fn publish(
        &mut self,
        server_id: u64,
        path: &Path,
        diagnostics: Vec<DocumentDiagnostic>,
    ) -> Option<u64> {
        let key = path_key(path);
        let entry = self.by_path.entry(key.clone()).or_default();
        let unchanged = if diagnostics.is_empty() {
            !entry.by_server.contains_key(&server_id)
        } else {
            entry.by_server.get(&server_id) == Some(&diagnostics)
        };
        if unchanged {
            return None;
        }
        if diagnostics.is_empty() {
            entry.by_server.remove(&server_id);
        } else {
            entry.by_server.insert(server_id, diagnostics);
        }
        self.next_revision = self.next_revision.wrapping_add(1).max(1);
        let revision = self.next_revision;
        if entry.by_server.is_empty() {
            self.by_path.remove(&key);
        } else {
            entry.merged = merge_sorted(&entry.by_server);
            entry.revision = revision;
        }
        Some(revision)
    }

    pub(super) fn clear_server(&mut self, server_id: u64) -> Option<u64> {
        let mut changed = false;
        let mut empty_keys = Vec::new();
        for (key, entry) in &mut self.by_path {
            if entry.by_server.remove(&server_id).is_some() {
                changed = true;
                if entry.by_server.is_empty() {
                    empty_keys.push(key.clone());
                } else {
                    self.next_revision = self.next_revision.wrapping_add(1).max(1);
                    entry.merged = merge_sorted(&entry.by_server);
                    entry.revision = self.next_revision;
                }
            }
        }
        for key in empty_keys {
            self.by_path.remove(&key);
        }
        if !changed {
            return None;
        }
        self.next_revision = self.next_revision.wrapping_add(1).max(1);
        Some(self.next_revision)
    }

    pub(super) fn clear_path(&mut self, path: &Path) -> Option<u64> {
        let key = path_key(path);
        if self.by_path.remove(&key).is_none() {
            return None;
        }
        self.next_revision = self.next_revision.wrapping_add(1).max(1);
        Some(self.next_revision)
    }

    pub(super) fn for_path(&self, path: &Path) -> (u64, Arc<[DocumentDiagnostic]>) {
        let key = path_key(path);
        self.by_path
            .get(&key)
            .map(|entry| (entry.revision, Arc::clone(&entry.merged)))
            .unwrap_or_else(|| (0, Arc::from([])))
    }
}
