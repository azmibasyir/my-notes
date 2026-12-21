//! AI assistant tests against stub providers speaking both wire protocols.
//!
//! The stubs replace the real Sumopod (OpenAI-compatible) and DeepSeek
//! (Anthropic-compatible) endpoints so the fallback chain, streaming, usage
//! accounting, quota, and ownership checks run without network access or keys.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use axum::Json as AxumJson;
use axum::Router;
use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use my_notes_api::ai::AiState;
use my_notes_api::ai::config::{AiConfig, AiPricing, AiProtocol, AiProviderConfig};
use my_notes_api::chat::ChatHub;
use my_notes_api::config::Config;
use my_notes_api::db;
use my_notes_api::login_limit::LoginLimiter;
use my_notes_api::routes::{self, AppState};
use my_notes_api::vault::VaultState;
use serde_json::{Value, json};
use sqlx::SqlitePool;
use tempfile::TempDir;
use tower::ServiceExt;

const OWNER: &str = "owner";
const OWNER_PASSWORD: &str = "owner-password-123";
const MEMBER: &str = "alice";
const MEMBER_PASSWORD: &str = "member-password-123";

const OPENAI_SSE: &str = concat!(
    "data: {\"choices\":[{\"delta\":{\"content\":\"Halo\"}}]}\n\n",
    "data: {\"choices\":[{\"delta\":{\"content\":\" dari primary\"}}],",
    "\"usage\":{\"prompt_tokens\":10,\"completion_tokens\":3}}\n\n",
    "data: [DONE]\n\n",
);

const ANTHROPIC_SSE: &str = concat!(
    "event: message_start\n",
    "data: {\"type\":\"message_start\",\"message\":{\"usage\":",
    "{\"input_tokens\":20,\"output_tokens\":1}}}\n\n",
    "event: content_block_delta\n",
    "data: {\"type\":\"content_block_delta\",\"delta\":",
    "{\"type\":\"text_delta\",\"text\":\"Halo\"}}\n\n",
    "event: content_block_delta\n",
    "data: {\"type\":\"content_block_delta\",\"delta\":",
    "{\"type\":\"text_delta\",\"text\":\" dari fallback\"}}\n\n",
    "event: message_delta\n",
    "data: {\"type\":\"message_delta\",\"usage\":{\"output_tokens\":5}}\n\n",
    "event: message_stop\n",
    "data: {\"type\":\"message_stop\"}\n\n",
);

async fn openai_ok() -> impl IntoResponse {
    ([(header::CONTENT_TYPE, "text/event-stream")], OPENAI_SSE)
}

async fn anthropic_ok() -> impl IntoResponse {
    ([(header::CONTENT_TYPE, "text/event-stream")], ANTHROPIC_SSE)
}

async fn limited() -> impl IntoResponse {
    (StatusCode::TOO_MANY_REQUESTS, "quota exceeded")
}

/// Sends one delta and ends the body without `[DONE]`, as a dropped upstream
/// connection would.
async fn truncated() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/event-stream")],
        "data: {\"choices\":[{\"delta\":{\"content\":\"Halo\"}}]}\n\n",
    )
}

async fn spawn(app: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("stub listener");
    let addr = listener.local_addr().expect("stub address");
    tokio::spawn(async move {
        axum::serve(listener, app).await.expect("stub server");
    });
    format!("http://{addr}")
}

fn openai_stub() -> Router {
    Router::new().route("/v1/chat/completions", post(openai_ok))
}

async fn capture_openai_request(
    State(captured): State<Arc<Mutex<Vec<Value>>>>,
    AxumJson(body): AxumJson<Value>,
) -> impl IntoResponse {
    captured.lock().expect("capture lock").push(body);
    ([(header::CONTENT_TYPE, "text/event-stream")], OPENAI_SSE)
}

fn capturing_openai_stub(captured: Arc<Mutex<Vec<Value>>>) -> Router {
    Router::new()
        .route("/v1/chat/completions", post(capture_openai_request))
        .with_state(captured)
}

fn anthropic_stub() -> Router {
    Router::new().route("/v1/messages", post(anthropic_ok))
}

fn limited_stub() -> Router {
    Router::new().route("/v1/chat/completions", post(limited))
}

fn truncated_stub() -> Router {
    Router::new().route("/v1/chat/completions", post(truncated))
}

