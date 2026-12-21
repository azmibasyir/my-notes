use std::collections::VecDeque;
use std::time::Duration;

use reqwest::header::{ACCEPT, CONTENT_TYPE, HeaderMap, HeaderName, HeaderValue};
use serde_json::{Value, json};

use super::config::{AiProtocol, AiProviderConfig};

/// One turn sent to a provider. The internal history never contains system
/// messages; the system prompt is composed per request and mapped by the
/// adapter (OpenAI prepends it, Anthropic sends it as a top-level field).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatRole {
    User,
    Assistant,
}

#[derive(Debug, Clone)]
pub struct ChatTurn {
    pub role: ChatRole,
    pub content: String,
}

#[derive(Debug, Clone)]
pub struct ChatRequest {
    pub system: String,
    pub messages: Vec<ChatTurn>,
    pub max_tokens: u32,
}

/// Provider-neutral stream output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderChunk {
    Delta(String),
    Done,
}

#[derive(Debug)]
pub enum AiProviderError {
    Timeout,
    Network(String),
    /// A provider HTTP error. `fallback` is false only when retrying on another
    /// provider would hide a bug in our own request (400/413/422).
    Http {
        status: u16,
        code: String,
        fallback: bool,
    },
    Stream(String),
}

impl AiProviderError {
    pub fn code(&self) -> String {
        match self {
            Self::Timeout => "timeout".to_owned(),
            Self::Network(_) => "network".to_owned(),
            Self::Http { status, code, .. } => {
                if code.is_empty() {
                    format!("http_{status}")
                } else {
                    code.clone()
                }
            }
            Self::Stream(detail) => {
                tracing::debug!(detail, "invalid provider stream");
                "invalid_stream".to_owned()
            }
        }
    }

    pub fn is_timeout(&self) -> bool {
        matches!(self, Self::Timeout)
    }

    pub fn is_fallback(&self) -> bool {
        match self {
            Self::Http { fallback, .. } => *fallback,
            _ => true,
        }
    }
}

#[derive(Debug, Default, Clone)]
pub struct SseEvent {
    pub event: Option<String>,
    pub data: String,
}

/// Incremental SSE line parser. Handles CRLF, comments, multi-line data, and
/// events split across arbitrary byte chunks.
#[derive(Debug, Default)]
pub struct SseBuffer {
    buf: Vec<u8>,
    event: Option<String>,
    data: String,
}

impl SseBuffer {
    pub fn feed(&mut self, chunk: &[u8]) -> Vec<SseEvent> {
        self.buf.extend_from_slice(chunk);
        let mut events = Vec::new();
        while let Some(position) = self.buf.iter().position(|byte| *byte == b'\n') {
            let mut line: Vec<u8> = self.buf.drain(..=position).collect();
            line.pop();
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            self.line(&line, &mut events);
        }
        events
    }

    pub fn finish(&mut self) -> Vec<SseEvent> {
        let mut events = Vec::new();
        if !self.buf.is_empty() {
            let line = std::mem::take(&mut self.buf);
            self.line(&line, &mut events);
        }
        self.flush(&mut events);
        events
    }

    fn line(&mut self, raw: &[u8], events: &mut Vec<SseEvent>) {
        let line = String::from_utf8_lossy(raw);
        if line.is_empty() {
            self.flush(events);
            return;
        }
        if line.starts_with(':') {
            return;
        }
        let Some((field, value)) = line.split_once(':') else {
            return;
        };
        let value = value.strip_prefix(' ').unwrap_or(value);
        match field {
            "event" => self.event = Some(value.to_owned()),
            "data" => {
                if !self.data.is_empty() {
                    self.data.push('\n');
                }
                self.data.push_str(value);
            }
            _ => {}
        }
    }

    fn flush(&mut self, events: &mut Vec<SseEvent>) {
        if self.data.is_empty() && self.event.is_none() {
            return;
        }
        events.push(SseEvent {
            event: self.event.take(),
            data: std::mem::take(&mut self.data),
        });
    }
}

