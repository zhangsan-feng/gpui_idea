use super::DocumentContext;
use crate::domain::document::{DocumentDataContextSnapshot, TextEncoding};
use anyhow::{Result, bail};
use ropey::Rope;
use std::{path::Path, sync::Arc};

impl DocumentContext {
    pub(crate) fn snapshots(&self) -> Vec<Arc<DocumentDataContextSnapshot>> {
        self.documents
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .values()
            .cloned()
            .collect()
    }

    // Recheck under the lock: the user may have edited while disk IO was running.
    pub(crate) fn refresh_from_disk_silent(
        &self,
        expected: &DocumentDataContextSnapshot,
        loaded: DocumentDataContextSnapshot,
    ) -> bool {
        {
            let mut documents = self
                .documents
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let Some(current) = documents.get(&loaded.path) else {
                return false;
            };
            if current.saving
                || current.disk_bytes != expected.disk_bytes
                || (!current.dirty() && current.revision != expected.revision)
            {
                return false;
            }
            if current.disk_bytes == loaded.disk_bytes {
                // Clear a stale reload error when a removed/unreadable file returns.
                if current.save_error.is_none() {
                    return false;
                }
                let mut next = (**current).clone();
                next.save_error = None;
                documents.insert(next.path.clone(), Arc::new(next));
                drop(documents);
                return true;
            }
            let mut next = (**current).clone();
            // External file changes are authoritative: reload even when the
            // editor has local edits, instead of leaving a paused-save conflict.
            let replaced_local_edits = current.dirty();
            next.saved_text = loaded.text.clone();
            next.text = loaded.text;
            next.disk_bytes = loaded.disk_bytes;
            next.format = loaded.format;
            next.encoding_override = loaded.encoding_override;
            next.revision += 1;
            next.saved_revision = next.revision;
            next.formatted_revision = None;
            next.save_error = None;
            tracing::debug!(path = %loaded.path.display(), revision = next.revision,
                replaced_local_edits, "document automatically reloaded from disk");
            documents.insert(next.path.clone(), Arc::new(next));
        }
        true
    }

    pub(crate) fn disk_refresh_failed_silent(
        &self,
        expected: &DocumentDataContextSnapshot,
        message: String,
    ) -> bool {
        let path = &expected.path;
        {
            let mut documents = self
                .documents
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let Some(current) = documents.get(path) else {
                return false;
            };
            if current.saving
                || current.revision != expected.revision
                || current.disk_bytes != expected.disk_bytes
                || current.save_error.as_ref() == Some(&message)
            {
                return false;
            }
            let mut next = (**current).clone();
            next.save_error = Some(message);
            documents.insert(path.to_owned(), Arc::new(next));
        }
        true
    }
    pub(crate) fn release_clean(&self, path: &Path) -> bool {
        let removed = self.release_clean_silent(path);
        if removed {
            self.notify();
        }
        removed
    }

    pub(crate) fn discard(&self, path: &Path) -> bool {
        let removed = self
            .documents
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(path)
            .is_some();
        if removed {
            self.notify();
        }
        removed
    }
    pub(crate) fn release_clean_silent(&self, path: &Path) -> bool {
        let removed = {
            let mut documents = self
                .documents
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            if !documents
                .get(path)
                .is_some_and(|document| !document.dirty() && !document.saving)
            {
                return false;
            }
            documents.remove(path).is_some()
        };
        removed
    }
    pub fn snapshot(&self, path: &Path) -> Option<Arc<DocumentDataContextSnapshot>> {
        self.documents
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get(path)
            .cloned()
    }
    pub fn dirty_documents(&self) -> Vec<Arc<DocumentDataContextSnapshot>> {
        self.documents
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .values()
            .filter(|doc| doc.dirty())
            .cloned()
            .collect()
    }
    pub fn has_pending_save(&self) -> bool {
        self.documents
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .values()
            .any(|doc| doc.saving)
    }
    pub(crate) fn insert(
        &self,
        document: DocumentDataContextSnapshot,
    ) -> Arc<DocumentDataContextSnapshot> {
        let snapshot = {
            let mut documents = self
                .documents
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            documents
                .entry(document.path.clone())
                .or_insert_with(|| Arc::new(document))
                .clone()
        };
        self.notify();
        snapshot
    }
    pub(crate) fn replace_for_encoding(
        &self,
        expected: Option<&Arc<DocumentDataContextSnapshot>>,
        mut loaded: DocumentDataContextSnapshot,
    ) -> Result<Arc<DocumentDataContextSnapshot>> {
        let snapshot = {
            let mut documents = self
                .documents
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            match (documents.get(&loaded.path), expected) {
                (Some(current), Some(expected)) if Arc::ptr_eq(current, expected) => {
                    loaded.revision = current.revision + 1;
                    loaded.saved_revision = loaded.revision;
                }
                (None, None) => {}
                _ => bail!("文件状态已变化，请重试重新打开"),
            }
            let snapshot = Arc::new(loaded);
            documents.insert(snapshot.path.clone(), snapshot.clone());
            snapshot
        };
        self.notify();
        Ok(snapshot)
    }
    pub(crate) fn edit(&self, path: &Path, text: Rope, changed: bool) -> Result<()> {
        self.modify(path, |doc| {
            if doc.text == text {
                return Ok(());
            }
            let was_dirty = doc.dirty();
            doc.text = text;
            if changed {
                doc.revision += 1;
            }
            if !doc.dirty() {
                doc.saved_revision = doc.revision;
                if was_dirty {
                    tracing::debug!(path = %path.display(), revision = doc.revision, saving = doc.saving, "document content restored to saved baseline; save not needed");
                }
            }
            Ok(())
        })?;
        Ok(())
    }
    pub(crate) fn attach_buffer(&self, path: &Path, text: Rope, revision: u64) -> Result<()> {
        self.modify(path, |doc| {
            if doc.revision == revision {
                doc.text = text;
            }
            Ok(())
        })?;
        Ok(())
    }
    pub(crate) fn set_autosave_paused(&self, paused: bool) {
        // Serialize with begin_save so close checks cannot miss an auto-save start.
        let _documents = self
            .documents
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        self.autosave_paused
            .store(paused, std::sync::atomic::Ordering::Release);
    }