fn provider(id: &str, protocol: AiProtocol, base_url: String, model: &str) -> AiProviderConfig {
    AiProviderConfig {
        id: id.to_owned(),
        label: None,
        protocol,
        base_url,
        api_key: "test-key".to_owned(),
        model: model.to_owned(),
        enabled: true,
        pricing: Some(AiPricing {
            input_per_million: 1.5,
            output_per_million: 3.0,
            currency: "USD".to_owned(),
        }),
        anthropic_version: None,
        auth_header: None,
        extra_headers: BTreeMap::new(),
        timeout_seconds: None,
    }
}

fn ai_config(providers: Vec<AiProviderConfig>, daily_requests: i64) -> AiConfig {
    AiConfig {
        enabled: true,
        providers,
        request_timeout_seconds: 10,
        first_token_timeout_seconds: 5,
        max_output_tokens: 128,
        max_input_chars: 12_000,
        context_messages: 20,
        max_message_chars: 8_000,
        rpm_per_user: 100,
        daily_requests_per_user: daily_requests,
        daily_tokens_per_user: 1_000_000,
        stream_checkpoint_ms: 1_000,
    }
}

struct TestApp {
    router: Router,
    pool: SqlitePool,
    _dir: TempDir,
}

impl TestApp {
    async fn new(ai: AiConfig) -> Self {
        let dir = tempfile::tempdir().expect("temporary directory");
        let config = Arc::new(Config {
            http_addr: "127.0.0.1:0".parse().expect("socket address"),
            database_url: format!("sqlite://{}", dir.path().join("test.db").display()),
            cors_allowed_origins: vec!["http://localhost:5173".to_owned()],
            log_level: "error".to_owned(),
            auth_username: OWNER.to_owned(),
            auth_password: OWNER_PASSWORD.to_owned(),
            session_days: 90,
            session_short_hours: 12,
            cookie_secure: false,
            vault_key_file: dir.path().join("vault.key"),
            vault_unlock_minutes: 15,
            turnstile: None,
            ai: AiConfig::disabled(),
            ocr: Default::default(),
            billsplit: Default::default(),
        });

        let pool = db::connect(&config).await.expect("database");
        db::require_owner_account(&pool).await.expect("owner");
        let vault = VaultState::load(&config.vault_key_file, &pool)
            .await
            .expect("vault");
        let state = AppState {
            pool: pool.clone(),
            config,
            vault: Arc::new(vault),
            turnstile: None,
            login_limiter: Arc::new(LoginLimiter::default()),
            vault_unlock_limiter: Arc::new(LoginLimiter::default()),
            chat: Arc::new(ChatHub::new()),
            ai: Arc::new(AiState::new(ai)),
        };

        Self {
            router: routes::router(state),
            pool,
            _dir: dir,
        }
    }

    async fn call(
        &self,
        method: Method,
        path: &str,
        cookie: Option<&str>,
        body: Option<Value>,
    ) -> Response {
        let mut builder = Request::builder().method(method).uri(path);
        if body.is_some() {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
        }
        if let Some(cookie) = cookie {
            builder = builder.header(header::COOKIE, cookie);
        }
        let body = match body {
            Some(value) => Body::from(value.to_string()),
            None => Body::empty(),
        };
        self.router
            .clone()
            .oneshot(builder.body(body).expect("request"))
            .await
            .expect("router response")
    }

    async fn send(
        &self,
        method: Method,
        path: &str,
        cookie: Option<&str>,
        body: Option<Value>,
    ) -> Reply {
        Reply::from_response(self.call(method, path, cookie, body).await).await
    }

    async fn login_ok(&self, username: &str, password: &str) -> String {
        let reply = self
            .send(
                Method::POST,
                "/api/auth/login",
                None,
                Some(json!({
                    "username": username,
                    "password": password,
                    "remember": false
                })),
            )
            .await;
        assert_eq!(reply.status, StatusCode::OK, "login for {username}");
        reply.session_cookie()
    }

    async fn create_conversation(&self, cookie: &str) -> String {
        let reply = self
            .send(
                Method::POST,
                "/api/ai/conversations",
                Some(cookie),
                Some(json!({})),
            )
            .await;
        assert_eq!(reply.status, StatusCode::CREATED, "create conversation");
        reply.json()["id"]
            .as_str()
            .expect("conversation id")
            .to_owned()
    }
}

struct Reply {
    status: StatusCode,
    headers: HeaderMap,
    body: Vec<u8>,
}