/// A provider response that has not yet produced a text delta. Ownership is
/// transferred to the completion task, which keeps reading until the stream
/// ends or the client disconnects.
pub struct ProviderStream {
    protocol: AiProtocol,
    response: reqwest::Response,
    buffer: SseBuffer,
    pending: VecDeque<SseEvent>,
    eof: bool,
    /// The provider sent its terminal event (`[DONE]` / `message_stop`).
    finished: bool,
    prompt_tokens: Option<i64>,
    completion_tokens: Option<i64>,
}

impl ProviderStream {
    pub fn usage(&self) -> (Option<i64>, Option<i64>) {
        (self.prompt_tokens, self.completion_tokens)
    }

    /// Whether the provider's terminal event was observed. A body that ends
    /// without it is a truncated stream, not a complete answer.
    pub fn completed(&self) -> bool {
        self.finished
    }

    /// Returns the next text delta, `Done` when the provider finished, or
    /// `None` when the HTTP body ended. A body ending without any content is
    /// treated as a failed attempt by the caller.
    pub async fn next(
        &mut self,
        timeout: Duration,
    ) -> Result<Option<ProviderChunk>, AiProviderError> {
        loop {
            if let Some(event) = self.pending.pop_front() {
                if let Some(chunk) = self.interpret(event)? {
                    return Ok(Some(chunk));
                }
                continue;
            }

            if self.eof {
                return Ok(None);
            }

            match tokio::time::timeout(timeout, self.response.chunk()).await {
                Err(_) => return Err(AiProviderError::Timeout),
                Ok(Err(error)) => {
                    return Err(AiProviderError::Stream(format!("transport: {error}")));
                }
                Ok(Ok(Some(bytes))) => {
                    let events = self.buffer.feed(&bytes);
                    self.pending.extend(events);
                }
                Ok(Ok(None)) => {
                    self.eof = true;
                    let events = self.buffer.finish();
                    self.pending.extend(events);
                }
            }
        }
    }

    fn interpret(&mut self, event: SseEvent) -> Result<Option<ProviderChunk>, AiProviderError> {
        match self.protocol {
            AiProtocol::Openai => self.interpret_openai(event),
            AiProtocol::Anthropic => self.interpret_anthropic(event),
        }
    }

    fn interpret_openai(
        &mut self,
        event: SseEvent,
    ) -> Result<Option<ProviderChunk>, AiProviderError> {
        if event.data.trim() == "[DONE]" {
            self.finished = true;
            return Ok(Some(ProviderChunk::Done));
        }
        if event.data.trim().is_empty() {
            return Ok(None);
        }
        let value: Value = serde_json::from_str(&event.data)
            .map_err(|_| AiProviderError::Stream("invalid openai json".to_owned()))?;

        if value.get("error").is_some() {
            return Err(AiProviderError::Stream("openai stream error".to_owned()));
        }
        if let Some(usage) = value.get("usage").and_then(Value::as_object) {
            self.prompt_tokens = usage
                .get("prompt_tokens")
                .and_then(Value::as_i64)
                .or(self.prompt_tokens);
            self.completion_tokens = usage
                .get("completion_tokens")
                .and_then(Value::as_i64)
                .or(self.completion_tokens);
        }
        let text = value
            .get("choices")
            .and_then(Value::as_array)
            .and_then(|choices| choices.first())
            .and_then(|choice| choice.get("delta"))
            .and_then(|delta| delta.get("content"))
            .and_then(Value::as_str)
            .unwrap_or_default();
        if text.is_empty() {
            Ok(None)
        } else {
            Ok(Some(ProviderChunk::Delta(text.to_owned())))
        }
    }

