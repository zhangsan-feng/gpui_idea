use super::*;
use crate::domain::language_server::{
    DiagnosticRelatedInfo, DiagnosticSeverity, DiagnosticUpdate, DocumentDiagnostic,
};
use lsp_types::{NumberOrString, PublishDiagnosticsParams};

pub(super) struct DiagnosticServerGuard {
    server_id: u64,
    sender: mpsc::UnboundedSender<DiagnosticUpdate>,
}

impl DiagnosticServerGuard {
    pub(super) fn new(server_id: u64, sender: mpsc::UnboundedSender<DiagnosticUpdate>) -> Self {
        Self { server_id, sender }
    }
}

impl Drop for DiagnosticServerGuard {
    fn drop(&mut self) {
        let _ = self
            .sender
            .send(DiagnosticUpdate::ClearServer(self.server_id));
    }
}

fn map_severity(severity: Option<lsp_types::DiagnosticSeverity>) -> DiagnosticSeverity {
    match severity {
        Some(lsp_types::DiagnosticSeverity::ERROR) | None => DiagnosticSeverity::Error,
        Some(lsp_types::DiagnosticSeverity::WARNING) => DiagnosticSeverity::Warning,
        Some(lsp_types::DiagnosticSeverity::INFORMATION) => DiagnosticSeverity::Information,
        Some(lsp_types::DiagnosticSeverity::HINT) => DiagnosticSeverity::Hint,
        _ => DiagnosticSeverity::Information,
    }
}

pub(super) fn handle_publish_diagnostics(
    server_id: u64,
    message: &Value,
    sender: &mpsc::UnboundedSender<DiagnosticUpdate>,
) {
    let Some(params) = message.get("params").cloned() else {
        return;
    };
    let params: PublishDiagnosticsParams = match serde_json::from_value(params) {
        Ok(params) => params,
        Err(error) => {
            tracing::debug!(server_id, %error, "Failed to parse LSP publishDiagnostics");
            return;
        }
    };
    let Ok(parsed_uri) = url::Url::parse(params.uri.as_str()) else {
        return;
    };
    let Ok(path) = parsed_uri.to_file_path() else {
        return;
    };
    let diagnostics: Vec<DocumentDiagnostic> = params
        .diagnostics
        .into_iter()
        .take(2_000)
        .map(|item| {
            let code = item.code.map(|code| match code {
                NumberOrString::Number(number) => number.to_string(),
                NumberOrString::String(text) => text,
            });
            let related = item
                .related_information
                .unwrap_or_default()
                .into_iter()
                .take(8)
                .map(|info| {
                    let path = url::Url::parse(info.location.uri.as_str())
                        .ok()
                        .and_then(|uri| uri.to_file_path().ok());
                    DiagnosticRelatedInfo {
                        path,
                        line: info.location.range.start.line,
                        character: info.location.range.start.character,
                        message: info.message,
                    }
                })
                .collect();
            DocumentDiagnostic {
                start_line: item.range.start.line,
                start_character: item.range.start.character,
                end_line: item.range.end.line,
                end_character: item.range.end.character,
                severity: map_severity(item.severity),
                code,
                source: item.source,
                message: item.message,
                related,
            }
        })
        .collect();
    tracing::debug!(
        server_id,
        path = %path.display(),
        count = diagnostics.len(),
        "LSP diagnostics published"
    );
    let _ = sender.send(DiagnosticUpdate::Publish {
        server_id,
        path,
        diagnostics,
    });
}

impl Session {
    pub(in crate::infrastructure::language_server) async fn sync_for_diagnostics(
        &mut self,
        path: PathBuf,
        text: String,
        language: &'static str,
    ) -> Result<()> {
        self.sync_document(path, text, language).await
    }

    pub(in crate::infrastructure::language_server) async fn did_save(
        &mut self,
        path: PathBuf,
        text: String,
        language: &'static str,
    ) -> Result<()> {
        self.sync_document(path.clone(), text.clone(), language)
            .await?;
        let document_uri = uri(&path)?;
        let params = if self.save_include_text {
            json!({"textDocument": {"uri": document_uri}, "text": text})
        } else {
            json!({"textDocument": {"uri": document_uri}})
        };
        tracing::debug!(path = %path.display(), "LSP textDocument/didSave sent");
        self.notify("textDocument/didSave", params).await
    }
}