impl Reply {
    async fn from_response(response: Response) -> Self {
        let status = response.status();
        let headers = response.headers().clone();
        let body = axum::body::to_bytes(response.into_body(), 2_097_152)
            .await
            .expect("response body")
            .to_vec();
        Self {
            status,
            headers,
            body,
        }
    }

    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    fn session_cookie(&self) -> String {
        self.headers
            .get_all(header::SET_COOKIE)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .find(|value| value.starts_with("my_notes_session="))
            .and_then(|value| value.split(';').next())
            .map(str::to_owned)
            .expect("session cookie")
    }
}

#[tokio::test]
async fn disabled_ai_still_allows_conversations_but_rejects_sends() {
    let app = TestApp::new(AiConfig::disabled()).await;
    let cookie = app.login_ok(OWNER, OWNER_PASSWORD).await;

    let config = app
        .send(Method::GET, "/api/ai/config", Some(&cookie), None)
        .await;
    assert_eq!(config.status, StatusCode::OK);
    assert_eq!(config.json()["enabled"], false);

    let conversation = app.create_conversation(&cookie).await;
    let send = app
        .send(
            Method::POST,
            &format!("/api/ai/conversations/{conversation}/messages"),
            Some(&cookie),
            Some(json!({ "content": "Halo" })),
        )
        .await;
    assert_eq!(send.status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(send.json()["error"], "Fitur AI belum diaktifkan.");
}

#[tokio::test]
async fn primary_provider_streams_and_records_usage() {
    let base = spawn(openai_stub()).await;
    let ai = ai_config(
        vec![provider(
            "sumopod",
            AiProtocol::Openai,
            format!("{base}/v1"),
            "small-model",
        )],
        10,
    );
    let app = TestApp::new(ai).await;
    let cookie = app.login_ok(OWNER, OWNER_PASSWORD).await;

    let config = app
        .send(Method::GET, "/api/ai/config", Some(&cookie), None)
        .await;
    assert_eq!(config.status, StatusCode::OK);
    assert_eq!(config.json()["enabled"], true);
    assert_eq!(config.json()["providers"][0]["id"], "sumopod");
    assert_eq!(config.json()["providers"][0]["protocol"], "openai");
    assert!(
        !config.text().contains("test-key"),
        "provider keys must never reach the client"
    );

    let conversation = app.create_conversation(&cookie).await;

    let reply = app
        .send(
            Method::POST,
            &format!("/api/ai/conversations/{conversation}/messages"),
            Some(&cookie),
            Some(json!({ "content": "Sapa saya" })),
        )
        .await;

    assert_eq!(reply.status, StatusCode::OK);
    assert!(
        reply
            .headers
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| value.starts_with("text/event-stream"))
    );
    let body = reply.text();
    assert!(body.contains("event: meta"), "{body}");
    assert!(body.contains("\"providerId\":\"sumopod\""), "{body}");
    assert!(body.contains("event: delta"), "{body}");
    assert!(body.contains("dari primary"), "{body}");
    assert!(body.contains("event: done"), "{body}");

    let (status, prompt_tokens, completion_tokens, cost_micros) =
        sqlx::query_as::<_, (String, i64, i64, i64)>(
            "SELECT status, prompt_tokens, completion_tokens, cost_micros
             FROM ai_usage_events WHERE provider_id = 'sumopod'",
        )
        .fetch_one(&app.pool)
        .await
        .expect("usage event");
    assert_eq!(status, "success");
    assert_eq!(prompt_tokens, 10);
    assert_eq!(completion_tokens, 3);
    // 10 input * 1.5 + 3 output * 3.0 = 24 micro-units of USD.
    assert_eq!(cost_micros, 24);

    let messages = app
        .send(
            Method::GET,
            &format!("/api/ai/conversations/{conversation}/messages"),
            Some(&cookie),
            None,
        )
        .await;
    assert_eq!(messages.status, StatusCode::OK);
    let messages = messages.json();
    assert_eq!(messages["messages"][1]["status"], "complete");
    assert_eq!(messages["messages"][1]["content"], "Halo dari primary");
}