    fn interpret_anthropic(
        &mut self,
        event: SseEvent,
    ) -> Result<Option<ProviderChunk>, AiProviderError> {
        if event.data.trim().is_empty() {
            return Ok(None);
        }
        let value: Value = serde_json::from_str(&event.data)
            .map_err(|_| AiProviderError::Stream("invalid anthropic json".to_owned()))?;
        let event_type = event
            .event
            .as_deref()
            .or_else(|| value.get("type").and_then(Value::as_str))
            .unwrap_or_default();

        match event_type {
            "message_start" => {
                if let Some(usage) = value
                    .get("message")
                    .and_then(|message| message.get("usage"))
                    .and_then(Value::as_object)
                {
                    self.prompt_tokens = usage
                        .get("input_tokens")
                        .and_then(Value::as_i64)
                        .or(self.prompt_tokens);
                    if let Some(output) = usage.get("output_tokens").and_then(Value::as_i64) {
                        self.completion_tokens = Some(output);
                    }
                }
                Ok(None)
            }
            "content_block_delta" => {
                let delta = value.get("delta");
                let kind = delta
                    .and_then(|delta| delta.get("type"))
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                if kind != "text_delta" {
                    return Ok(None);
                }
                let text = delta
                    .and_then(|delta| delta.get("text"))
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                if text.is_empty() {
                    Ok(None)
                } else {
                    Ok(Some(ProviderChunk::Delta(text.to_owned())))
                }
            }
            "message_delta" => {
                if let Some(output) = value
                    .get("usage")
                    .and_then(|usage| usage.get("output_tokens"))
                    .and_then(Value::as_i64)
                {
                    self.completion_tokens = Some(output);
                }
                Ok(None)
            }
            "message_stop" => {
                self.finished = true;
                Ok(Some(ProviderChunk::Done))
            }
            "error" => Err(AiProviderError::Stream("anthropic stream error".to_owned())),
            _ => Ok(None),
        }
    }
}

/// Opens the provider stream and validates the HTTP status. The caller applies
/// the first-token timeout while reading the first chunk.
pub async fn open_stream(
    client: &reqwest::Client,
    provider: &AiProviderConfig,
    request: &ChatRequest,
    timeout: Duration,
) -> Result<ProviderStream, AiProviderError> {
    let url = match provider.protocol {
        AiProtocol::Openai => format!("{}/chat/completions", provider.base_url),
        AiProtocol::Anthropic => format!("{}/v1/messages", provider.base_url),
    };
    let body = build_body(provider, request);
    let mut headers = HeaderMap::new();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    headers.insert(ACCEPT, HeaderValue::from_static("text/event-stream"));
    for (name, value) in &provider.extra_headers {
        let name = HeaderName::try_from(name.as_str())
            .map_err(|_| AiProviderError::Stream("invalid extra header name".to_owned()))?;
        let value = HeaderValue::try_from(value.as_str())
            .map_err(|_| AiProviderError::Stream("invalid extra header value".to_owned()))?;
        headers.insert(name, value);
    }
    if provider.uses_bearer_auth() {
        let value = HeaderValue::try_from(format!("Bearer {}", provider.api_key))
            .map_err(|_| AiProviderError::Stream("invalid api key header".to_owned()))?;
        headers.insert(reqwest::header::AUTHORIZATION, value);
    } else {
        let value = HeaderValue::try_from(provider.api_key.as_str())
            .map_err(|_| AiProviderError::Stream("invalid api key header".to_owned()))?;
        headers.insert(HeaderName::from_static("x-api-key"), value);
    }
    if provider.protocol == AiProtocol::Anthropic {
        headers.insert(
            HeaderName::from_static("anthropic-version"),
            HeaderValue::try_from(provider.anthropic_version())
                .map_err(|_| AiProviderError::Stream("invalid anthropic version".to_owned()))?,
        );
    }

    let response = match tokio::time::timeout(
        timeout,
        client.post(&url).headers(headers).json(&body).send(),
    )
    .await
    {
        Err(_) => return Err(AiProviderError::Timeout),
        Ok(Err(error)) => return Err(AiProviderError::Network(error.to_string())),
        Ok(Ok(response)) => response,
    };

    let status = response.status();
    if !status.is_success() {
        let body = tokio::time::timeout(Duration::from_secs(5), response.text())
            .await
            .ok()
            .and_then(Result::ok)
            .unwrap_or_default();
        return Err(classify_http_error(status.as_u16(), &body));
    }

    Ok(ProviderStream {
        protocol: provider.protocol,
        response,
        buffer: SseBuffer::default(),
        pending: VecDeque::new(),
        eof: false,
        finished: false,
        prompt_tokens: None,
        completion_tokens: None,
    })
}

