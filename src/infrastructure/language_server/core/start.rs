use super::super::inventory;
use super::*;

impl Session {
    pub(in crate::infrastructure::language_server) async fn start(
        root: &Path,
        family: &str,
        status: crate::infrastructure::language_server::status::SessionStatus,
        inventory: watch::Sender<Vec<crate::domain::language_server::LanguageServerInfo>>,
        diagnostics: mpsc::UnboundedSender<crate::domain::language_server::DiagnosticUpdate>,
        stopping: Arc<AtomicBool>,
    ) -> Result<Self> {
        // PATH lookup and launcher inspection perform filesystem IO off the GUI thread.
        let root_path = root.to_owned();
        let family_name = family.to_owned();
        let mut registration = inventory::Registration::new(inventory.clone(), root, family, None);
        let server_id = registration.id;
        let preparation = super::super::managed::InstallContext::new(
            status.clone(),
            stopping,
            inventory.clone(),
            server_id,
        )
        .for_launch();
        let prepared = tokio::task::spawn_blocking(move || {
            launch::spawn(&root_path, &family_name, &preparation)
        })
        .await
        .context("语言服务准备任务失败")
        .and_then(|result| result);
        let (mut child, _installed_version, version_program) = match prepared {
            Ok(prepared) => prepared,
            Err(error) => {
                registration.failed(&error);
                return Err(error);
            }
        };
        let mut stdin = child.stdin.take().context("语言服务器 stdin 不可用")?;
        let (input, mut writes) = mpsc::unbounded_channel::<(Value, oneshot::Sender<Result<()>>)>();
        let writer = tokio::spawn(async move {
            while let Some((message, response)) = writes.recv().await {
                let result = write_message(&mut stdin, message).await;
                let failed = result.is_err();
                let _ = response.send(result);
                if failed {
                    break;
                }
            }
        });
        let stdout = child.stdout.take().context("语言服务器 stdout 不可用")?;
        let stderr_pipe = child.stderr.take().context("语言服务器 stderr 不可用")?;
        let (sender, messages) = mpsc::channel(32);
        let (runtime, readiness) = runtime::Runtime::new(
            family == "rust",
            status.clone(),
            inventory.clone(),
            server_id,
        );
        let reader_input = input.clone();
        let reader_runtime = runtime.clone();
        let root_uri = uri(root)?;
        let workspace_folders = json!([{"uri": root_uri, "name": root.file_name().unwrap_or_default().to_string_lossy()}]);
        let reader_workspace_folders = workspace_folders.clone();
        let reader_diagnostics = diagnostics.clone();
        let reader = tokio::spawn(async move {
            let _registration = registration;
            let _diagnostic_guard =
                diagnostics::DiagnosticServerGuard::new(server_id, reader_diagnostics.clone());
            let mut stdout = BufReader::new(stdout);
            loop {
                let result = read_message(&mut stdout).await;
                match result {
                    Ok(message) if message.get("method").is_some() => {
                        if message.get("id").is_some() {
                            if let Err(error) = answer_server_request(
                                &reader_input,
                                &message,
                                &reader_workspace_folders,
                            )
                            .await
                            {
                                reader_runtime.failed(error.to_string());
                                let _ = sender.send(Err(error)).await;
                                break;
                            }
                        } else if message.get("method").and_then(Value::as_str)
                            == Some("textDocument/publishDiagnostics")
                        {
                            diagnostics::handle_publish_diagnostics(
                                server_id,
                                &message,
                                &reader_diagnostics,
                            );
                        } else if matches!(
                            message.get("method").and_then(Value::as_str),
                            Some("window/logMessage" | "window/showMessage")
                        ) {
                            if let Some(text) =
                                message.pointer("/params/message").and_then(Value::as_str)
                            {
                                tracing::debug!(message = text, "LSP server notification");
                            }
                        }
                        reader_runtime.notification(&message);
                    }
                    Ok(message) => {
                        if sender.send(Ok(message)).await.is_err() {
                            break;
                        }
                    }
                    Err(error) => {
                        reader_runtime.failed(error.to_string());
                        let _ = sender.send(Err(error)).await;
                        break;
                    }
                }
            }
        });
        let stderr_family = family.to_owned();
        let stderr = tokio::spawn(async move {
            let mut reader = BufReader::new(stderr_pipe);
            let mut buffer = [0u8; 4096];
            loop {
                match reader.read(&mut buffer).await {
                    Ok(0) | Err(_) => break,
                    Ok(length) => {
                        tracing::debug!(language = stderr_family, message = %String::from_utf8_lossy(&buffer[..length]), "Language server stderr")
                    }
                }
            }
        });
        let mut session = Self {
            child,
            input,
            messages,
            reader,
            writer,
            stderr,
            sequence: 0,
            sync_kind: 1,
            save_include_text: false,
            completion_supported: false,
            completion_resolve_supported: false,
            server_id,
            definition_supported: false,
            type_definition_supported: false,
            hover_supported: false,
            highlight_supported: false,
            formatting_supported: false,
            file_run_supported: false,
            documents: HashMap::new(),
            readiness,
            rust: family == "rust",
            diagnosed: false,
            runtime,
            warmed: HashSet::new(),
            watched_files: Arc::default(),
        };
        let initialization_options = configuration::initialization_options(family, root);
        let initialized = session
            .request(
                "initialize",
                json!({
                    "processId": std::process::id(), "clientInfo": {"name":"gpui-idea"},
                    "rootUri": root_uri, "workspaceFolders": workspace_folders,
                    "capabilities": {
                        "general":{"positionEncodings":["utf-16"]},
                        "workspace":{"configuration":true,"workspaceFolders":true,
                            "didChangeWatchedFiles":{"dynamicRegistration":true}},
                        "textDocument":{
                            "completion":{"completionItem":{"snippetSupport":true,"insertReplaceSupport":true,
                                "resolveSupport":{"properties":["additionalTextEdits","documentation"]}}},
                            "definition":{"linkSupport":true},
                            "typeDefinition":{"linkSupport":true},
                            "hover":{"contentFormat":["markdown","plaintext"]},
                            "synchronization":{"didSave":true},
                            "formatting":{"dynamicRegistration":false},
                            "documentHighlight":{"dynamicRegistration":false},
                            "publishDiagnostics":{
                                "relatedInformation":true,
                                "versionSupport":true,
                                "codeDescriptionSupport":true,
                                "tagSupport":{"valueSet":[1,2]}
                            },
                            "semanticTokens":{
                                "requests":{"full":true},"formats":["relative"],
                                "tokenTypes":["namespace","type","struct","variable","function","method","macro","keyword","comment","string","number","operator"],
                                "tokenModifiers":[]
                            }
                        },
                        "window":{"workDoneProgress":true},
                        "experimental":{"serverStatusNotification":true}
                    },
                    "initializationOptions": initialization_options
                }),
            )
            .await;
        let capabilities = match initialized {
            Ok(value) => value,
            Err(error) => {
                session.stop().await;
                return Err(error.context(format!("初始化 {family} 语言服务失败")));
            }
        };
        if let Some(encoding) = capabilities
            .pointer("/capabilities/positionEncoding")
            .and_then(Value::as_str)
        {
            if encoding != "utf-16" {
                session.stop().await;
                bail!("语言服务器未协商 UTF-16 位置编码：{encoding}");
            }
        }
        session.sync_kind = capabilities
            .pointer("/capabilities/textDocumentSync/change")
            .or_else(|| capabilities.pointer("/capabilities/textDocumentSync"))
            .and_then(Value::as_u64)
            .unwrap_or(0);
        session.save_include_text = capabilities
            .pointer("/capabilities/textDocumentSync/save/includeText")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let supports = |name: &str| {
            capabilities["capabilities"]
                .get(name)
                .is_some_and(|value| value == &Value::Bool(true) || value.is_object())
        };
        session.completion_supported = supports("completionProvider");
        session.completion_resolve_supported = capabilities
            .pointer("/capabilities/completionProvider/resolveProvider")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        session.definition_supported = supports("definitionProvider");
        session.type_definition_supported = supports("typeDefinitionProvider");
        session.hover_supported = supports("hoverProvider");
        session.highlight_supported = supports("documentHighlightProvider");
        session.formatting_supported = supports("documentFormattingProvider");
        session.file_run_supported = super::super::languages::get(family)?
            .file_run
            .as_ref()
            .and_then(|support| support.server.as_ref())
            .is_some_and(|server| {
                capabilities
                    .pointer(server.capability)
                    .is_some_and(|value| !value.is_null() && value != &Value::Bool(false))
            });
        tracing::info!(target: "gpui_idea::infrastructure::language_server::manager", family,
            server_file_run = session.file_run_supported, "LSP file run capability negotiated");
        tracing::debug!(
            family,
            completion = session.completion_supported,
            definition = session.definition_supported,
            document_highlight = session.highlight_supported,
            formatting = session.formatting_supported,
            sync_kind = session.sync_kind,
            "LSP capabilities negotiated"
        );
        session.notify("initialized", json!({})).await?;
        if family != "rust" {
            session
                .notify(
                    "workspace/didChangeConfiguration",
                    json!({"settings": configuration::settings()}),
                )
                .await?;
        }
        session.runtime.initialized();
        let version = inventory::reported_version(&capabilities, family);
        let needs_version_query = version.is_none();
        inventory::initialized(&inventory, server_id, &capabilities, version);
        if needs_version_query {
            if let Some(program) = version_program {
                let argument = super::super::languages::get(family)?
                    .native_version
                    .unwrap_or("--version");
                tokio::spawn(async move {
                    if let Some(version) = launch::native_version(program, argument).await {
                        inventory.send_modify(|servers| {
                            if let Some(server) =
                                servers.iter_mut().find(|server| server.id == server_id)
                            {
                                server.version = Some(version);
                            }
                        });
                    }
                });
            }
        }
        Ok(session)
    }
}
