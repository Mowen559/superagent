use axum::{
    Json, Router,
    extract::State,
    http::HeaderMap,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use reqwest::StatusCode;
use serde_json::Value;

use crate::AppState;
use crate::config::llm_settings;
use crate::domains::model_gateway::health::{ProviderAdmission, ProviderHealthRuntime};
use crate::domains::model_gateway::protocols::{
    ProtocolConverter, anthropic::AnthropicConverter, gemini::GeminiConverter,
    openai::OpenAiConverter, openai_responses::OpenAiResponsesConverter,
    upstream::adapter_for_provider,
};
use crate::domains::model_gateway::routing::{
    ModelRequirements, ModelRouteRuntime, ProviderAttemptOutcome, ProviderAttemptReceipt,
    provider_health_key,
};
use crate::services::auth_validator;
use crate::services::usage_tracker::ApiUsageRecord;

use std::{
    sync::{Arc, Mutex},
    time::Instant,
};

use super::audit::elapsed_ms;

pub(crate) fn track_provider_stream(
    mut stream: std::pin::Pin<
        Box<dyn futures::stream::Stream<Item = Result<bytes::Bytes, std::io::Error>> + Send>,
    >,
    acc_key: String,
    mod_key: String,
    started: Instant,
) -> std::pin::Pin<
    Box<dyn futures::stream::Stream<Item = Result<bytes::Bytes, std::io::Error>> + Send>,
> {
    Box::pin(async_stream::stream! {
        let mut guard = ProviderStreamHealthGuard::new(acc_key, mod_key, started);
        // 跨 chunk 安全的事件块扫描：SSE 事件或 UTF-8 多字节字符被网络分片时，
        // 逐 chunk 解析会漏检 [DONE]/finish_reason，把健康流误判为 Transient 失败。
        let mut scanner = crate::domains::model_gateway::protocols::sse::SseEventScanner::new();
        while let Some(item) = futures::StreamExt::next(&mut stream).await {
            match &item {
                Ok(chunk) => {
                    let mut terminal = None;
                    for block in scanner.push_chunk(chunk) {
                        if let Some(outcome) = stream_block_terminal_outcome(&block) {
                            terminal = Some(outcome);
                        }
                    }
                    if let Some(outcome) = terminal {
                        guard.finish(outcome);
                    }
                }
                Err(_) => guard.finish(ProviderAttemptOutcome::Transient),
            }
            let failed = item.is_err();
            yield item;
            if failed {
                break;
            }
        }
        // 流自然结束但缓冲里还挂着未分隔的尾部事件：补检一次终态
        if let Some(tail) = scanner.flush() {
            if let Some(outcome) = stream_block_terminal_outcome(&tail) {
                guard.finish(outcome);
            }
        }
    })
}

pub(crate) struct ProviderStreamHealthGuard {
    pub(crate) acc_key: String,
    pub(crate) mod_key: String,
    pub(crate) started: Instant,
    pub(crate) finished: bool,
}

impl ProviderStreamHealthGuard {
    pub(crate) fn new(acc_key: String, mod_key: String, started: Instant) -> Self {
        Self {
            acc_key,
            mod_key,
            started,
            finished: false,
        }
    }

    pub(crate) fn finish(&mut self, outcome: ProviderAttemptOutcome) {
        if self.finished {
            return;
        }
        let duration = elapsed_ms(self.started);
        match outcome {
            ProviderAttemptOutcome::Succeeded => {
                ProviderHealthRuntime::global().finish_attempt(
                    &self.mod_key,
                    ProviderAttemptOutcome::Succeeded,
                    duration,
                );
                ProviderHealthRuntime::global().finish_attempt(
                    &self.acc_key,
                    ProviderAttemptOutcome::Succeeded,
                    duration,
                );
            }
            ProviderAttemptOutcome::Authentication => {
                ProviderHealthRuntime::global().finish_attempt(
                    &self.acc_key,
                    ProviderAttemptOutcome::Authentication,
                    duration,
                );
                ProviderHealthRuntime::global().finish_attempt(
                    &self.mod_key,
                    ProviderAttemptOutcome::Authentication,
                    duration,
                );
            }
            ProviderAttemptOutcome::RateLimited => {
                ProviderHealthRuntime::global().finish_attempt(
                    &self.mod_key,
                    ProviderAttemptOutcome::RateLimited,
                    duration,
                );
                ProviderHealthRuntime::global().finish_attempt(
                    &self.acc_key,
                    ProviderAttemptOutcome::Succeeded,
                    duration,
                );
            }
            ProviderAttemptOutcome::Transient => {
                ProviderHealthRuntime::global().finish_attempt(
                    &self.mod_key,
                    ProviderAttemptOutcome::Transient,
                    duration,
                );
                ProviderHealthRuntime::global().cancel_attempt(&self.acc_key);
            }
            _ => {
                ProviderHealthRuntime::global().finish_attempt(&self.mod_key, outcome, duration);
                ProviderHealthRuntime::global().finish_attempt(
                    &self.acc_key,
                    ProviderAttemptOutcome::Succeeded,
                    duration,
                );
            }
        }
        self.finished = true;
    }
}

impl Drop for ProviderStreamHealthGuard {
    fn drop(&mut self) {
        if !self.finished {
            self.finish(ProviderAttemptOutcome::Transient);
        }
    }
}

/// 解析一个完整的 SSE 事件块（可能含多行 data:），判定流的终态。
pub(crate) fn stream_block_terminal_outcome(block: &str) -> Option<ProviderAttemptOutcome> {
    for line in block.lines() {
        let Some(data) = line
            .strip_prefix("data: ")
            .or_else(|| line.strip_prefix("data:"))
        else {
            continue;
        };
        if data.trim() == "[DONE]" {
            return Some(ProviderAttemptOutcome::Succeeded);
        }
        let Ok(value) = serde_json::from_str::<Value>(data) else {
            continue;
        };
        if value.get("error").is_some() {
            return Some(ProviderAttemptOutcome::Transient);
        }
        let finished = value
            .get("choices")
            .and_then(Value::as_array)
            .is_some_and(|choices| {
                choices.iter().any(|choice| {
                    choice
                        .get("finish_reason")
                        .is_some_and(|reason| !reason.is_null())
                })
            });
        if finished {
            return Some(ProviderAttemptOutcome::Succeeded);
        }
    }
    None
}