#[tokio::test]
async fn falls_back_to_anthropic_after_quota_rejection_and_records_both_attempts() {
    let primary = spawn(limited_stub()).await;
    let fallback = spawn(anthropic_stub()).await;
    let ai = ai_config(
        vec![
            provider(
                "sumopod",
                AiProtocol::Openai,
                format!("{primary}/v1"),
                "small-model",
            ),
            provider("deepseek", AiProtocol::Anthropic, fallback, "large-model"),
        ],
        10,
    );
    let app = TestApp::new(ai).await;
    let cookie = app.login_ok(OWNER, OWNER_PASSWORD).await;
    let conversation = app.create_conversation(&cookie).await;

    let reply = app
        .send(
            Method::POST,
            &format!("/api/ai/conversations/{conversation}/messages"),
            Some(&cookie),
            Some(json!({ "content": "Sapa saya" })),
        )
        .await;

    assert_eq!(reply.status, StatusCode::OK);
    let body = reply.text();
    assert!(body.contains("\"providerId\":\"deepseek\""), "{body}");
    assert!(body.contains("dari fallback"), "{body}");

    let rows = sqlx::query_as::<_, (String, String, Option<i64>, Option<i64>, Option<i64>)>(
        "SELECT provider_id, status, prompt_tokens, completion_tokens, cost_micros
         FROM ai_usage_events ORDER BY rowid",
    )
    .fetch_all(&app.pool)
    .await
    .expect("usage events");
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(rows[0].0, "sumopod");
    assert_eq!(rows[0].1, "failed");
    assert_eq!(rows[0].2, None);
    assert_eq!(rows[0].3, None);
    assert_eq!(rows[0].4, None);
    assert_eq!(rows[1].0, "deepseek");
    assert_eq!(rows[1].1, "success");
    assert_eq!(rows[1].2, Some(20));
    assert_eq!(rows[1].3, Some(5));
    // 20 input * 1.5 + 5 output * 3.0 = 45 micro-units of USD.
    assert_eq!(rows[1].4, Some(45));
}

#[tokio::test]
async fn ai_routes_are_owner_only() {
    let app = TestApp::new(AiConfig::disabled()).await;
    let owner_cookie = app.login_ok(OWNER, OWNER_PASSWORD).await;
    let conversation = app.create_conversation(&owner_cookie).await;

    let created = app
        .send(
            Method::POST,
            "/api/users",
            Some(&owner_cookie),
            Some(json!({
                "username": MEMBER,
                "displayName": "Alice",
                "password": MEMBER_PASSWORD,
            })),
        )
        .await;
    assert_eq!(created.status, StatusCode::CREATED);
    let member_cookie = app.login_ok(MEMBER, MEMBER_PASSWORD).await;

    let routes: Vec<(Method, String, Option<Value>)> = vec![
        (Method::GET, "/api/ai/config".to_owned(), None),
        (Method::GET, "/api/ai/settings".to_owned(), None),
        (
            Method::PATCH,
            "/api/ai/settings".to_owned(),
            Some(json!({})),
        ),
        (Method::GET, "/api/ai/conversations".to_owned(), None),
        (
            Method::POST,
            "/api/ai/conversations".to_owned(),
            Some(json!({})),
        ),
        (
            Method::GET,
            format!("/api/ai/conversations/{conversation}"),
            None,
        ),
        (
            Method::POST,
            format!("/api/ai/conversations/{conversation}/messages"),
            Some(json!({ "content": "hi" })),
        ),
        (
            Method::POST,
            format!("/api/ai/conversations/{conversation}/messages/msg-id/retry"),
            Some(json!({})),
        ),
        (Method::GET, "/api/ai/agents".to_owned(), None),
        (Method::POST, "/api/ai/agents".to_owned(), Some(json!({}))),
        (Method::GET, "/api/ai/reminders".to_owned(), None),
        (
            Method::POST,
            "/api/ai/reminders".to_owned(),
            Some(json!({})),
        ),
        (Method::GET, "/api/ai/notifications".to_owned(), None),
        (Method::GET, "/api/ai/usage".to_owned(), None),
        (Method::GET, "/api/ai/usage/all".to_owned(), None),
    ];

    for (method, path, body) in routes {
        let reply = app
            .send(method.clone(), &path, Some(&member_cookie), body)
            .await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "{method} {path}");
    }

    let allowed = app
        .send(Method::GET, "/api/ai/usage/all", Some(&owner_cookie), None)
        .await;
    assert_eq!(allowed.status, StatusCode::OK);
}

