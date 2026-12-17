use super::protocol::{
    CognitiveChatReply, CognitiveMessage, MAX_FRAME_BYTES, build_fingerprint, schema_version,
};
use crate::config::app_paths::AppPaths;
use crate::domains::agent_cognitive::contracts::CognitiveRequestContext;
use crate::domains::agent_cognitive::local_symbolic::{
    KnowledgeRegistry, KnowledgeStore, answer as answer_symbolically,
};
use crate::domains::model_gateway::providers::LlmProvider;
use crate::domains::model_gateway::providers::types::TokenUsage;
use serde::de::DeserializeOwned;
use std::collections::HashMap;
use std::io;
use std::sync::Arc;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

type ChatCompletion = (CognitiveRequestContext, Result<CognitiveChatReply, String>);
const MAX_ACTIVE_REQUESTS: usize = 8;

enum CognitiveOperation {
    WithTools(Option<serde_json::Value>),
    Raw,
}

pub async fn run_stdio() -> Result<(), String> {
    let stdin = tokio::io::stdin();
    let mut reader = BufReader::new(stdin);
    let hello = read_message::<CognitiveMessage>(&mut reader)
        .await
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "missing parent handshake".to_string())?;
    let (runtime_instance_id, parent_build) = match hello {
        CognitiveMessage::ParentHello {
            schema_version: version,
            build_fingerprint,
            runtime_instance_id,
            ..
        } if version == schema_version() => (runtime_instance_id, build_fingerprint),
        _ => return Err("invalid parent handshake".into()),
    };
    if parent_build != build_fingerprint() || runtime_instance_id.trim().is_empty() {
        return Err("parent and cognitive build fingerprints differ".into());
    }

    let mut stdout = tokio::io::stdout();
    write_message(
        &mut stdout,
        &CognitiveMessage::ChildReady {
            schema_version: schema_version(),
            build_fingerprint: build_fingerprint(),
            runtime_instance_id: runtime_instance_id.clone(),
            child_pid: std::process::id(),
            role: "cognitive".into(),
        },
    )
    .await
    .map_err(|error| error.to_string())?;

    let loaded = KnowledgeStore::from_app_paths(&AppPaths::new()).load_active();
    if let Some(warning) = loaded.warning {
        tracing::warn!(%warning, "using built-in symbolic knowledge");
    }
    serve_requests(
        reader,
        stdout,
        runtime_instance_id,
        Arc::new(loaded.registry),
    )
    .await
}

async fn serve_requests<R, W>(
    mut reader: R,
    mut stdout: W,
    runtime_instance_id: String,
    knowledge: Arc<KnowledgeRegistry>,
) -> Result<(), String>
where
    R: AsyncBufRead + Unpin + Send + 'static,
    W: AsyncWrite + Unpin,
{
    let (request_tx, mut requests) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        loop {
            let result = read_message::<CognitiveMessage>(&mut reader).await;
            match result {
                Ok(Some(message)) => {
                    if request_tx.send(Ok(message)).is_err() {
                        break;
                    }
                }
                Ok(None) => {
                    let _ = request_tx.send(Err("parent closed IPC".into()));
                    break;
                }
                Err(error) => {
                    let _ = request_tx.send(Err(error.to_string()));
                    break;
                }
            }
        }
    });

    let (completion_tx, mut completions) = mpsc::unbounded_channel::<ChatCompletion>();
    let mut active = HashMap::<String, JoinHandle<()>>::new();
    loop {
        tokio::select! {
            request = requests.recv() => match request {
                Some(Ok(CognitiveMessage::Shutdown)) => {
                    for (_, handle) in active.drain() {
                        handle.abort();
                    }
                    return Ok(());
                }
                Some(Ok(CognitiveMessage::ParentHeartbeat { runtime_instance_id: id }))
                    if id == runtime_instance_id => write_message(
                        &mut stdout,
                        &CognitiveMessage::ChildHeartbeat {
                            runtime_instance_id: runtime_instance_id.clone(),
                            child_pid: std::process::id(),
                        },
                    ).await.map_err(|error| error.to_string())?,
                Some(Ok(CognitiveMessage::ParentHeartbeat { .. })) => {
                    return Err("heartbeat runtime identity mismatch".into());
                }
                Some(Ok(message)) => handle_request(
                    message,
                    &runtime_instance_id,
                    knowledge.clone(),
                    &completion_tx,
                    &mut active,
                ),
                Some(Err(error)) => return Err(error),
                None => return Err("IPC request reader stopped".into()),
            },
            completed = completions.recv() => match completed {
                Some((context, result)) => {
                    active.remove(&context.request_id);
                    write_message(
                        &mut stdout,
                        &CognitiveMessage::ChatWithToolsResult { context, result },
                    ).await.map_err(|error| error.to_string())?;
                }
                None => return Err("cognitive completion channel closed".into()),
            }
        }
    }
}

