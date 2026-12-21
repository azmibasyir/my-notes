//! End-to-end HTTP tests for the API, backed by a real temporary SQLite
//! database. Each test gets its own database, vault key, and in-memory hub.

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use axum::response::Response;
use http_body_util::BodyExt;
use my_notes_api::ai::AiState;
use my_notes_api::ai::config::AiConfig;
use my_notes_api::chat::ChatHub;
use my_notes_api::config::Config;
use my_notes_api::db;
use my_notes_api::login_limit::LoginLimiter;
use my_notes_api::routes::{self, AppState};
use my_notes_api::vault::VaultState;
use serde_json::{Value, json};
use tempfile::TempDir;
use tower::ServiceExt;

const OWNER: &str = "owner";
const OWNER_PASSWORD: &str = "owner-password-123";
const MEMBER: &str = "alice";
const MEMBER_PASSWORD: &str = "member-password-123";

struct TestApp {
    router: Router,
    // Declared last so the router (and its pool) drops before the directory.
    _dir: TempDir,
}

impl TestApp {
    async fn new() -> Self {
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
            pool,
            config,
            vault: Arc::new(vault),
            turnstile: None,
            login_limiter: Arc::new(LoginLimiter::default()),
            vault_unlock_limiter: Arc::new(LoginLimiter::default()),
            chat: Arc::new(ChatHub::new()),
            ai: Arc::new(AiState::new(AiConfig::disabled())),
        };

        Self {
            router: routes::router(state),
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
        let response = self.call(method, path, cookie, body).await;
        Reply::from_response(response).await
    }

    async fn login(&self, username: &str, password: &str) -> Reply {
        self.send(
            Method::POST,
            "/api/auth/login",
            None,
            Some(json!({ "username": username, "password": password, "remember": false })),
        )
        .await
    }

    async fn unlock(&self, cookie: &str, password: &str) -> Reply {
        self.send(
            Method::POST,
            "/api/vault/unlock",
            Some(cookie),
            Some(json!({ "password": password })),
        )
        .await
    }

    async fn login_ok(&self, username: &str, password: &str) -> String {
        let reply = self.login(username, password).await;
        assert_eq!(reply.status, StatusCode::OK, "login for {username}");
        reply.session_cookie()
    }

    async fn create_account(
        &self,
        owner_cookie: &str,
        username: &str,
        display_name: &str,
    ) -> String {
        let reply = self
            .send(
                Method::POST,
                "/api/users",
                Some(owner_cookie),
                Some(json!({
                    "username": username,
                    "displayName": display_name,
                    "password": MEMBER_PASSWORD,
                })),
            )
            .await;
        assert_eq!(reply.status, StatusCode::CREATED, "create {username}");
        reply.json()["id"].as_str().expect("member id").to_owned()
    }