#[tokio::test]
async fn daily_quota_returns_429_with_retry_after() {
    let base = spawn(openai_stub()).await;
    let ai = ai_config(
        vec![provider(
            "sumopod",
            AiProtocol::Openai,
            format!("{base}/v1"),
            "small-model",
        )],
        1,
    );
    let app = TestApp::new(ai).await;
    let cookie = app.login_ok(OWNER, OWNER_PASSWORD).await;
    let conversation = app.create_conversation(&cookie).await;

    let first = app
        .send(
            Method::POST,
            &format!("/api/ai/conversations/{conversation}/messages"),
            Some(&cookie),
            Some(json!({ "content": "Satu" })),
        )
        .await;
    assert_eq!(first.status, StatusCode::OK);

    let second = app
        .send(
            Method::POST,
            &format!("/api/ai/conversations/{conversation}/messages"),
            Some(&cookie),
            Some(json!({ "content": "Dua" })),
        )
        .await;
    assert_eq!(second.status, StatusCode::TOO_MANY_REQUESTS);
    assert!(second.headers.get(header::RETRY_AFTER).is_some());
    assert!(second.json()["error"].is_string());
}

#[tokio::test]
async fn truncated_stream_saves_partial_and_emits_error() {
    let base = spawn(truncated_stub()).await;
    let ai = ai_config(
        vec![provider(
            "sumopod",
            AiProtocol::Openai,
            format!("{base}/v1"),
            "small-model",
        )],
        10,
    );
    let app = TestApp::new(ai).await;
    let cookie = app.login_ok(OWNER, OWNER_PASSWORD).await;
    let conversation = app.create_conversation(&cookie).await;

    let reply = app
        .send(
            Method::POST,
            &format!("/api/ai/conversations/{conversation}/messages"),
            Some(&cookie),
            Some(json!({ "content": "Sapa saya" })),
        )
        .await;

    // The response is already streaming once the first delta commits, so the
    // failure is reported as an SSE error event rather than a JSON status.
    assert_eq!(reply.status, StatusCode::OK);
    let body = reply.text();
    assert!(body.contains("event: delta"), "{body}");
    assert!(body.contains("event: error"), "{body}");
    assert!(!body.contains("event: done"), "{body}");

    let (status, error_code, content) = sqlx::query_as::<_, (String, String, String)>(
        "SELECT status, error_code, content FROM ai_messages
             WHERE role = 'assistant'",
    )
    .fetch_one(&app.pool)
    .await
    .expect("assistant message");
    assert_eq!(status, "failed");
    assert_eq!(error_code, "invalid_stream");
    assert_eq!(content, "Halo");
}

#[tokio::test]
async fn agents_are_owner_only_and_archive_detaches_conversations() {
    let app = TestApp::new(AiConfig::disabled()).await;
    let cookie = app.login_ok(OWNER, OWNER_PASSWORD).await;

    let created = app
        .send(
            Method::POST,
            "/api/ai/agents",
            Some(&cookie),
            Some(json!({
                "name": "Formal",
                "description": "Jawaban formal",
                "instructions": "Selalu jawab dengan bahasa formal."
            })),
        )
        .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text());
    let agent_id = created.json()["id"].as_str().expect("agent id").to_owned();

    let list = app
        .send(Method::GET, "/api/ai/agents", Some(&cookie), None)
        .await;
    assert_eq!(list.status, StatusCode::OK);
    assert_eq!(list.json()["agents"].as_array().expect("agents").len(), 1);

    let conversation = app
        .send(
            Method::POST,
            "/api/ai/conversations",
            Some(&cookie),
            Some(json!({ "agentId": agent_id })),
        )
        .await;
    assert_eq!(conversation.status, StatusCode::CREATED);
    assert_eq!(conversation.json()["agentId"], agent_id);
    assert_eq!(conversation.json()["agentName"], "Formal");
    let conversation_id = conversation.json()["id"]
        .as_str()
        .expect("conversation id")
        .to_owned();

    let account = app
        .send(
            Method::POST,
            "/api/users",
            Some(&cookie),
            Some(json!({
                "username": MEMBER,
                "displayName": "Alice",
                "password": MEMBER_PASSWORD
            })),
        )
        .await;
    assert_eq!(account.status, StatusCode::CREATED);
    let member_cookie = app.login_ok(MEMBER, MEMBER_PASSWORD).await;

    let member_list = app
        .send(Method::GET, "/api/ai/agents", Some(&member_cookie), None)
        .await;
    assert_eq!(member_list.status, StatusCode::FORBIDDEN);

    let foreign_get = app
        .send(
            Method::GET,
            &format!("/api/ai/agents/{agent_id}"),
            Some(&member_cookie),
            None,
        )
        .await;
    assert_eq!(foreign_get.status, StatusCode::FORBIDDEN);

    let foreign_conversation = app
        .send(
            Method::POST,
            "/api/ai/conversations",
            Some(&member_cookie),
            Some(json!({ "agentId": agent_id })),
        )
        .await;
    assert_eq!(foreign_conversation.status, StatusCode::FORBIDDEN);

    let invalid = app
        .send(
            Method::POST,
            "/api/ai/agents",
            Some(&cookie),
            Some(json!({ "name": "Kosong", "instructions": "   " })),
        )
        .await;
    assert_eq!(invalid.status, StatusCode::BAD_REQUEST);

    let deleted = app
        .send(
            Method::DELETE,
            &format!("/api/ai/agents/{agent_id}"),
            Some(&cookie),
            None,
        )
        .await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT);

    let detail = app
        .send(
            Method::GET,
            &format!("/api/ai/conversations/{conversation_id}"),
            Some(&cookie),
            None,
        )
        .await;
    assert_eq!(detail.status, StatusCode::OK);
    assert_eq!(detail.json()["conversation"]["agentId"], Value::Null);
    assert_eq!(detail.json()["conversation"]["agentName"], Value::Null);
}