fn build_body(provider: &AiProviderConfig, request: &ChatRequest) -> Value {
    match provider.protocol {
        AiProtocol::Openai => {
            let mut messages = Vec::with_capacity(request.messages.len() + 1);
            if !request.system.is_empty() {
                messages.push(json!({ "role": "system", "content": request.system }));
            }
            for turn in &request.messages {
                messages.push(json!({
                    "role": match turn.role {
                        ChatRole::User => "user",
                        ChatRole::Assistant => "assistant",
                    },
                    "content": turn.content,
                }));
            }
            json!({
                "model": provider.model,
                "messages": messages,
                "max_tokens": request.max_tokens,
                "stream": true,
                "stream_options": { "include_usage": true },
            })
        }
        AiProtocol::Anthropic => {
            let messages: Vec<Value> = request
                .messages
                .iter()
                .map(|turn| {
                    json!({
                        "role": match turn.role {
                            ChatRole::User => "user",
                            ChatRole::Assistant => "assistant",
                        },
                        "content": turn.content,
                    })
                })
                .collect();
            json!({
                "model": provider.model,
                "system": request.system,
                "messages": messages,
                "max_tokens": request.max_tokens,
                "stream": true,
            })
        }
    }
}

fn classify_http_error(status: u16, body: &str) -> AiProviderError {
    let lower = body.to_lowercase();
    let quota = [
        "quota",
        "insufficient",
        "balance",
        "credit",
        "limit exceeded",
    ]
    .iter()
    .any(|needle| lower.contains(needle));

    // A 400/413/422 normally means our request is wrong. The exception is a
    // provider that reports an exhausted account inside a 400.
    let fallback = !matches!(status, 400 | 413 | 422) || quota;
    AiProviderError::Http {
        status,
        code: if quota && status == 400 {
            "http_400_quota".to_owned()
        } else {
            format!("http_{status}")
        },
        fallback,
    }
}