    pub(crate) fn autosave_paused(&self) -> bool {
        self.autosave_paused
            .load(std::sync::atomic::Ordering::Acquire)
    }

    pub(crate) fn begin_save(
        &self,
        path: &Path,
        automatic: bool,
        formatted: Option<(u64, Rope)>,
        encoding: Option<TextEncoding>,
    ) -> Result<Option<Arc<DocumentDataContextSnapshot>>> {
        let snapshot = {
            let mut documents = self
                .documents
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let current = documents
                .get(path)
                .ok_or_else(|| anyhow::anyhow!("文件尚未打开"))?;
            if automatic
                && (self.autosave_paused()
                    || current.saving
                    || current.save_error.is_some()
                    || !current.dirty())
            {
                return Ok(None);
            }
            if current.saving {
                bail!("文件正在保存，请稍后再试");
            }
            let conversion = encoding.filter(|target| *target != current.format.encoding);
            if !current.dirty() && conversion.is_none() {
                tracing::debug!(path = %path.display(), "document save skipped: content unchanged");
                return Ok(None);
            }
            let mut next = (**current).clone();
            next.saving = true;
            if let Some((revision, text)) = formatted {
                if current.revision == revision && current.text != text {
                    next.text = text;
                    next.revision += 1;
                    next.formatted_revision = Some(next.revision);
                    tracing::debug!(path = %path.display(), revision = next.revision, "LSP formatting applied before save");
                } else if current.revision != revision {
                    tracing::debug!(path = %path.display(), revision, current_revision = current.revision, "stale formatting discarded");
                }
            }
            if conversion.is_none() {
                next.save_error = None;
            }
            // Formatting may restore the exact text already on disk.
            next.saving = next.dirty() || conversion.is_some();
            let next = Arc::new(next);
            documents.insert(path.to_owned(), next.clone());
            if let Some(encoding) = conversion {
                let mut write = (*next).clone();
                write.format.encoding = encoding;
                write.encoding_override = Some(encoding.codec);
                Some(Arc::new(write))
            } else {
                next.saving.then_some(next)
            }
        };
        self.notify();
        Ok(snapshot)
    }
    pub(crate) fn finish_save(
        &self,
        saved: &DocumentDataContextSnapshot,
        result: Result<Arc<[u8]>>,
    ) -> Result<()> {
        self.modify(&saved.path, |doc| {
            doc.saving = false;
            match result {
                Ok(bytes) => {
                    doc.disk_bytes = bytes;
                    // The completed write belongs to its captured buffer, even
                    // when newer edits or undo arrived while IO was running.
                    doc.saved_text = saved.text.clone();
                    doc.saved_revision = saved.revision;
                    doc.format = saved.format;
                    doc.encoding_override = saved.encoding_override;
                    doc.save_error = None;
                }
                Err(error) if doc.format.encoding == saved.format.encoding => {
                    doc.save_error = Some(format!("{error:#}"));
                }
                Err(_) => {}
            }
            Ok(())
        })?;
        Ok(())
    }
}