    async fn create_member(&self, owner_cookie: &str) -> String {
        self.create_account(owner_cookie, MEMBER, "Alice").await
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
        let body = axum::body::to_bytes(response.into_body(), 1_048_576)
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

    fn set_cookie(&self) -> &str {
        self.headers
            .get(header::SET_COOKIE)
            .and_then(|value| value.to_str().ok())
            .expect("set-cookie header")
    }

    /// The `my_notes_guest=<token>` cookie pair, if the response set one.
    fn guest_cookie(&self) -> Option<String> {
        self.headers
            .get_all(header::SET_COOKIE)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .find(|value| value.starts_with("my_notes_guest="))
            .and_then(|value| value.split(';').next())
            .map(str::to_owned)
    }
}

#[tokio::test]
async fn health_is_public_and_protected_routes_require_a_session() {
    let app = TestApp::new().await;

    let health = app.send(Method::GET, "/api/health", None, None).await;
    assert_eq!(health.status, StatusCode::OK);
    assert_eq!(health.json()["status"], "ok");

    for path in [
        "/api/notes",
        "/api/chat/users",
        "/api/vault/status",
        "/api/users",
    ] {
        let reply = app.send(Method::GET, path, None, None).await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{path}");
        assert!(reply.json()["error"].is_string(), "{path} error body");
    }
}

#[tokio::test]
async fn version_is_public_and_never_cached() {
    let app = TestApp::new().await;

    let version = app.send(Method::GET, "/api/version", None, None).await;
    assert_eq!(version.status, StatusCode::OK);
    let body = version.json();
    assert!(
        body["version"]
            .as_str()
            .is_some_and(|value| !value.is_empty())
    );
    assert!(
        body["commit"]
            .as_str()
            .is_some_and(|value| !value.is_empty())
    );
    assert_eq!(
        version
            .headers
            .get(header::CACHE_CONTROL)
            .and_then(|value| value.to_str().ok()),
        Some("no-store")
    );
}

#[tokio::test]
async fn login_creates_an_http_only_session_and_logout_revokes_it() {
    let app = TestApp::new().await;

    let wrong = app.login(OWNER, "definitely-not-the-password").await;
    assert_eq!(wrong.status, StatusCode::UNAUTHORIZED);
    assert_eq!(wrong.json()["error"], "Username atau password salah.");

    let login = app.login(OWNER, OWNER_PASSWORD).await;
    assert_eq!(login.status, StatusCode::OK);
    assert_eq!(login.json()["username"], OWNER);
    assert_eq!(login.json()["isOwner"], true);
    let cookie = login.set_cookie();
    assert!(cookie.contains("HttpOnly"));
    assert!(cookie.contains("SameSite=Lax"));

    let session_cookie = login.session_cookie();
    let me = app
        .send(Method::GET, "/api/auth/me", Some(&session_cookie), None)
        .await;
    assert_eq!(me.status, StatusCode::OK);
    assert_eq!(me.json()["username"], OWNER);

    let logout = app
        .send(
            Method::POST,
            "/api/auth/logout",
            Some(&session_cookie),
            None,
        )
        .await;
    assert_eq!(logout.status, StatusCode::NO_CONTENT);

    let after = app
        .send(Method::GET, "/api/auth/me", Some(&session_cookie), None)
        .await;
    assert_eq!(after.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn owner_can_create_an_account_and_members_cannot_manage_accounts() {
    let app = TestApp::new().await;
    let owner_cookie = app.login_ok(OWNER, OWNER_PASSWORD).await;
    let member_id = app.create_member(&owner_cookie).await;
    let member_cookie = app.login_ok(MEMBER, MEMBER_PASSWORD).await;

    let users = app
        .send(Method::GET, "/api/users", Some(&owner_cookie), None)
        .await;
    assert_eq!(users.status, StatusCode::OK);
    let users_body = users.json();
    let usernames: Vec<&str> = users_body["users"]
        .as_array()
        .expect("users array")
        .iter()
        .filter_map(|user| user["username"].as_str())
        .collect();
    assert!(usernames.contains(&OWNER));
    assert!(usernames.contains(&MEMBER));

    let forbidden = app
        .send(Method::GET, "/api/users", Some(&member_cookie), None)
        .await;
    assert_eq!(forbidden.status, StatusCode::FORBIDDEN);

    let disabled = app
        .send(
            Method::PATCH,
            &format!("/api/users/{member_id}"),
            Some(&owner_cookie),
            Some(json!({ "disabled": true })),
        )
        .await;
    assert_eq!(disabled.status, StatusCode::OK);

    let rejected = app.login(MEMBER, MEMBER_PASSWORD).await;
    assert_eq!(rejected.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn notes_are_isolated_between_accounts() {
    let app = TestApp::new().await;
    let owner_cookie = app.login_ok(OWNER, OWNER_PASSWORD).await;
    app.create_member(&owner_cookie).await;
    let member_cookie = app.login_ok(MEMBER, MEMBER_PASSWORD).await;

    let created = app
        .send(
            Method::POST,
            "/api/notes",
            Some(&owner_cookie),
            Some(json!({ "title": "Owner note", "content": "private" })),
        )
        .await;
    assert_eq!(created.status, StatusCode::CREATED);
    let note_id = created.json()["id"].as_str().expect("note id").to_owned();

    let owner_list = app
        .send(Method::GET, "/api/notes", Some(&owner_cookie), None)
        .await;
    assert_eq!(owner_list.json()["notes"].as_array().unwrap().len(), 1);

    let member_list = app
        .send(Method::GET, "/api/notes", Some(&member_cookie), None)
        .await;
    assert_eq!(member_list.json()["notes"].as_array().unwrap().len(), 0);

    let cross_account = app
        .send(
            Method::GET,
            &format!("/api/notes/{note_id}"),
            Some(&member_cookie),
            None,
        )
        .await;
    assert_eq!(cross_account.status, StatusCode::NOT_FOUND);

    let member_created = app
        .send(
            Method::POST,
            "/api/notes",
            Some(&member_cookie),
            Some(json!({ "title": "Alice note" })),
        )
        .await;
    assert_eq!(member_created.status, StatusCode::CREATED);

    let owner_after = app
        .send(Method::GET, "/api/notes", Some(&owner_cookie), None)
        .await;
    assert_eq!(owner_after.json()["notes"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn chat_direct_send_list_read_and_isolation() {
    let app = TestApp::new().await;
    let owner_cookie = app.login_ok(OWNER, OWNER_PASSWORD).await;
    let member_id = app.create_member(&owner_cookie).await;
    let member_cookie = app.login_ok(MEMBER, MEMBER_PASSWORD).await;
    let owner_id = app
        .send(Method::GET, "/api/auth/me", Some(&owner_cookie), None)
        .await
        .json()["id"]
        .as_str()
        .expect("owner id")
        .to_owned();

    let started = app
        .send(
            Method::POST,
            "/api/chat/conversations/direct",
            Some(&owner_cookie),
            Some(json!({ "userId": member_id })),
        )
        .await;
    assert_eq!(started.status, StatusCode::OK);
    let conversation_id = started.json()["conversation"]["id"]
        .as_str()
        .expect("conversation id")
        .to_owned();
    assert_eq!(started.json()["conversation"]["kind"], "direct");

    // get-or-create is idempotent from either side.
    let started_again = app
        .send(
            Method::POST,
            "/api/chat/conversations/direct",
            Some(&member_cookie),
            Some(json!({ "userId": owner_id })),
        )
        .await;
    assert_eq!(started_again.status, StatusCode::OK);
    assert_eq!(
        started_again.json()["conversation"]["id"],
        conversation_id.as_str()
    );

    let sent = app
        .send(
            Method::POST,
            &format!("/api/chat/conversations/{conversation_id}/messages"),
            Some(&owner_cookie),
            Some(json!({ "body": "  halo Alice  " })),
        )
        .await;
    assert_eq!(sent.status, StatusCode::CREATED);
    let message = sent.json();
    assert_eq!(message["body"], "halo Alice");
    assert_eq!(message["senderId"], owner_id);
    assert_eq!(message["conversationId"], conversation_id);
    let message_id = message["id"].as_str().expect("message id").to_owned();

    let conversations = app
        .send(
            Method::GET,
            "/api/chat/conversations",
            Some(&member_cookie),
            None,
        )
        .await;
    assert_eq!(conversations.status, StatusCode::OK);
    let conversation = &conversations.json()["conversations"][0];
    assert_eq!(conversation["id"], conversation_id);
    assert_eq!(conversation["unreadCount"], 1);
    assert_eq!(conversation["lastMessage"]["body"], "halo Alice");
    assert_eq!(conversation["directPeer"]["id"], owner_id);

    let history = app
        .send(
            Method::GET,
            &format!("/api/chat/conversations/{conversation_id}/messages"),
            Some(&member_cookie),
            None,
        )
        .await;
    assert_eq!(history.status, StatusCode::OK);
    assert_eq!(history.json()["messages"].as_array().unwrap().len(), 1);

    let read = app
        .send(
            Method::POST,
            &format!("/api/chat/conversations/{conversation_id}/read"),
            Some(&member_cookie),
            Some(json!({ "upToMessageId": message_id })),
        )
        .await;
    assert_eq!(read.status, StatusCode::NO_CONTENT);

    let unread_after = app
        .send(
            Method::GET,
            "/api/chat/conversations",
            Some(&member_cookie),
            None,
        )
        .await;
    assert_eq!(unread_after.json()["conversations"][0]["unreadCount"], 0);

    let owner_detail = app
        .send(
            Method::GET,
            &format!("/api/chat/conversations/{conversation_id}"),
            Some(&owner_cookie),
            None,
        )
        .await;
    let member = owner_detail.json()["conversation"]["members"]
        .as_array()
        .expect("members")
        .iter()
        .find(|member| member["id"] == member_id)
        .cloned()
        .expect("member");
    assert_eq!(member["lastReadMessageId"], message_id);

    let other_id = app.create_account(&owner_cookie, "bob", "Bob").await;
    let other_cookie = app.login_ok("bob", MEMBER_PASSWORD).await;
    let not_member = app
        .send(
            Method::GET,
            &format!("/api/chat/conversations/{conversation_id}"),
            Some(&other_cookie),
            None,
        )
        .await;
    assert_eq!(not_member.status, StatusCode::NOT_FOUND);

    let to_self = app
        .send(
            Method::POST,
            "/api/chat/conversations/direct",
            Some(&owner_cookie),
            Some(json!({ "userId": owner_id })),
        )
        .await;
    assert_eq!(to_self.status, StatusCode::BAD_REQUEST);

    let unknown = app
        .send(
            Method::POST,
            "/api/chat/conversations/direct",
            Some(&owner_cookie),
            Some(json!({ "userId": "missing-user" })),
        )
        .await;
    assert_eq!(unknown.status, StatusCode::NOT_FOUND);

    let empty = app
        .send(
            Method::POST,
            &format!("/api/chat/conversations/{conversation_id}/messages"),
            Some(&owner_cookie),
            Some(json!({ "body": "   " })),
        )
        .await;
    assert_eq!(empty.status, StatusCode::BAD_REQUEST);

    let _ = other_id;
}

#[tokio::test]
async fn chat_history_supports_before_and_after_paging() {
    let app = TestApp::new().await;
    let owner_cookie = app.login_ok(OWNER, OWNER_PASSWORD).await;
    let member_id = app.create_member(&owner_cookie).await;
    let started = app
        .send(
            Method::POST,
            "/api/chat/conversations/direct",
            Some(&owner_cookie),
            Some(json!({ "userId": member_id })),
        )
        .await;
    let conversation_id = started.json()["conversation"]["id"]
        .as_str()
        .expect("conversation id")
        .to_owned();

    let mut ids = Vec::new();
    for body in ["m1", "m2", "m3"] {
        let sent = app
            .send(
                Method::POST,
                &format!("/api/chat/conversations/{conversation_id}/messages"),
                Some(&owner_cookie),
                Some(json!({ "body": body })),
            )
            .await;
        assert_eq!(sent.status, StatusCode::CREATED);
        ids.push(sent.json()["id"].as_str().expect("id").to_owned());
        // Keep created_at values distinct so the cursor is unambiguous.
        tokio::time::sleep(Duration::from_millis(15)).await;
    }

    let base = format!("/api/chat/conversations/{conversation_id}/messages");
    let newest = app
        .send(
            Method::GET,
            &format!("{base}?limit=2"),
            Some(&owner_cookie),
            None,
        )
        .await;
    let newest = newest.json();
    let bodies: Vec<&str> = newest["messages"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|message| message["body"].as_str())
        .collect();
    assert_eq!(bodies, ["m2", "m3"]);

    let older = app
        .send(
            Method::GET,
            &format!("{base}?limit=2&before={}", ids[1]),
            Some(&owner_cookie),
            None,
        )
        .await;
    assert_eq!(older.json()["messages"].as_array().unwrap().len(), 1);
    assert_eq!(older.json()["messages"][0]["body"], "m1");

    let after = app
        .send(
            Method::GET,
            &format!("{base}?limit=2&after={}", ids[0]),
            Some(&owner_cookie),
            None,
        )
        .await;
    let after_body = after.json();
    let after_bodies: Vec<&str> = after_body["messages"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|message| message["body"].as_str())
        .collect();
    assert_eq!(after_bodies, ["m2", "m3"]);

    let both = app
        .send(
            Method::GET,
            &format!("{base}?before={}&after={}", ids[1], ids[0]),
            Some(&owner_cookie),
            None,
        )
        .await;
    assert_eq!(both.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn chat_group_create_rename_members_and_delete() {
    let app = TestApp::new().await;
    let owner_cookie = app.login_ok(OWNER, OWNER_PASSWORD).await;
    let alice_id = app.create_member(&owner_cookie).await;
    let bob_id = app.create_account(&owner_cookie, "bob", "Bob").await;
    let dave_id = app.create_account(&owner_cookie, "dave", "Dave").await;
    let owner_id = app
        .send(Method::GET, "/api/auth/me", Some(&owner_cookie), None)
        .await
        .json()["id"]
        .as_str()
        .expect("owner id")
        .to_owned();
    let bob_cookie = app.login_ok("bob", MEMBER_PASSWORD).await;
    let dave_cookie = app.login_ok("dave", MEMBER_PASSWORD).await;

    let created = app
        .send(
            Method::POST,
            "/api/chat/conversations",
            Some(&owner_cookie),
            Some(json!({ "title": "Keluarga", "memberIds": [alice_id, bob_id] })),
        )
        .await;
    assert_eq!(created.status, StatusCode::CREATED);
    let group = created.json()["conversation"].clone();
    let group_id = group["id"].as_str().expect("group id").to_owned();
    assert_eq!(group["kind"], "group");
    assert_eq!(group["title"], "Keluarga");
    assert_eq!(group["memberCount"], 3);
    assert_eq!(group["createdBy"], owner_id);
    assert!(group["members"].as_array().unwrap().len() == 3);

    let alice_cookie = app.login_ok(MEMBER, MEMBER_PASSWORD).await;
    let alice_list = app
        .send(
            Method::GET,
            "/api/chat/conversations",
            Some(&alice_cookie),
            None,
        )
        .await;
    assert_eq!(alice_list.json()["conversations"][0]["id"], group_id);

    let renamed = app
        .send(
            Method::PATCH,
            &format!("/api/chat/conversations/{group_id}"),
            Some(&bob_cookie),
            Some(json!({ "title": "Keluarga Besar" })),
        )
        .await;
    assert_eq!(renamed.status, StatusCode::OK);
    assert_eq!(renamed.json()["conversation"]["title"], "Keluarga Besar");

    let first = app
        .send(
            Method::POST,
            &format!("/api/chat/conversations/{group_id}/messages"),
            Some(&owner_cookie),
            Some(json!({ "body": "sebelum Dave" })),
        )
        .await;
    assert_eq!(first.status, StatusCode::CREATED);

    let added = app
        .send(
            Method::POST,
            &format!("/api/chat/conversations/{group_id}/members"),
            Some(&owner_cookie),
            Some(json!({ "userIds": [dave_id] })),
        )
        .await;
    assert_eq!(added.status, StatusCode::OK);
    assert_eq!(added.json()["conversation"]["memberCount"], 4);

    let dave_list = app
        .send(
            Method::GET,
            "/api/chat/conversations",
            Some(&dave_cookie),
            None,
        )
        .await;
    let dave_group = &dave_list.json()["conversations"][0];
    assert_eq!(dave_group["id"], group_id);
    assert_eq!(dave_group["unreadCount"], 0);
    let dave_history = app
        .send(
            Method::GET,
            &format!("/api/chat/conversations/{group_id}/messages"),
            Some(&dave_cookie),
            None,
        )
        .await;
    assert_eq!(dave_history.json()["messages"][0]["body"], "sebelum Dave");

    // Any member can remove another member.
    let removed = app
        .send(
            Method::DELETE,
            &format!("/api/chat/conversations/{group_id}/members/{alice_id}"),
            Some(&bob_cookie),
            None,
        )
        .await;
    assert_eq!(removed.status, StatusCode::NO_CONTENT);
    let alice_after = app
        .send(
            Method::GET,
            &format!("/api/chat/conversations/{group_id}"),
            Some(&alice_cookie),
            None,
        )
        .await;
    assert_eq!(alice_after.status, StatusCode::NOT_FOUND);

    // Removing the creator transfers ownership to the earliest remaining member.
    let removed_creator = app
        .send(
            Method::DELETE,
            &format!("/api/chat/conversations/{group_id}/members/{owner_id}"),
            Some(&bob_cookie),
            None,
        )
        .await;
    assert_eq!(removed_creator.status, StatusCode::NO_CONTENT);
    let owner_after = app
        .send(
            Method::GET,
            &format!("/api/chat/conversations/{group_id}"),
            Some(&owner_cookie),
            None,
        )
        .await;
    assert_eq!(owner_after.status, StatusCode::NOT_FOUND);

    let bob_detail = app
        .send(
            Method::GET,
            &format!("/api/chat/conversations/{group_id}"),
            Some(&bob_cookie),
            None,
        )
        .await;
    assert_eq!(bob_detail.status, StatusCode::OK);
    assert_eq!(bob_detail.json()["conversation"]["createdBy"], bob_id);

    let deleted = app
        .send(
            Method::DELETE,
            &format!("/api/chat/conversations/{group_id}"),
            Some(&bob_cookie),
            None,
        )
        .await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT);
    let dave_after = app
        .send(
            Method::GET,
            &format!("/api/chat/conversations/{group_id}"),
            Some(&dave_cookie),
            None,
        )
        .await;
    assert_eq!(dave_after.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn chat_group_read_cursors_and_read_by() {
    let app = TestApp::new().await;
    let owner_cookie = app.login_ok(OWNER, OWNER_PASSWORD).await;
    let alice_id = app.create_member(&owner_cookie).await;
    let bob_id = app.create_account(&owner_cookie, "bob", "Bob").await;
    let alice_cookie = app.login_ok(MEMBER, MEMBER_PASSWORD).await;
    let bob_cookie = app.login_ok("bob", MEMBER_PASSWORD).await;

    let created = app
        .send(
            Method::POST,
            "/api/chat/conversations",
            Some(&owner_cookie),
            Some(json!({ "title": "Tim", "memberIds": [alice_id, bob_id] })),
        )
        .await;
    let group_id = created.json()["conversation"]["id"]
        .as_str()
        .expect("group id")
        .to_owned();

    let mut message_ids = Vec::new();
    for body in ["m1", "m2", "m3"] {
        let sent = app
            .send(
                Method::POST,
                &format!("/api/chat/conversations/{group_id}/messages"),
                Some(&owner_cookie),
                Some(json!({ "body": body })),
            )
            .await;
        message_ids.push(sent.json()["id"].as_str().expect("id").to_owned());
        tokio::time::sleep(Duration::from_millis(15)).await;
    }

    let alice_before = app
        .send(
            Method::GET,
            &format!("/api/chat/conversations/{group_id}"),
            Some(&alice_cookie),
            None,
        )
        .await;
    assert_eq!(alice_before.json()["conversation"]["unreadCount"], 3);
    let alice_member = alice_before.json()["conversation"]["members"]
        .as_array()
        .unwrap()
        .iter()
        .find(|member| member["id"] == alice_id)
        .cloned()
        .unwrap();
    assert!(alice_member["lastReadMessageId"].is_null());

    let read_m2 = app
        .send(
            Method::POST,
            &format!("/api/chat/conversations/{group_id}/read"),
            Some(&alice_cookie),
            Some(json!({ "upToMessageId": message_ids[1] })),
        )
        .await;
    assert_eq!(read_m2.status, StatusCode::NO_CONTENT);

    let owner_detail = app
        .send(
            Method::GET,
            &format!("/api/chat/conversations/{group_id}"),
            Some(&owner_cookie),
            None,
        )
        .await;
    let alice_member = owner_detail.json()["conversation"]["members"]
        .as_array()
        .unwrap()
        .iter()
        .find(|member| member["id"] == alice_id)
        .cloned()
        .unwrap();
    assert_eq!(alice_member["lastReadMessageId"], message_ids[1]);

    let alice_after_m2 = app
        .send(
            Method::GET,
            &format!("/api/chat/conversations/{group_id}"),
            Some(&alice_cookie),
            None,
        )
        .await;
    assert_eq!(alice_after_m2.json()["conversation"]["unreadCount"], 1);

    // A stale read does not move the cursor backwards.
    let stale = app
        .send(
            Method::POST,
            &format!("/api/chat/conversations/{group_id}/read"),
            Some(&alice_cookie),
            Some(json!({ "upToMessageId": message_ids[0] })),
        )
        .await;
    assert_eq!(stale.status, StatusCode::NO_CONTENT);
    let after_stale = app
        .send(
            Method::GET,
            &format!("/api/chat/conversations/{group_id}"),
            Some(&alice_cookie),
            None,
        )
        .await;
    let alice_member = after_stale.json()["conversation"]["members"]
        .as_array()
        .unwrap()
        .iter()
        .find(|member| member["id"] == alice_id)
        .cloned()
        .unwrap();
    assert_eq!(alice_member["lastReadMessageId"], message_ids[1]);

    let read_m3 = app
        .send(
            Method::POST,
            &format!("/api/chat/conversations/{group_id}/read"),
            Some(&alice_cookie),
            Some(json!({ "upToMessageId": message_ids[2] })),
        )
        .await;
    assert_eq!(read_m3.status, StatusCode::NO_CONTENT);
    let unread_after = app
        .send(
            Method::GET,
            &format!("/api/chat/conversations/{group_id}"),
            Some(&alice_cookie),
            None,
        )
        .await;
    assert_eq!(unread_after.json()["conversation"]["unreadCount"], 0);

    // A message from another conversation is not a valid cursor.
    let direct = app
        .send(
            Method::POST,
            "/api/chat/conversations/direct",
            Some(&owner_cookie),
            Some(json!({ "userId": bob_id })),
        )
        .await;
    let direct_id = direct.json()["conversation"]["id"]
        .as_str()
        .expect("direct id")
        .to_owned();
    let direct_message = app
        .send(
            Method::POST,
            &format!("/api/chat/conversations/{direct_id}/messages"),
            Some(&owner_cookie),
            Some(json!({ "body": "dm" })),
        )
        .await;
    let direct_message_id = direct_message.json()["id"]
        .as_str()
        .expect("direct message id")
        .to_owned();
    let wrong_cursor = app
        .send(
            Method::POST,
            &format!("/api/chat/conversations/{group_id}/read"),
            Some(&alice_cookie),
            Some(json!({ "upToMessageId": direct_message_id })),
        )
        .await;
    assert_eq!(wrong_cursor.status, StatusCode::NOT_FOUND);

    // The direct participant can still read its own conversation.
    let bob_read = app
        .send(
            Method::POST,
            &format!("/api/chat/conversations/{direct_id}/read"),
            Some(&bob_cookie),
            Some(json!({ "upToMessageId": direct_message_id })),
        )
        .await;
    assert_eq!(bob_read.status, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn chat_direct_fixed_membership_and_hide() {
    let app = TestApp::new().await;
    let owner_cookie = app.login_ok(OWNER, OWNER_PASSWORD).await;
    let alice_id = app.create_member(&owner_cookie).await;
    let alice_cookie = app.login_ok(MEMBER, MEMBER_PASSWORD).await;

    let started = app
        .send(
            Method::POST,
            "/api/chat/conversations/direct",
            Some(&owner_cookie),
            Some(json!({ "userId": alice_id })),
        )
        .await;
    let conversation_id = started.json()["conversation"]["id"]
        .as_str()
        .expect("conversation id")
        .to_owned();

    let rename = app
        .send(
            Method::PATCH,
            &format!("/api/chat/conversations/{conversation_id}"),
            Some(&owner_cookie),
            Some(json!({ "title": "Nope" })),
        )
        .await;
    assert_eq!(rename.status, StatusCode::BAD_REQUEST);

    let add = app
        .send(
            Method::POST,
            &format!("/api/chat/conversations/{conversation_id}/members"),
            Some(&owner_cookie),
            Some(json!({ "userIds": [alice_id] })),
        )
        .await;
    assert_eq!(add.status, StatusCode::BAD_REQUEST);

    let remove = app
        .send(
            Method::DELETE,
            &format!("/api/chat/conversations/{conversation_id}/members/{alice_id}"),
            Some(&owner_cookie),
            None,
        )
        .await;
    assert_eq!(remove.status, StatusCode::BAD_REQUEST);

    app.send(
        Method::POST,
        &format!("/api/chat/conversations/{conversation_id}/messages"),
        Some(&owner_cookie),
        Some(json!({ "body": "pertama" })),
    )
    .await;

    let hidden = app
        .send(
            Method::DELETE,
            &format!("/api/chat/conversations/{conversation_id}"),
            Some(&alice_cookie),
            None,
        )
        .await;
    assert_eq!(hidden.status, StatusCode::NO_CONTENT);

    let alice_list = app
        .send(
            Method::GET,
            "/api/chat/conversations",
            Some(&alice_cookie),
            None,
        )
        .await;
    assert!(
        alice_list.json()["conversations"]
            .as_array()
            .unwrap()
            .is_empty()
    );

    let owner_list = app
        .send(
            Method::GET,
            "/api/chat/conversations",
            Some(&owner_cookie),
            None,
        )
        .await;
    assert_eq!(owner_list.json()["conversations"][0]["id"], conversation_id);

    app.send(
        Method::POST,
        &format!("/api/chat/conversations/{conversation_id}/messages"),
        Some(&owner_cookie),
        Some(json!({ "body": "kedua" })),
    )
    .await;

    let alice_resurfaced = app
        .send(
            Method::GET,
            "/api/chat/conversations",
            Some(&alice_cookie),
            None,
        )
        .await;
    assert_eq!(
        alice_resurfaced.json()["conversations"][0]["id"],
        conversation_id
    );
    assert_eq!(
        alice_resurfaced.json()["conversations"][0]["unreadCount"],
        2
    );

    // Starting the direct conversation again makes it visible.
    let restarted = app
        .send(
            Method::POST,
            "/api/chat/conversations/direct",
            Some(&alice_cookie),
            Some(json!({ "userId": owner_id(&app, &owner_cookie).await })),
        )
        .await;
    assert_eq!(restarted.status, StatusCode::OK);
    assert_eq!(restarted.json()["conversation"]["id"], conversation_id);
}

async fn owner_id(app: &TestApp, owner_cookie: &str) -> String {
    app.send(Method::GET, "/api/auth/me", Some(owner_cookie), None)
        .await
        .json()["id"]
        .as_str()
        .expect("owner id")
        .to_owned()
}

#[tokio::test]
async fn chat_validation_limits() {
    let app = TestApp::new().await;
    let owner_cookie = app.login_ok(OWNER, OWNER_PASSWORD).await;
    let alice_id = app.create_member(&owner_cookie).await;
    let owner_id = owner_id(&app, &owner_cookie).await;

    let empty_title = app
        .send(
            Method::POST,
            "/api/chat/conversations",
            Some(&owner_cookie),
            Some(json!({ "title": "  ", "memberIds": [alice_id] })),
        )
        .await;
    assert_eq!(empty_title.status, StatusCode::BAD_REQUEST);

    let long_title = app
        .send(
            Method::POST,
            "/api/chat/conversations",
            Some(&owner_cookie),
            Some(json!({ "title": "x".repeat(81), "memberIds": [alice_id] })),
        )
        .await;
    assert_eq!(long_title.status, StatusCode::BAD_REQUEST);

    let no_members = app
        .send(
            Method::POST,
            "/api/chat/conversations",
            Some(&owner_cookie),
            Some(json!({ "title": "Kosong", "memberIds": [] })),
        )
        .await;
    assert_eq!(no_members.status, StatusCode::BAD_REQUEST);

    let self_member = app
        .send(
            Method::POST,
            "/api/chat/conversations",
            Some(&owner_cookie),
            Some(json!({ "title": "Sendiri", "memberIds": [owner_id] })),
        )
        .await;
    assert_eq!(self_member.status, StatusCode::BAD_REQUEST);

    let unknown = app
        .send(
            Method::POST,
            "/api/chat/conversations",
            Some(&owner_cookie),
            Some(json!({ "title": "Hantu", "memberIds": ["missing-user"] })),
        )
        .await;
    assert_eq!(unknown.status, StatusCode::NOT_FOUND);

    let created = app
        .send(
            Method::POST,
            "/api/chat/conversations",
            Some(&owner_cookie),
            Some(json!({ "title": "Tim", "memberIds": [alice_id] })),
        )
        .await;
    let group_id = created.json()["conversation"]["id"]
        .as_str()
        .expect("group id")
        .to_owned();

    let empty_body = app
        .send(
            Method::POST,
            &format!("/api/chat/conversations/{group_id}/messages"),
            Some(&owner_cookie),
            Some(json!({ "body": "  " })),
        )
        .await;
    assert_eq!(empty_body.status, StatusCode::BAD_REQUEST);

    let long_body = app
        .send(
            Method::POST,
            &format!("/api/chat/conversations/{group_id}/messages"),
            Some(&owner_cookie),
            Some(json!({ "body": "x".repeat(4_001) })),
        )
        .await;
    assert_eq!(long_body.status, StatusCode::BAD_REQUEST);

    let both_cursors = app
        .send(
            Method::GET,
            &format!("/api/chat/conversations/{group_id}/messages?before=x&after=y"),
            Some(&owner_cookie),
            None,
        )
        .await;
    assert_eq!(both_cursors.status, StatusCode::BAD_REQUEST);

    let bad_cursor = app
        .send(
            Method::GET,
            &format!("/api/chat/conversations/{group_id}/messages?before=missing-message"),
            Some(&owner_cookie),
            None,
        )
        .await;
    assert_eq!(bad_cursor.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn chat_events_streams_a_ready_event_and_marks_the_user_online() {
    let app = TestApp::new().await;
    let owner_cookie = app.login_ok(OWNER, OWNER_PASSWORD).await;
    let member_id = app.create_member(&owner_cookie).await;
    let member_cookie = app.login_ok(MEMBER, MEMBER_PASSWORD).await;

    let response = app
        .call(Method::GET, "/api/chat/events", Some(&member_cookie), None)
        .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()[header::CONTENT_TYPE],
        "text/event-stream"
    );
    assert_eq!(
        response.headers()[header::CACHE_CONTROL],
        "no-cache, no-transform"
    );
    assert_eq!(response.headers()["x-accel-buffering"], "no");

    let mut body = response.into_body();
    let frame = tokio::time::timeout(Duration::from_secs(2), body.frame())
        .await
        .expect("ready frame timed out")
        .expect("body frame")
        .expect("ready data");
    let text = String::from_utf8_lossy(&frame.into_data().expect("data frame")).into_owned();
    assert!(text.contains("event: ready"), "ready event: {text}");
    assert!(text.contains(&member_id), "ready payload: {text}");

    let users = app
        .send(Method::GET, "/api/chat/users", Some(&owner_cookie), None)
        .await;
    let member = users.json()["users"]
        .as_array()
        .expect("users")
        .iter()
        .find(|user| user["id"] == member_id)
        .cloned()
        .expect("member listed");
    assert_eq!(member["online"], true);
}

#[tokio::test]
async fn vault_unlock_locks_and_isolates_items_per_account() {
    let app = TestApp::new().await;
    let owner_cookie = app.login_ok(OWNER, OWNER_PASSWORD).await;
    app.create_member(&owner_cookie).await;
    let member_cookie = app.login_ok(MEMBER, MEMBER_PASSWORD).await;

    let locked = app
        .send(Method::GET, "/api/vault", Some(&owner_cookie), None)
        .await;
    assert_eq!(locked.status, StatusCode::LOCKED);

    let wrong = app
        .send(
            Method::POST,
            "/api/vault/unlock",
            Some(&owner_cookie),
            Some(json!({ "password": MEMBER_PASSWORD })),
        )
        .await;
    assert_eq!(wrong.status, StatusCode::FORBIDDEN);

    let unlocked = app
        .send(
            Method::POST,
            "/api/vault/unlock",
            Some(&owner_cookie),
            Some(json!({ "password": OWNER_PASSWORD })),
        )
        .await;
    assert_eq!(unlocked.status, StatusCode::OK);
    assert_eq!(unlocked.json()["unlocked"], true);

    let created = app
        .send(
            Method::POST,
            "/api/vault",
            Some(&owner_cookie),
            Some(json!({
                "kind": "credential",
                "title": "Email",
                "username": "owner@example.test",
                "secret": "correct horse battery staple",
            })),
        )
        .await;
    assert_eq!(created.status, StatusCode::CREATED);
    let item_id = created.json()["id"].as_str().expect("item id").to_owned();
    assert_eq!(created.json()["secret"], "correct horse battery staple");

    let list = app
        .send(Method::GET, "/api/vault", Some(&owner_cookie), None)
        .await;
    assert_eq!(list.json()["items"].as_array().unwrap().len(), 1);

    let member_unlock = app
        .send(
            Method::POST,
            "/api/vault/unlock",
            Some(&member_cookie),
            Some(json!({ "password": MEMBER_PASSWORD })),
        )
        .await;
    assert_eq!(member_unlock.status, StatusCode::OK);

    let member_list = app
        .send(Method::GET, "/api/vault", Some(&member_cookie), None)
        .await;
    assert_eq!(member_list.json()["items"].as_array().unwrap().len(), 0);

    let cross_update = app
        .send(
            Method::PATCH,
            &format!("/api/vault/{item_id}"),
            Some(&member_cookie),
            Some(json!({ "kind": "credential", "title": "Hijack" })),
        )
        .await;
    assert_eq!(cross_update.status, StatusCode::NOT_FOUND);

    let cross_delete = app
        .send(
            Method::DELETE,
            &format!("/api/vault/{item_id}"),
            Some(&member_cookie),
            None,
        )
        .await;
    assert_eq!(cross_delete.status, StatusCode::NOT_FOUND);

    let lock = app
        .send(Method::POST, "/api/vault/lock", Some(&owner_cookie), None)
        .await;
    assert_eq!(lock.status, StatusCode::NO_CONTENT);

    let locked_again = app
        .send(Method::GET, "/api/vault", Some(&owner_cookie), None)
        .await;
    assert_eq!(locked_again.status, StatusCode::LOCKED);

    let status = app
        .send(Method::GET, "/api/vault/status", Some(&owner_cookie), None)
        .await;
    assert_eq!(status.json()["unlocked"], false);
}

#[tokio::test]
async fn vault_unlock_is_throttled_per_account_and_clears_on_success() {
    let app = TestApp::new().await;
    let owner_cookie = app.login_ok(OWNER, OWNER_PASSWORD).await;
    app.create_member(&owner_cookie).await;
    let member_cookie = app.login_ok(MEMBER, MEMBER_PASSWORD).await;

    // The first four wrong passwords are ordinary failures.
    for _ in 0..4 {
        let reply = app.unlock(&owner_cookie, MEMBER_PASSWORD).await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN);
    }

    // The fifth trips the throttle and advertises a retry delay.
    let blocked = app.unlock(&owner_cookie, MEMBER_PASSWORD).await;
    assert_eq!(blocked.status, StatusCode::TOO_MANY_REQUESTS);
    assert!(blocked.headers.contains_key(header::RETRY_AFTER));

    // A correct password is still rejected while the account is blocked.
    let still_blocked = app.unlock(&owner_cookie, OWNER_PASSWORD).await;
    assert_eq!(still_blocked.status, StatusCode::TOO_MANY_REQUESTS);

    // The counter is per account: another account is unaffected.
    let member_unlock = app.unlock(&member_cookie, MEMBER_PASSWORD).await;
    assert_eq!(member_unlock.status, StatusCode::OK);

    // Four failures followed by a success, then one more failure: the count was
    // cleared by the success, so this stays a wrong-password response.
    for _ in 0..4 {
        let reply = app.unlock(&member_cookie, OWNER_PASSWORD).await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN);
    }
    let cleared = app.unlock(&member_cookie, MEMBER_PASSWORD).await;
    assert_eq!(cleared.status, StatusCode::OK);
    let after_clear = app.unlock(&member_cookie, OWNER_PASSWORD).await;
    assert_eq!(after_clear.status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn password_reset_clears_the_vault_unlock_throttle() {
    let app = TestApp::new().await;
    let owner_cookie = app.login_ok(OWNER, OWNER_PASSWORD).await;
    let member_id = app.create_member(&owner_cookie).await;
    let member_cookie = app.login_ok(MEMBER, MEMBER_PASSWORD).await;

    for _ in 0..5 {
        let wrong = app.unlock(&member_cookie, OWNER_PASSWORD).await;
        assert!(
            wrong.status == StatusCode::FORBIDDEN || wrong.status == StatusCode::TOO_MANY_REQUESTS
        );
    }
    let blocked = app.unlock(&member_cookie, MEMBER_PASSWORD).await;
    assert_eq!(blocked.status, StatusCode::TOO_MANY_REQUESTS);

    let new_password = "member-password-456";
    let reset = app
        .send(
            Method::POST,
            &format!("/api/users/{member_id}/password"),
            Some(&owner_cookie),
            Some(json!({ "password": new_password })),
        )
        .await;
    assert_eq!(reset.status, StatusCode::NO_CONTENT);

    // The reset revokes the old session; the new password unlocks immediately.
    let new_cookie = app.login_ok(MEMBER, new_password).await;
    let unlocked = app.unlock(&new_cookie, new_password).await;
    assert_eq!(unlocked.status, StatusCode::OK);
}

#[tokio::test]
async fn arisan_group_draw_and_reset_are_scoped_to_the_owner() {
    let app = TestApp::new().await;
    let owner_cookie = app.login_ok(OWNER, OWNER_PASSWORD).await;
    app.create_member(&owner_cookie).await;
    let member_cookie = app.login_ok(MEMBER, MEMBER_PASSWORD).await;

    let created = app
        .send(
            Method::POST,
            "/api/arisan",
            Some(&owner_cookie),
            Some(json!({ "name": "Arisan Kantor" })),
        )
        .await;
    assert_eq!(created.status, StatusCode::CREATED);
    let group_id = created.json()["id"].as_str().expect("group id").to_owned();

    for name in ["Budi", "Siti"] {
        let participant = app
            .send(
                Method::POST,
                &format!("/api/arisan/{group_id}/participants"),
                Some(&owner_cookie),
                Some(json!({ "name": name })),
            )
            .await;
        assert_eq!(participant.status, StatusCode::CREATED, "{name}");
    }

    let past = (chrono::Utc::now() - chrono::Duration::days(1)).to_rfc3339();
    let settings = app
        .send(
            Method::PUT,
            &format!("/api/arisan/{group_id}/settings"),
            Some(&owner_cookie),
            Some(json!({
                "name": "Arisan Kantor",
                "amount": 100_000,
                "cadence": "weekly",
                "nextDrawAt": past,
                "raceDurationSeconds": 5,
            })),
        )
        .await;
    assert_eq!(settings.status, StatusCode::OK);
    assert_eq!(settings.json()["participantCount"], 2);

    let cross_account = app
        .send(
            Method::GET,
            &format!("/api/arisan/{group_id}"),
            Some(&member_cookie),
            None,
        )
        .await;
    assert_eq!(cross_account.status, StatusCode::NOT_FOUND);

    let draw = app
        .send(
            Method::POST,
            &format!("/api/arisan/{group_id}/draw"),
            Some(&owner_cookie),
            None,
        )
        .await;
    assert_eq!(draw.status, StatusCode::OK);
    let draw_body = draw.json();
    let winner = draw_body["winner"]["name"].as_str().expect("winner name");
    assert!(winner == "Budi" || winner == "Siti");
    assert_eq!(draw_body["draws"].as_array().unwrap().len(), 1);
    assert_eq!(draw_body["group"]["winnerCount"], 1);

    let reset = app
        .send(
            Method::POST,
            &format!("/api/arisan/{group_id}/draws/latest/reset"),
            Some(&owner_cookie),
            None,
        )
        .await;
    assert_eq!(reset.status, StatusCode::OK);
    let reset_body = reset.json();
    assert_eq!(reset_body["draws"].as_array().unwrap().len(), 0);
    assert_eq!(reset_body["group"]["winnerCount"], 0);
    assert!(
        reset_body["participants"]
            .as_array()
            .unwrap()
            .iter()
            .all(|participant| participant["wonAt"].is_null())
    );
}

#[tokio::test]
async fn billsplit_crud_and_ownership() {
    let app = TestApp::new().await;
    let owner_cookie = app.login_ok(OWNER, OWNER_PASSWORD).await;
    app.create_member(&owner_cookie).await;
    let member_cookie = app.login_ok(MEMBER, MEMBER_PASSWORD).await;

    let input = json!({
        "merchant": "Ajwad Resto Kebayoran",
        "note": "",
        "items": [
            {"id": "1", "name": "KBM Kabsah", "qty": 1, "unitPrice": 145000, "assigned": ["a"]},
            {"id": "2", "name": "Mango (Jus)", "qty": 1, "unitPrice": 35000, "assigned": ["a", "b"]},
            {"id": "3", "name": "Umm Ali", "qty": 1, "unitPrice": 35000, "assigned": ["b"]}
        ],
        "participants": [
            {"id": "a", "name": "Anton", "isPayer": true, "paid": false},
            {"id": "b", "name": "Budi", "isPayer": false, "paid": false}
        ],
        "fees": {"servicePct": 5.0, "taxPct": 10.0, "reportedTotal": null},
        "taxIncluded": false
    });

    let created = app
        .send(
            Method::POST,
            "/api/billsplit/bills",
            Some(&owner_cookie),
            Some(input.clone()),
        )
        .await;
    assert_eq!(created.status, StatusCode::CREATED);
    let body = created.json();
    assert_eq!(body["merchant"], "Ajwad Resto Kebayoran");
    assert_eq!(body["split"]["subtotal"], 215_000);
    assert_eq!(body["split"]["service"], 10_750);
    assert_eq!(body["split"]["tax"], 21_500);
    assert_eq!(body["split"]["total"], 247_250);
    let shares = body["split"]["shares"].as_array().unwrap();
    assert_eq!(shares.len(), 2);
    let share_sum: i64 = shares.iter().map(|s| s["total"].as_i64().unwrap()).sum();
    assert_eq!(share_sum, 247_250);
    assert!(body["split"]["unassigned"].as_array().unwrap().is_empty());
    let id = body["id"].as_str().expect("bill id").to_owned();

    // list includes the new bill
    let listed = app
        .send(
            Method::GET,
            "/api/billsplit/bills",
            Some(&owner_cookie),
            None,
        )
        .await;
    assert_eq!(listed.status, StatusCode::OK);
    assert_eq!(listed.json()["bills"].as_array().unwrap().len(), 1);

    // member cannot see or change the owner's bill
    let other_get = app
        .send(
            Method::GET,
            &format!("/api/billsplit/bills/{id}"),
            Some(&member_cookie),
            None,
        )
        .await;
    assert_eq!(other_get.status, StatusCode::NOT_FOUND);
    let other_del = app
        .send(
            Method::DELETE,
            &format!("/api/billsplit/bills/{id}"),
            Some(&member_cookie),
            None,
        )
        .await;
    assert_eq!(other_del.status, StatusCode::NOT_FOUND);

    // update: assign everything to Anton and mark Budi paid
    let mut updated_input = input.clone();
    updated_input["items"][1]["assigned"] = json!(["a", "b"]);
    updated_input["participants"][1]["paid"] = json!(true);
    let updated = app
        .send(
            Method::PATCH,
            &format!("/api/billsplit/bills/{id}"),
            Some(&owner_cookie),
            Some(updated_input.clone()),
        )
        .await;
    assert_eq!(updated.status, StatusCode::OK);
    let body = updated.json();
    assert_eq!(body["participants"][1]["paid"], true);
    assert_eq!(body["split"]["total"], 247_250);

    // delete then 404
    let deleted = app
        .send(
            Method::DELETE,
            &format!("/api/billsplit/bills/{id}"),
            Some(&owner_cookie),
            None,
        )
        .await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT);
    let gone = app
        .send(
            Method::GET,
            &format!("/api/billsplit/bills/{id}"),
            Some(&owner_cookie),
            None,
        )
        .await;
    assert_eq!(gone.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn billsplit_rejects_invalid_input() {
    let app = TestApp::new().await;
    let owner_cookie = app.login_ok(OWNER, OWNER_PASSWORD).await;
    let input = json!({
        "merchant": "   ",
        "items": [],
        "participants": [],
        "fees": {"servicePct": 0.0, "taxPct": 0.0}
    });
    let res = app
        .send(
            Method::POST,
            "/api/billsplit/bills",
            Some(&owner_cookie),
            Some(input.clone()),
        )
        .await;
    assert_eq!(res.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn billsplit_share_is_public() {
    let app = TestApp::new().await;
    let owner_cookie = app.login_ok(OWNER, OWNER_PASSWORD).await;

    let input = json!({
        "merchant": "Ajwad Resto",
        "items": [{"id": "1", "name": "Kopi", "qty": 1, "unitPrice": 100000, "assigned": ["a"]}],
        "participants": [{"id": "a", "name": "Anton", "isPayer": true, "paid": false}],
        "fees": {"servicePct": 5.0, "taxPct": 10.0, "reportedTotal": null},
        "taxIncluded": false
    });
    let created = app
        .send(
            Method::POST,
            "/api/billsplit/bills",
            Some(&owner_cookie),
            Some(input),
        )
        .await;
    assert_eq!(created.status, StatusCode::CREATED);
    let id = created.json()["id"].as_str().unwrap().to_owned();

    let share = app
        .send(
            Method::POST,
            &format!("/api/billsplit/bills/{id}/share"),
            Some(&owner_cookie),
            None,
        )
        .await;
    assert_eq!(share.status, StatusCode::OK);
    let token = share.json()["token"].as_str().unwrap().to_owned();
    assert!(token.len() >= 8);

    // public: no cookie needed
    let public = app
        .send(
            Method::GET,
            &format!("/api/billsplit/share/{token}"),
            None,
            None,
        )
        .await;
    assert_eq!(public.status, StatusCode::OK);
    let body = public.json();
    assert_eq!(body["merchant"], "Ajwad Resto");
    assert_eq!(body["split"]["total"], 115_000);
    assert_eq!(body["split"]["shares"][0]["participantId"], "a");
    assert!(body.get("owner").is_none());

    // unknown token → 404
    let unknown = app
        .send(Method::GET, "/api/billsplit/share/abcd1234xyz", None, None)
        .await;
    assert_eq!(unknown.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn billsplit_ocr_status_and_image_unconfigured() {
    let app = TestApp::new().await;
    let owner_cookie = app.login_ok(OWNER, OWNER_PASSWORD).await;

    let status = app
        .send(
            Method::GET,
            "/api/billsplit/ocr/status",
            Some(&owner_cookie),
            None,
        )
        .await;
    assert_eq!(status.status, StatusCode::OK);
    assert_eq!(status.json()["enabled"], false);

    let image = app
        .send(
            Method::POST,
            "/api/billsplit/ocr/image",
            Some(&owner_cookie),
            Some(json!({"image": "AAAA", "mime": "image/jpeg"})),
        )
        .await;
    assert_eq!(image.status, StatusCode::SERVICE_UNAVAILABLE);

    let unauth = app
        .send(Method::GET, "/api/billsplit/ocr/status", None, None)
        .await;
    assert_eq!(unauth.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn billsplit_receipt_parse() {
    let app = TestApp::new().await;
    let owner_cookie = app.login_ok(OWNER, OWNER_PASSWORD).await;

    // Build a small receipt from OCR-style lines; the heuristic parser turns
    // them into items + tax + total without AI.
    let lines = json!([
        {"text": "Ajwad Resto Kebayoran", "x": 0.25, "y": 0.14, "w": 0.5, "h": 0.01},
        {"text": "KBM Kabsah", "x": 0.05, "y": 0.20, "w": 0.2, "h": 0.01},
        {"text": "1 Porsi x Rp 145.000,00", "x": 0.12, "y": 0.22, "w": 0.4, "h": 0.01},
        {"text": "Mango (Jus)", "x": 0.05, "y": 0.30, "w": 0.2, "h": 0.01},
        {"text": "2 Porsi x Rp 35.000,00", "x": 0.12, "y": 0.32, "w": 0.4, "h": 0.01},
        {"text": "Service fee 5%", "x": 0.08, "y": 0.60, "w": 0.2, "h": 0.01},
        {"text": "PB 10%", "x": 0.08, "y": 0.62, "w": 0.2, "h": 0.01},
        {"text": "TOTAL Rp 247.250,00", "x": 0.4, "y": 0.66, "w": 0.4, "h": 0.01}
    ]);

    let res = app
        .send(
            Method::POST,
            "/api/billsplit/receipt/parse",
            Some(&owner_cookie),
            Some(json!({"lines": lines, "useAi": false})),
        )
        .await;
    assert_eq!(res.status, StatusCode::OK);
    let body = res.json();
    let receipt = &body["receipt"];
    assert_eq!(receipt["merchant"], "Ajwad Resto Kebayoran");
    assert_eq!(receipt["items"].as_array().unwrap().len(), 2);
    assert_eq!(receipt["items"][0]["name"], "KBM Kabsah");
    assert_eq!(receipt["items"][0]["qty"], 1);
    assert_eq!(receipt["items"][0]["unitPrice"], 145_000);
    assert_eq!(receipt["items"][1]["qty"], 2);
    assert_eq!(receipt["servicePct"], 5.0);
    assert_eq!(receipt["taxPct"], 10.0);
    assert_eq!(receipt["reportedTotal"], 247_250);
    assert_eq!(receipt["aiUsed"], false);

    // Empty input → 400.
    let empty = app
        .send(
            Method::POST,
            "/api/billsplit/receipt/parse",
            Some(&owner_cookie),
            Some(json!({"lines": [], "useAi": false})),
        )
        .await;
    assert_eq!(empty.status, StatusCode::BAD_REQUEST);

    // Unauthenticated is rejected.
    let unauth = app
        .send(
            Method::POST,
            "/api/billsplit/receipt/parse",
            None,
            Some(json!({"lines": [], "useAi": false})),
        )
        .await;
    assert_eq!(unauth.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn billsplit_tax_included_round_trip() {
    let app = TestApp::new().await;
    let owner_cookie = app.login_ok(OWNER, OWNER_PASSWORD).await;
    let input = json!({
        "merchant": "A",
        "items": [{"id":"1","name":"Nasi","qty":1,"unitPrice":115000,"assigned":["p1"]}],
        "participants": [{"id":"p1","name":"Anton","isPayer":true}],
        "fees": {"servicePct":5.0,"taxPct":10.0,"reportedTotal":null},
        "taxIncluded": true
    });
    let created = app
        .send(
            Method::POST,
            "/api/billsplit/bills",
            Some(&owner_cookie),
            Some(input.clone()),
        )
        .await;
    assert_eq!(created.status, StatusCode::CREATED);
    assert_eq!(created.json()["split"]["total"], 115000);
    let id = created.json()["id"].as_str().unwrap().to_owned();

    // Update to exclusive → total becomes 132250.
    let mut excl = input.clone();
    excl["taxIncluded"] = json!(false);
    let updated = app
        .send(
            Method::PATCH,
            &format!("/api/billsplit/bills/{id}"),
            Some(&owner_cookie),
            Some(excl),
        )
        .await;
    assert_eq!(updated.status, StatusCode::OK);
    assert_eq!(updated.json()["split"]["total"], 132250);

    // GET returns the same.
    let got = app
        .send(
            Method::GET,
            &format!("/api/billsplit/bills/{id}"),
            Some(&owner_cookie),
            None,
        )
        .await;
    assert_eq!(got.json()["split"]["total"], 132250);
    assert_eq!(got.json()["taxIncluded"], false);
}

#[tokio::test]
async fn billsplit_total_follows_items_not_reported_total() {
    let app = TestApp::new().await;
    let owner_cookie = app.login_ok(OWNER, OWNER_PASSWORD).await;
    // Struk tertulis 1.000.000, tapi satu item 200.000 belum masuk → total
    // harus mengikuti item (800.000 di mode inklusif), bukan terkunci ke struk.
    let input = json!({
        "merchant": "A",
        "items": [{"id":"1","name":"Nasi","qty":1,"unitPrice":800000,"assigned":["p1"]}],
        "participants": [{"id":"p1","name":"Anton","isPayer":true}],
        "fees": {"servicePct":0.0,"taxPct":0.0,"extraFee":25000,"reportedTotal":1000000},
        "taxIncluded": true
    });
    let created = app
        .send(
            Method::POST,
            "/api/billsplit/bills",
            Some(&owner_cookie),
            Some(input),
        )
        .await;
    assert_eq!(created.status, StatusCode::CREATED);
    let body = created.json();
    assert_eq!(body["fees"]["reportedTotal"], 1_000_000);
    assert_eq!(body["split"]["total"], 800_000);
    assert_eq!(body["split"]["other"], 0);

    // Mode eksklusif: item + service + pajak + biaya lain = 800.000 + 40.000 + 80.000 + 25.000.
    let id = body["id"].as_str().unwrap().to_owned();
    let input = json!({
        "merchant": "A",
        "items": [{"id":"1","name":"Nasi","qty":1,"unitPrice":800000,"assigned":["p1"]}],
        "participants": [{"id":"p1","name":"Anton","isPayer":true}],
        "fees": {"servicePct":5.0,"taxPct":10.0,"extraFee":25000,"reportedTotal":1000000},
        "taxIncluded": false
    });
    let updated = app
        .send(
            Method::PATCH,
            &format!("/api/billsplit/bills/{id}"),
            Some(&owner_cookie),
            Some(input),
        )
        .await;
    assert_eq!(updated.status, StatusCode::OK);
    let body = updated.json();
    assert_eq!(body["split"]["subtotal"], 800_000);
    assert_eq!(body["split"]["service"], 40_000);
    assert_eq!(body["split"]["tax"], 80_000);
    assert_eq!(body["split"]["other"], 25_000);
    assert_eq!(body["split"]["total"], 945_000);
    assert_eq!(body["split"]["shares"][0]["total"], 945_000);
}

#[tokio::test]
async fn billsplit_ocr_prompt_versions() {
    let app = TestApp::new().await;
    let owner_cookie = app.login_ok(OWNER, OWNER_PASSWORD).await;

    // Fresh account: no custom prompt, the built-in default is exposed.
    let initial = app
        .send(
            Method::GET,
            "/api/billsplit/ocr/settings",
            Some(&owner_cookie),
            None,
        )
        .await;
    assert_eq!(initial.status, StatusCode::OK);
    let body = initial.json();
    assert!(body["prompt"].is_null());
    assert_eq!(body["activeVersion"], serde_json::Value::Null);
    assert!(body["versions"].as_array().unwrap().is_empty());
    assert!(body["defaultPrompt"].as_str().unwrap().contains("JSON"));

    // Save v1.
    let v1 = app
        .send(
            Method::PUT,
            "/api/billsplit/ocr/settings",
            Some(&owner_cookie),
            Some(json!({"prompt": "Prompt satu: baca struk.", "note": "awal"})),
        )
        .await;
    assert_eq!(v1.status, StatusCode::OK);
    let body = v1.json();
    assert_eq!(body["activeVersion"], 1);
    assert_eq!(body["prompt"], "Prompt satu: baca struk.");
    let versions = body["versions"].as_array().unwrap();
    assert_eq!(versions.len(), 1);
    assert_eq!(versions[0]["active"], true);

    // Save v2 → active becomes v2, v1 keeps history.
    let v2 = app
        .send(
            Method::PUT,
            "/api/billsplit/ocr/settings",
            Some(&owner_cookie),
            Some(json!({"prompt": "Prompt dua: lebih ketat.", "note": "tweak"})),
        )
        .await;
    let body = v2.json();
    assert_eq!(body["activeVersion"], 2);
    let versions = body["versions"].as_array().unwrap();
    assert_eq!(versions.len(), 2);
    assert_eq!(versions[0]["version"], 2);
    assert_eq!(versions[1]["active"], false);
    let v1_id = versions[1]["id"].as_str().unwrap().to_owned();

    // Status reflects the custom prompt.
    let status = app
        .send(
            Method::GET,
            "/api/billsplit/ocr/status",
            Some(&owner_cookie),
            None,
        )
        .await;
    assert_eq!(status.json()["customPrompt"], true);
    assert_eq!(status.json()["promptVersion"], 2);

    // Activate v1 again.
    let act = app
        .send(
            Method::POST,
            &format!("/api/billsplit/ocr/settings/versions/{v1_id}/activate"),
            Some(&owner_cookie),
            None,
        )
        .await;
    assert_eq!(act.status, StatusCode::OK);
    assert_eq!(act.json()["activeVersion"], 1);
    assert_eq!(act.json()["prompt"], "Prompt satu: baca struk.");

    // Deleting the active version is rejected.
    let del_active = app
        .send(
            Method::DELETE,
            &format!("/api/billsplit/ocr/settings/versions/{v1_id}"),
            Some(&owner_cookie),
            None,
        )
        .await;
    assert_eq!(del_active.status, StatusCode::BAD_REQUEST);

    // Validation and isolation.
    let empty = app
        .send(
            Method::PUT,
            "/api/billsplit/ocr/settings",
            Some(&owner_cookie),
            Some(json!({"prompt": "   "})),
        )
        .await;
    assert_eq!(empty.status, StatusCode::BAD_REQUEST);
    let unauth = app
        .send(Method::GET, "/api/billsplit/ocr/settings", None, None)
        .await;
    assert_eq!(unauth.status, StatusCode::UNAUTHORIZED);
    app.create_member(&owner_cookie).await;
    let member_cookie = app.login_ok(MEMBER, MEMBER_PASSWORD).await;
    let other = app
        .send(
            Method::GET,
            "/api/billsplit/ocr/settings",
            Some(&member_cookie),
            None,
        )
        .await;
    assert!(other.json()["versions"].as_array().unwrap().is_empty());

    // Reset removes all versions.
    let reset = app
        .send(
            Method::DELETE,
            "/api/billsplit/ocr/settings",
            Some(&owner_cookie),
            None,
        )
        .await;
    assert_eq!(reset.status, StatusCode::OK);
    assert!(reset.json()["prompt"].is_null());
    assert!(reset.json()["versions"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn roles_are_exposed_and_owner_has_all_permissions() {
    let app = TestApp::new().await;
    let owner_cookie = app.login_ok(OWNER, OWNER_PASSWORD).await;

    let me = app
        .send(Method::GET, "/api/auth/me", Some(&owner_cookie), None)
        .await;
    assert_eq!(me.json()["role"], "owner");
    let perms = me.json()["permissions"]
        .as_array()
        .expect("permissions")
        .clone();
    for perm in [
        "notes",
        "billsplit",
        "users",
        "ai",
        "arisan",
        "vault",
        "chat",
    ] {
        assert!(perms.iter().any(|p| p == perm), "owner has {perm}");
    }

    let roles = app
        .send(Method::GET, "/api/roles", Some(&owner_cookie), None)
        .await;
    assert_eq!(roles.status, StatusCode::OK);
    let roles_body = roles.json();
    let names: Vec<&str> = roles_body["roles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["name"].as_str().unwrap())
        .collect();
    for name in ["owner", "admin", "member", "guest"] {
        assert!(names.contains(&name), "role {name} exists");
    }

    // A member has the regular features but no users/ai.
    app.create_member(&owner_cookie).await;
    let member_cookie = app.login_ok(MEMBER, MEMBER_PASSWORD).await;
    let member_me = app
        .send(Method::GET, "/api/auth/me", Some(&member_cookie), None)
        .await;
    assert_eq!(member_me.json()["role"], "member");
    let member_perms = member_me.json()["permissions"].as_array().unwrap().clone();
    assert!(member_perms.iter().any(|p| p == "billsplit"));
    assert!(!member_perms.iter().any(|p| p == "users" || p == "ai"));
    let denied = app
        .send(Method::GET, "/api/users", Some(&member_cookie), None)
        .await;
    assert_eq!(denied.status, StatusCode::FORBIDDEN);
    let denied_ai = app
        .send(Method::GET, "/api/ai/config", Some(&member_cookie), None)
        .await;
    assert_eq!(denied_ai.status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn admin_can_manage_users_but_not_owner_or_promote() {
    let app = TestApp::new().await;
    let owner_cookie = app.login_ok(OWNER, OWNER_PASSWORD).await;

    // Create an admin account through the API.
    let created = app
        .send(
            Method::POST,
            "/api/users",
            Some(&owner_cookie),
            Some(json!({
                "username": "admin1",
                "displayName": "Admin One",
                "password": "admin-password-123",
                "role": "admin"
            })),
        )
        .await;
    assert_eq!(created.status, StatusCode::CREATED);
    assert_eq!(created.json()["role"], "admin");
    let admin_id = created.json()["id"].as_str().unwrap().to_owned();

    let admin_cookie = app.login_ok("admin1", "admin-password-123").await;

    // Admin sees the user list and creates a member.
    let list = app
        .send(Method::GET, "/api/users", Some(&admin_cookie), None)
        .await;
    assert_eq!(list.status, StatusCode::OK);
    let made = app
        .send(
            Method::POST,
            "/api/users",
            Some(&admin_cookie),
            Some(json!({"username": "bob", "displayName": "Bob", "password": "bob-password-123"})),
        )
        .await;
    assert_eq!(made.status, StatusCode::CREATED);
    assert_eq!(made.json()["role"], "member");

    // Admin may not create or promote an owner, and cannot touch the owner.
    let make_owner = app
        .send(
            Method::POST,
            "/api/users",
            Some(&admin_cookie),
            Some(json!({"username": "evil", "displayName": "Evil", "password": "evil-password-123", "role": "owner"})),
        )
        .await;
    assert_eq!(make_owner.status, StatusCode::FORBIDDEN);

    let bobs_id = made.json()["id"].as_str().unwrap().to_owned();
    let promote = app
        .send(
            Method::PATCH,
            &format!("/api/users/{bobs_id}"),
            Some(&admin_cookie),
            Some(json!({"role": "owner"})),
        )
        .await;
    assert_eq!(promote.status, StatusCode::FORBIDDEN);

    let owner_id = {
        let users = app
            .send(Method::GET, "/api/users", Some(&admin_cookie), None)
            .await;
        users.json()["users"]
            .as_array()
            .unwrap()
            .iter()
            .find(|u| u["username"] == OWNER)
            .map(|u| u["id"].as_str().unwrap().to_owned())
            .unwrap()
    };
    let touch_owner = app
        .send(
            Method::PATCH,
            &format!("/api/users/{owner_id}"),
            Some(&admin_cookie),
            Some(json!({"displayName": "Hacked"})),
        )
        .await;
    assert_eq!(touch_owner.status, StatusCode::FORBIDDEN);

    // Owner cannot demote the last owner.
    let demote = app
        .send(
            Method::PATCH,
            &format!("/api/users/{owner_id}"),
            Some(&owner_cookie),
            Some(json!({"role": "member"})),
        )
        .await;
    assert_eq!(demote.status, StatusCode::BAD_REQUEST);

    // Admin cannot use AI (owner-only).
    let ai = app
        .send(Method::GET, "/api/ai/config", Some(&admin_cookie), None)
        .await;
    assert_eq!(ai.status, StatusCode::FORBIDDEN);
    let _ = admin_id;
}

#[tokio::test]
async fn guest_can_create_a_bill_without_login_and_is_blocked_elsewhere() {
    let app = TestApp::new().await;

    // No cookie: the API creates a guest token and returns its cookie.
    let first = app
        .send(Method::GET, "/api/billsplit/bills", None, None)
        .await;
    assert_eq!(first.status, StatusCode::OK);
    let guest = first.guest_cookie().expect("guest cookie");
    assert!(guest.starts_with("my_notes_guest="));
    assert_eq!(first.json()["bills"].as_array().unwrap().len(), 0);

    let input = json!({
        "merchant": "Warung",
        "items": [{"id": "1", "name": "Nasi", "qty": 1, "unitPrice": 15000, "assigned": ["p1"]}],
        "participants": [{"id": "p1", "name": "Tamu", "isPayer": true}],
        "fees": {"servicePct": 0.0, "taxPct": 0.0},
        "taxIncluded": true
    });
    let created = app
        .send(
            Method::POST,
            "/api/billsplit/bills",
            Some(&guest),
            Some(input.clone()),
        )
        .await;
    assert_eq!(created.status, StatusCode::CREATED);

    // The same guest cookie sees its bill; a fresh guest does not.
    let listed = app
        .send(Method::GET, "/api/billsplit/bills", Some(&guest), None)
        .await;
    assert_eq!(listed.json()["bills"].as_array().unwrap().len(), 1);
    let other = app
        .send(
            Method::GET,
            "/api/billsplit/bills",
            Some("my_notes_guest=someone-else"),
            None,
        )
        .await;
    assert_eq!(other.json()["bills"].as_array().unwrap().len(), 0);

    // Guest can share its own bill.
    let bill_id = created.json()["id"].as_str().unwrap().to_owned();
    let share = app
        .send(
            Method::POST,
            &format!("/api/billsplit/bills/{bill_id}/share"),
            Some(&guest),
            None,
        )
        .await;
    assert_eq!(share.status, StatusCode::OK);
    assert!(!share.json()["token"].as_str().unwrap().is_empty());

    // Everything else still requires a session.
    for path in [
        "/api/notes",
        "/api/arisan",
        "/api/vault/status",
        "/api/chat/users",
    ] {
        let reply = app.send(Method::GET, path, Some(&guest), None).await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{path}");
    }
}

#[tokio::test]
async fn guest_bill_limit_is_enforced() {
    let app = TestApp::new().await;
    let guest = app
        .send(Method::GET, "/api/billsplit/bills", None, None)
        .await
        .guest_cookie()
        .expect("guest cookie");

    let input = json!({
        "merchant": "Warung",
        "items": [{"id": "1", "name": "Nasi", "qty": 1, "unitPrice": 10000, "assigned": ["p1"]}],
        "participants": [{"id": "p1", "name": "Tamu", "isPayer": true}],
        "fees": {"servicePct": 0.0, "taxPct": 0.0},
        "taxIncluded": true
    });

    // Default limit is 5.
    for index in 0..5 {
        let reply = app
            .send(
                Method::POST,
                "/api/billsplit/bills",
                Some(&guest),
                Some(input.clone()),
            )
            .await;
        assert_eq!(reply.status, StatusCode::CREATED, "bill {index}");
    }
    let sixth = app
        .send(
            Method::POST,
            "/api/billsplit/bills",
            Some(&guest),
            Some(input),
        )
        .await;
    assert_eq!(sixth.status, StatusCode::FORBIDDEN);
    assert!(
        sixth.json()["error"]
            .as_str()
            .unwrap()
            .contains("maksimal 5 bill")
    );
}
