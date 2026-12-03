use super::*;
use lsp_types::{GotoDefinitionResponse, Hover, Location, Position};

impl Session {
    pub(in crate::infrastructure::language_server) async fn hover(
        &mut self,
        path: &Path,
        text: String,
        position: Position,
        language: &str,
    ) -> Result<Option<(Hover, Option<Hover>)>> {
        if !self.hover_supported {
            return Ok(None);
        }
        self.sync_document(path.to_owned(), text, language).await?;
        if self.rust && self.readiness.borrow().busy() {
            return Ok(None);
        }
        let primary = self.request_hover(&uri(path)?, position).await?;
        let Some(primary) = primary else {
            return Ok(None);
        };
        let type_hover = if self.type_definition_supported && should_expand_type_fields(&primary) {
            tokio::time::timeout(
                Duration::from_millis(800),
                self.request_type_definition_hover(path, position),
            )
            .await
            .ok()
            .and_then(Result::ok)
            .flatten()
        } else {
            None
        };
        Ok(Some((primary, type_hover)))
    }

    async fn request_hover(&mut self, document_uri: &str, position: Position) -> Result<Option<Hover>> {
        let params = json!({"textDocument": {"uri": document_uri}, "position": position});
        let mut attempts = 0;
        let value = loop {
            match self.request("textDocument/hover", params.clone()).await {
                Ok(value) => break value,
                Err(error)
                    if error
                        .downcast_ref::<LspResponseError>()
                        .is_some_and(|error| matches!(error.code, -32800 | -32801 | -32802))
                        && attempts < 1 =>
                {
                    attempts += 1;
                    tokio::time::sleep(Duration::from_millis(80)).await;
                }
                Err(error) => return Err(error),
            }
        };
        if value.is_null() {
            return Ok(None);
        }
        serde_json::from_value(value).context("无法解析悬停文档响应")
    }

    async fn request_type_definition_hover(
        &mut self,
        path: &Path,
        position: Position,
    ) -> Result<Option<Hover>> {
        let params = json!({"textDocument": {"uri": uri(path)?}, "position": position});
        let value = self.request("textDocument/typeDefinition", params).await?;
        if value.is_null() {
            return Ok(None);
        }
        let response: GotoDefinitionResponse = serde_json::from_value(value)?;
        let location = match response {
            GotoDefinitionResponse::Scalar(location) => Some(location),
            GotoDefinitionResponse::Array(locations) => locations.into_iter().next(),
            GotoDefinitionResponse::Link(links) => links.into_iter().next().map(|link| Location {
                uri: link.target_uri,
                range: link.target_selection_range,
            }),
        };
        let Some(location) = location else {
            return Ok(None);
        };
        if !location
            .uri
            .scheme()
            .is_some_and(|scheme| scheme.as_str() == "file")
        {
            return Ok(None);
        }
        self.request_hover(location.uri.as_str(), location.range.start)
            .await
    }
}

fn should_expand_type_fields(hover: &Hover) -> bool {
    let text = match &hover.contents {
        lsp_types::HoverContents::Scalar(scalar) => match scalar {
            lsp_types::MarkedString::String(s) => s.as_str(),
            lsp_types::MarkedString::LanguageString(ls) => ls.value.as_str(),
        },
        lsp_types::HoverContents::Markup(markup) => markup.value.as_str(),
        lsp_types::HoverContents::Array(items) => match items.first() {
            Some(lsp_types::MarkedString::String(s)) => s.as_str(),
            Some(lsp_types::MarkedString::LanguageString(ls)) => ls.value.as_str(),
            None => return false,
        },
    };
    !text.contains('{') && text.len() < 400
}