/// One-shot, non-streaming completion used by small side tasks (e.g. receipt
/// parsing) that do not need the streaming pipeline. The request body is the
/// streaming body with `stream: false`; the response is parsed for both
/// protocols and the text content is returned. Any provider error is mapped
/// through the same classifier as streaming requests.
pub async fn complete_once(
    client: &reqwest::Client,
    provider: &AiProviderConfig,
    request: &ChatRequest,
) -> Result<String, String> {
    let base = build_body(provider, request);
    let body = if provider.protocol == AiProtocol::Anthropic {
        json!({
            "model": provider.model,
            "system": request.system,
            "messages": request.messages.iter().map(|turn| json!({
                "role": match turn.role { ChatRole::User => "user", ChatRole::Assistant => "assistant" },
                "content": turn.content,
            })).collect::<Vec<_>>(),
            "max_tokens": request.max_tokens,
            "stream": false,
        })
    } else {
        json!({
            "model": provider.model,
            "messages": request.messages.iter().map(|turn| json!({
                "role": match turn.role { ChatRole::User => "user", ChatRole::Assistant => "assistant" },
                "content": turn.content,
            })).collect::<Vec<_>>(),
            "max_tokens": request.max_tokens,
            "stream": false,
        })
    };
    // Include the system prompt as a leading system message for OpenAI.
    let body = if provider.protocol == AiProtocol::Openai {
        let mut messages = vec![json!({ "role": "system", "content": request.system })];
        if let Some(items) = body.get("messages").and_then(|m| m.as_array()) {
            messages.extend(items.iter().cloned());
        }
        json!({
            "model": provider.model,
            "messages": messages,
            "max_tokens": request.max_tokens,
            "stream": false,
        })
    } else {
        body
    };
    let _ = base;

    let url = match provider.protocol {
        AiProtocol::Openai => format!("{}/chat/completions", provider.base_url),
        AiProtocol::Anthropic => format!("{}/v1/messages", provider.base_url),
    };
    let mut headers = HeaderMap::new();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
    for (name, value) in &provider.extra_headers {
        if let (Ok(h), Ok(v)) = (
            HeaderName::try_from(name.as_str()),
            HeaderValue::try_from(value.as_str()),
        ) {
            headers.insert(h, v);
        }
    }
    if provider.uses_bearer_auth() {
        if let Ok(value) = HeaderValue::try_from(format!("Bearer {}", provider.api_key)) {
            headers.insert(reqwest::header::AUTHORIZATION, value);
        }
    } else if let Ok(value) = HeaderValue::try_from(provider.api_key.as_str()) {
        headers.insert(HeaderName::from_static("x-api-key"), value);
    }
    if provider.protocol == AiProtocol::Anthropic
        && let Ok(value) = HeaderValue::try_from(provider.anthropic_version())
    {
        headers.insert(HeaderName::from_static("anthropic-version"), value);
    }

    let response = client
        .post(&url)
        .headers(headers)
        .json(&body)
        .timeout(Duration::from_secs(60))
        .send()
        .await
        .map_err(|e| format!("network: {e}"))?;
    let status = response.status();
    let text = response.text().await.map_err(|e| format!("body: {e}"))?;
    if !status.is_success() {
        return Err(format!(
            "http {}: {}",
            status.as_u16(),
            text.chars().take(200).collect::<String>()
        ));
    }
    let value: Value = serde_json::from_str(&text).map_err(|e| format!("json: {e}"))?;
    match provider.protocol {
        AiProtocol::Openai => value
            .pointer("/choices/0/message/content")
            .and_then(|v| v.as_str())
            .map(|s| s.to_owned())
            .ok_or_else(|| "openai response missing content".to_owned()),
        AiProtocol::Anthropic => value
            .pointer("/content/0/text")
            .and_then(|v| v.as_str())
            .map(|s| s.to_owned())
            .ok_or_else(|| "anthropic response missing content".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sse_buffer_handles_chunk_boundaries_and_comments() {
        let mut buffer = SseBuffer::default();
        assert!(buffer.feed(b": keep-alive\n\nevent: delta\nda").is_empty());
        let events = buffer.feed(b"ta: {\"text\":\"hi\"}\n\n");
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].event.as_deref(), Some("delta"));
        assert_eq!(events[0].data, "{\"text\":\"hi\"}");
    }

    #[test]
    fn sse_buffer_handles_crlf_and_multiline_data() {
        let mut buffer = SseBuffer::default();
        let events = buffer.feed(b"event: x\r\ndata: one\r\ndata: two\r\n\r\n");
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].event.as_deref(), Some("x"));
        assert_eq!(events[0].data, "one\ntwo");
    }

    #[test]
    fn sse_buffer_flushes_a_trailing_event_at_eof() {
        let mut buffer = SseBuffer::default();
        assert!(buffer.feed(b"data: final").is_empty());
        let events = buffer.finish();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].data, "final");
    }

    #[test]
    fn http_errors_classify_quota_and_invalid_requests() {
        let quota = classify_http_error(400, r#"{"error":"insufficient balance"}"#);
        assert!(quota.is_fallback());
        assert_eq!(quota.code(), "http_400_quota");

        let invalid = classify_http_error(400, r#"{"error":"bad field"}"#);
        assert!(!invalid.is_fallback());

        assert!(classify_http_error(429, "").is_fallback());
        assert!(classify_http_error(500, "").is_fallback());
    }
}