#[tokio::test]
async fn reminders_are_owner_only_and_ack_advances_recurrence() {
    let app = TestApp::new(AiConfig::disabled()).await;
    let cookie = app.login_ok(OWNER, OWNER_PASSWORD).await;

    let recurring = app
        .send(
            Method::POST,
            "/api/ai/reminders",
            Some(&cookie),
            Some(json!({
                "title": "Bayar listrik",
                "dueAt": "2020-01-01T00:00:00.000Z",
                "recurrence": "daily"
            })),
        )
        .await;
    assert_eq!(
        recurring.status,
        StatusCode::CREATED,
        "{}",
        recurring.text()
    );
    let recurring_id = recurring.json()["id"]
        .as_str()
        .expect("reminder id")
        .to_owned();
    let original_due = recurring.json()["dueAt"]
        .as_str()
        .expect("dueAt")
        .to_owned();
    assert_eq!(recurring.json()["status"], "active");

    let notifications = app
        .send(Method::GET, "/api/ai/notifications", Some(&cookie), None)
        .await;
    assert_eq!(notifications.status, StatusCode::OK);
    assert_eq!(
        notifications.json()["reminders"]
            .as_array()
            .expect("reminders")
            .len(),
        1
    );

    let account = app
        .send(
            Method::POST,
            "/api/users",
            Some(&cookie),
            Some(json!({
                "username": MEMBER,
                "displayName": "Alice",
                "password": MEMBER_PASSWORD
            })),
        )
        .await;
    assert_eq!(account.status, StatusCode::CREATED);
    let member_cookie = app.login_ok(MEMBER, MEMBER_PASSWORD).await;

    let member_notifications = app
        .send(
            Method::GET,
            "/api/ai/notifications",
            Some(&member_cookie),
            None,
        )
        .await;
    assert_eq!(member_notifications.status, StatusCode::FORBIDDEN);

    let foreign_ack = app
        .send(
            Method::POST,
            &format!("/api/ai/reminders/{recurring_id}/ack"),
            Some(&member_cookie),
            None,
        )
        .await;
    assert_eq!(foreign_ack.status, StatusCode::FORBIDDEN);

    let acked = app
        .send(
            Method::POST,
            &format!("/api/ai/reminders/{recurring_id}/ack"),
            Some(&cookie),
            None,
        )
        .await;
    assert_eq!(acked.status, StatusCode::OK, "{}", acked.text());
    assert_eq!(acked.json()["recurrence"], "daily");
    assert_eq!(acked.json()["status"], "active");
    assert_eq!(acked.json()["acknowledgedAt"], Value::Null);
    assert_ne!(acked.json()["dueAt"], original_due);
    assert!(acked.json()["dueAt"].is_string());

    let after_ack = app
        .send(Method::GET, "/api/ai/notifications", Some(&cookie), None)
        .await;
    assert_eq!(
        after_ack.json()["reminders"]
            .as_array()
            .expect("reminders")
            .len(),
        0
    );

    let future = app
        .send(
            Method::POST,
            "/api/ai/reminders",
            Some(&cookie),
            Some(json!({
                "title": "Nanti",
                "dueAt": "2099-01-01T00:00:00.000Z"
            })),
        )
        .await;
    assert_eq!(future.status, StatusCode::CREATED);
    let future_id = future.json()["id"]
        .as_str()
        .expect("reminder id")
        .to_owned();
    let early_ack = app
        .send(
            Method::POST,
            &format!("/api/ai/reminders/{future_id}/ack"),
            Some(&cookie),
            None,
        )
        .await;
    assert_eq!(early_ack.status, StatusCode::BAD_REQUEST);

    let one_off = app
        .send(
            Method::POST,
            "/api/ai/reminders",
            Some(&cookie),
            Some(json!({
                "title": "Sekali saja",
                "dueAt": "2020-01-01T00:00:00.000Z"
            })),
        )
        .await;
    assert_eq!(one_off.status, StatusCode::CREATED);
    let one_off_id = one_off.json()["id"]
        .as_str()
        .expect("reminder id")
        .to_owned();
    let one_off_ack = app
        .send(
            Method::POST,
            &format!("/api/ai/reminders/{one_off_id}/ack"),
            Some(&cookie),
            None,
        )
        .await;
    assert_eq!(one_off_ack.status, StatusCode::OK);
    assert!(one_off_ack.json()["acknowledgedAt"].is_string());

    let done = app
        .send(
            Method::POST,
            &format!("/api/ai/reminders/{future_id}/done"),
            Some(&cookie),
            None,
        )
        .await;
    assert_eq!(done.status, StatusCode::OK);
    assert_eq!(done.json()["status"], "done");

    let deleted = app
        .send(
            Method::DELETE,
            &format!("/api/ai/reminders/{one_off_id}"),
            Some(&cookie),
            None,
        )
        .await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT);

    let invalid = app
        .send(
            Method::POST,
            "/api/ai/reminders",
            Some(&cookie),
            Some(json!({
                "title": "Rusak",
                "dueAt": "2020-01-01T00:00:00.000Z",
                "recurrence": "yearly"
            })),
        )
        .await;
    assert_eq!(invalid.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn agent_instructions_and_due_reminders_reach_the_provider() {
    let captured = Arc::new(Mutex::new(Vec::new()));
    let base = spawn(capturing_openai_stub(captured.clone())).await;
    let ai = ai_config(
        vec![provider(
            "sumopod",
            AiProtocol::Openai,
            format!("{base}/v1"),
            "small-model",
        )],
        10,
    );
    let app = TestApp::new(ai).await;
    let cookie = app.login_ok(OWNER, OWNER_PASSWORD).await;

    let agent = app
        .send(
            Method::POST,
            "/api/ai/agents",
            Some(&cookie),
            Some(json!({
                "name": "Formal",
                "instructions": "SELALU JAWAB FORMAL"
            })),
        )
        .await;
    assert_eq!(agent.status, StatusCode::CREATED);
    let agent_id = agent.json()["id"].as_str().expect("agent id").to_owned();

    let reminder = app
        .send(
            Method::POST,
            "/api/ai/reminders",
            Some(&cookie),
            Some(json!({
                "title": "Bayar listrik",
                "dueAt": "2020-01-01T00:00:00.000Z"
            })),
        )
        .await;
    assert_eq!(reminder.status, StatusCode::CREATED);

    let conversation = app
        .send(
            Method::POST,
            "/api/ai/conversations",
            Some(&cookie),
            Some(json!({ "agentId": agent_id })),
        )
        .await;
    assert_eq!(conversation.status, StatusCode::CREATED);
    let conversation_id = conversation.json()["id"]
        .as_str()
        .expect("conversation id")
        .to_owned();

    let reply = app
        .send(
            Method::POST,
            &format!("/api/ai/conversations/{conversation_id}/messages"),
            Some(&cookie),
            Some(json!({ "content": "Halo" })),
        )
        .await;
    assert_eq!(reply.status, StatusCode::OK);

    let requests = captured.lock().expect("capture lock");
    assert_eq!(requests.len(), 1, "one provider attempt");
    let messages = requests[0]["messages"].as_array().expect("messages");
    let system = messages
        .iter()
        .find(|message| message["role"] == "system")
        .and_then(|message| message["content"].as_str())
        .expect("system prompt");
    assert!(system.contains("SELALU JAWAB FORMAL"), "{system}");
    assert!(system.contains("Bayar listrik"), "{system}");
}