fn handle_request(
    message: CognitiveMessage,
    runtime_instance_id: &str,
    knowledge: Arc<KnowledgeRegistry>,
    completion_tx: &mpsc::UnboundedSender<ChatCompletion>,
    active: &mut HashMap<String, JoinHandle<()>>,
) {
    match message {
        CognitiveMessage::ChatWithTools {
            context,
            model_override,
            purpose,
            temperature,
            messages,
            system,
            tools,
        } => start_chat(
            context,
            runtime_instance_id,
            model_override,
            purpose,
            temperature,
            messages,
            system,
            CognitiveOperation::WithTools(tools),
            knowledge,
            completion_tx,
            active,
        ),
        CognitiveMessage::ChatRaw {
            context,
            model_override,
            purpose,
            temperature,
            messages,
            system,
        } => start_chat(
            context,
            runtime_instance_id,
            model_override,
            purpose,
            temperature,
            messages,
            system,
            CognitiveOperation::Raw,
            knowledge,
            completion_tx,
            active,
        ),
        CognitiveMessage::Cancel { request_id, .. } => {
            if let Some(handle) = active.remove(&request_id) {
                handle.abort();
            }
        }
        _ => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn start_chat(
    context: CognitiveRequestContext,
    runtime_instance_id: &str,
    model_override: Option<String>,
    purpose: Option<String>,
    temperature: f64,
    messages: Vec<serde_json::Value>,
    system: Option<String>,
    operation: CognitiveOperation,
    knowledge: Arc<KnowledgeRegistry>,
    completion_tx: &mpsc::UnboundedSender<ChatCompletion>,
    active: &mut HashMap<String, JoinHandle<()>>,
) {
    if let Err(error) = validate_request(&context, runtime_instance_id, temperature) {
        let _ = completion_tx.send((context, Err(error)));
        return;
    }
    let request_id = context.request_id.clone();
    if active.contains_key(&request_id) {
        let _ = completion_tx.send((context, Err("duplicate cognitive request id".into())));
        return;
    }
    if active.len() >= MAX_ACTIVE_REQUESTS {
        let _ = completion_tx.send((
            context,
            Err("cognitive process is at its request limit".into()),
        ));
        return;
    }
    let tx = completion_tx.clone();
    let handle = tokio::spawn(async move {
        let result = route_chat(
            operation,
            messages,
            system,
            &knowledge,
            move |operation, messages, system| async move {
                let mut provider =
                    LlmProvider::with_model_override(reqwest::Client::new(), model_override);
                if let Some(purpose) = purpose {
                    provider = provider.with_purpose(purpose);
                }
                provider.set_temperature(temperature);
                match operation {
                    CognitiveOperation::WithTools(tools) => provider
                        .chat_with_tools(messages, system.as_deref(), tools)
                        .await
                        .map(|(message, usage)| CognitiveChatReply { message, usage }),
                    CognitiveOperation::Raw => provider
                        .chat_raw(messages, system.as_deref())
                        .await
                        .map(|(content, usage)| CognitiveChatReply {
                            message: serde_json::json!({"content": content}),
                            usage,
                        }),
                }
            },
        )
        .await;
        let _ = tx.send((context, result));
    });
    active.insert(request_id, handle);
}

async fn route_chat<F, Fut>(
    operation: CognitiveOperation,
    messages: Vec<serde_json::Value>,
    system: Option<String>,
    knowledge: &KnowledgeRegistry,
    provider: F,
) -> Result<CognitiveChatReply, String>
where
    F: FnOnce(CognitiveOperation, Vec<serde_json::Value>, Option<String>) -> Fut + Send,
    Fut: std::future::Future<Output = Result<CognitiveChatReply, String>> + Send,
{
    if matches!(&operation, CognitiveOperation::Raw) {
        if let Some(input) = last_user_text(&messages) {
            match answer_symbolically(knowledge, &input)? {
                Some(local) => {
                    return Ok(CognitiveChatReply {
                        message: serde_json::json!({
                            "content": local.content,
                            "local_reasoning": local.evidence,
                        }),
                        usage: TokenUsage::default(),
                    });
                }
                None => {}
            }
        }
    }
    provider(operation, messages, system).await
}

fn last_user_text(messages: &[serde_json::Value]) -> Option<String> {
    for message in messages.iter().rev() {
        if message.get("role").and_then(serde_json::Value::as_str) != Some("user") {
            continue;
        }
        let content = message.get("content")?;
        if let Some(text) = content.as_str() {
            return Some(text.to_string());
        }
        if let Some(parts) = content.as_array() {
            let text = parts
                .iter()
                .filter(|part| part.get("type").and_then(serde_json::Value::as_str) == Some("text"))
                .filter_map(|part| part.get("text").and_then(serde_json::Value::as_str))
                .collect::<Vec<_>>()
                .join("");
            if !text.is_empty() {
                return Some(text);
            }
        }
        return None;
    }
    None
}

fn validate_request(
    context: &CognitiveRequestContext,
    runtime_instance_id: &str,
    temperature: f64,
) -> Result<(), String> {
    if context.schema_version != schema_version()
        || context.runtime_instance_id != runtime_instance_id
        || context.build_fingerprint != build_fingerprint()
        || context.request_id.is_empty()
        || context.cancellation_id.is_empty()
        || context.idempotency_key.is_empty()
        || !temperature.is_finite()
        || !(0.0..=2.0).contains(&temperature)
    {
        return Err("invalid or incompatible cognitive request".into());
    }
    let deadline = chrono::DateTime::parse_from_rfc3339(&context.deadline_at)
        .map_err(|_| "invalid cognitive request deadline".to_string())?;
    if deadline <= chrono::Utc::now() {
        return Err("cognitive request deadline expired".into());
    }
    Ok(())
}

#[cfg(test)]
mod local_symbolic_tests {
    use super::*;
    use crate::domains::agent_cognitive::local_symbolic::{
        KNOWLEDGE_SCHEMA_VERSION, KnowledgePackage, KnowledgeSource, LexemeLevel, LexemeSense,
        PackageDependency, built_in_packages, built_in_registry,
    };
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[tokio::test]
    async fn supported_calculation_returns_before_the_provider() {
        let calls = Arc::new(AtomicUsize::new(0));
        let provider_calls = calls.clone();
        let registry = built_in_registry().unwrap();
        let messages = vec![serde_json::json!({
            "role": "user",
            "content": "帮我计算一下1+1等于几"
        })];
        let reply = route_chat(
            CognitiveOperation::Raw,
            messages,
            None,
            &registry,
            move |_, _, _| async move {
                provider_calls.fetch_add(1, Ordering::SeqCst);
                Err("provider must not run for a proven local request".into())
            },
        )
        .await
        .unwrap();

        assert_eq!(calls.load(Ordering::SeqCst), 0);
        assert!(
            reply.message["content"]
                .as_str()
                .unwrap()
                .contains("1 + 1 = 2")
        );
        assert_eq!(reply.message["local_reasoning"]["result"], 2);
        assert_eq!(reply.usage.prompt_tokens, 0);
    }

    #[tokio::test]
    async fn supported_relation_query_returns_before_the_provider() {
        let calls = Arc::new(AtomicUsize::new(0));
        let provider_calls = calls.clone();
        let registry = built_in_registry().unwrap();
        let reply = route_chat(
            CognitiveOperation::Raw,
            vec![serde_json::json!({
                "role": "user",
                "content": "苏格拉底会死亡吗"
            })],
            None,
            &registry,
            move |_, _, _| async move {
                provider_calls.fetch_add(1, Ordering::SeqCst);
                Err("provider must not run for a proven local relation".into())
            },
        )
        .await
        .unwrap();

        assert_eq!(calls.load(Ordering::SeqCst), 0);
        assert!(
            reply.message["content"]
                .as_str()
                .unwrap()
                .contains("苏格拉底会死亡")
        );
        assert_eq!(reply.message["local_reasoning"]["status"], "true");
        assert_eq!(reply.usage.prompt_tokens, 0);
    }

    #[tokio::test]
    async fn unregistered_relation_entity_keeps_the_provider_route() {
        let calls = Arc::new(AtomicUsize::new(0));
        let provider_calls = calls.clone();
        let registry = built_in_registry().unwrap();
        let reply = route_chat(
            CognitiveOperation::Raw,
            vec![serde_json::json!({
                "role": "user",
                "content": "柏拉图会死亡吗"
            })],
            None,
            &registry,
            move |_, _, _| async move {
                provider_calls.fetch_add(1, Ordering::SeqCst);
                Ok(CognitiveChatReply {
                    message: serde_json::json!({"content":"provider handled unknown entity"}),
                    usage: TokenUsage::default(),
                })
            },
        )
        .await
        .unwrap();

        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(reply.message["content"], "provider handled unknown entity");
        assert!(reply.message.get("local_reasoning").is_none());
    }

    #[tokio::test]
    async fn unsupported_text_keeps_the_existing_provider_route() {
        let calls = Arc::new(AtomicUsize::new(0));
        let provider_calls = calls.clone();
        let registry = built_in_registry().unwrap();
        let reply = route_chat(
            CognitiveOperation::Raw,
            vec![serde_json::json!({"role":"user","content":"hello there"})],
            None,
            &registry,
            move |_, _, _| async move {
                provider_calls.fetch_add(1, Ordering::SeqCst);
                Ok(CognitiveChatReply {
                    message: serde_json::json!({"content":"model reply"}),
                    usage: TokenUsage::default(),
                })
            },
        )
        .await
        .unwrap();

        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(reply.message["content"], "model reply");
        assert!(reply.message.get("local_reasoning").is_none());
    }

    #[tokio::test]
    async fn ambiguous_local_sense_abstains_and_keeps_the_provider_route() {
        let mut packages = built_in_packages().unwrap();
        let core = packages
            .iter()
            .find(|package| package.package_id == "core-semantics")
            .unwrap();
        let fingerprint =
            crate::shared_kernel::crypto::sha256_hex(&serde_json::to_vec(core).unwrap());
        packages.push(KnowledgePackage {
            schema_version: KNOWLEDGE_SCHEMA_VERSION,
            package_id: "ambiguous-lexicon".into(),
            version: "1.0.0".into(),
            parent_fingerprint: None,
            dependencies: vec![PackageDependency {
                package_id: "core-semantics".into(),
                fingerprint,
            }],
            sources: vec![KnowledgeSource {
                source_id: "ambiguous-source".into(),
                description: "Test ambiguity without an automatic preference".into(),
                reference: None,
            }],
            sorts: vec![],
            concepts: vec![],
            lexemes: vec![LexemeSense {
                sense_id: "ambiguous.one.number".into(),
                surface: "一".into(),
                level: LexemeLevel::Character,
                concept_id: "nat.1".into(),
                component_senses: vec![],
                context_tags: vec!["numeric_operand".into()],
                source_id: "ambiguous-source".into(),
            }],
            composition_rules: vec![],
            inference_rules: vec![],
            rewrite_rules: vec![],
            verification_cases: vec![],
            facts: vec![],
            query_rules: vec![],
        });
        let registry = KnowledgeRegistry::load(packages).unwrap();
        let calls = Arc::new(AtomicUsize::new(0));
        let provider_calls = calls.clone();
        let reply = route_chat(
            CognitiveOperation::Raw,
            vec![serde_json::json!({"role":"user","content":"帮我计算一下一+一等于几"})],
            None,
            &registry,
            move |_, _, _| async move {
                provider_calls.fetch_add(1, Ordering::SeqCst);
                Ok(CognitiveChatReply {
                    message: serde_json::json!({"content":"provider handled ambiguity"}),
                    usage: TokenUsage::default(),
                })
            },
        )
        .await
        .unwrap();

        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(reply.message["content"], "provider handled ambiguity");
        assert!(reply.message.get("local_reasoning").is_none());
    }
}

async fn read_message<T: DeserializeOwned>(
    reader: &mut (impl AsyncBufRead + Unpin),
) -> io::Result<Option<T>> {
    let Some(frame) = read_frame(reader).await? else {
        return Ok(None);
    };
    serde_json::from_slice(&frame)
        .map(Some)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

async fn read_frame(reader: &mut (impl AsyncBufRead + Unpin)) -> io::Result<Option<Vec<u8>>> {
    let mut frame = Vec::new();
    loop {
        let available = reader.fill_buf().await?;
        if available.is_empty() {
            return if frame.is_empty() {
                Ok(None)
            } else {
                Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "partial IPC frame",
                ))
            };
        }
        let newline = available.iter().position(|byte| *byte == b'\n');
        let count = newline.map_or(available.len(), |index| index + 1);
        if frame.len().saturating_add(count) > MAX_FRAME_BYTES + 1 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "IPC frame too large",
            ));
        }
        frame.extend_from_slice(&available[..count]);
        reader.consume(count);
        if newline.is_some() {
            frame.pop();
            if frame.len() > MAX_FRAME_BYTES {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "IPC frame too large",
                ));
            }
            return Ok(Some(frame));
        }
    }
}

async fn write_message(
    writer: &mut (impl AsyncWrite + Unpin),
    message: &CognitiveMessage,
) -> io::Result<()> {
    let mut frame = serde_json::to_vec(message)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    if frame.len() > MAX_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "IPC frame too large",
        ));
    }
    frame.push(b'\n');
    writer.write_all(&frame).await?;
    writer.flush().await
}
