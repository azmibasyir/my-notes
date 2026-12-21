use std::env;
use std::net::SocketAddr;
use std::path::PathBuf;

use anyhow::{Context, Result, bail};

use crate::ai::config::AiConfig;

/// Upper bound for a remembered login. Cookie and database expiry use it so a
/// stolen session cannot live longer than this.
pub const MAX_SESSION_DAYS: i64 = 90;

/// Optional Cloudflare Turnstile settings. Both keys must be configured for
/// the challenge to be enforced.
#[derive(Clone)]
pub struct TurnstileConfig {
    pub site_key: String,
    pub secret_key: String,
    pub expected_hostname: Option<String>,
    pub action: Option<String>,
}

// `Config` derives `Debug`; never let the secret reach a log line.
impl std::fmt::Debug for TurnstileConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TurnstileConfig")
            .field("site_key", &self.site_key)
            .field("secret_key", &"<redacted>")
            .field("expected_hostname", &self.expected_hostname)
            .field("action", &self.action)
            .finish()
    }
}

/// Runtime settings for the API.
#[derive(Debug, Clone)]
pub struct Config {
    pub http_addr: SocketAddr,
    pub database_url: String,
    pub cors_allowed_origins: Vec<String>,
    pub log_level: String,
    pub auth_username: String,
    pub auth_password: String,
    pub session_days: i64,
    pub session_short_hours: i64,
    pub cookie_secure: bool,
    pub vault_key_file: PathBuf,
    pub vault_unlock_minutes: i64,
    pub turnstile: Option<TurnstileConfig>,
    pub ai: AiConfig,
    /// OCR provider for receipt scanning (BagiBill), configured separately
    /// from the AI assistant provider chain. Empty when disabled.
    pub ocr: OcrConfig,
    /// BagiBill guest (anonymous visitor) settings.
    pub billsplit: BillsplitConfig,
}

/// Anonymous guest mode for BagiBill. A guest is a visitor without a login;
/// the API issues an opaque cookie token and stores only its hash.
#[derive(Debug, Clone)]
pub struct BillsplitConfig {
    /// Allow visitors without a session to use BagiBill as `guest`.
    pub guest_enabled: bool,
    /// Max bills a guest may own; `0` = unlimited.
    pub guest_max_bills: i64,
    /// Guest cookie/data lifetime in days; `0` = never expires.
    pub guest_ttl_days: i64,
}

impl Default for BillsplitConfig {
    fn default() -> Self {
        Self {
            guest_enabled: true,
            guest_max_bills: 5,
            guest_ttl_days: 30,
        }
    }
}

impl BillsplitConfig {
    pub fn from_env() -> Self {
        Self {
            guest_enabled: parse_bool(&get_env("BILLSPLIT_GUEST_ENABLED", "true")),
            guest_max_bills: get_env("BILLSPLIT_GUEST_MAX_BILLS", "5")
                .parse()
                .unwrap_or(5),
            guest_ttl_days: get_env("BILLSPLIT_GUEST_TTL_DAYS", "30")
                .parse()
                .unwrap_or(30),
        }
    }
}

/// Separate configuration for the receipt OCR/vision service. It uses its own
/// provider endpoint and API key so operators can plug an OCR-specific service
/// (or a vision-capable model) without touching `AI_PROVIDERS`.
#[derive(Debug, Clone, Default)]
pub struct OcrConfig {
    /// Provider protocol: `openai` (chat completions with image) or `none`.
    pub protocol: String,
    pub base_url: String,
    pub api_key: String,
    pub model: String,
    pub timeout_seconds: u64,
    /// Optional extra system prompt sent with every OCR request.
    pub prompt: Option<String>,
}

impl OcrConfig {
    pub fn from_env() -> Self {
        let enabled = parse_bool(&get_env("OCR_ENABLED", "false"));
        if !enabled {
            return Self::default();
        }
        let protocol = get_env("OCR_PROTOCOL", "openai").to_lowercase();
        let base_url = get_env("OCR_BASE_URL", "")
            .trim()
            .trim_end_matches('/')
            .to_owned();
        let api_key = env::var("OCR_API_KEY")
            .unwrap_or_default()
            .trim()
            .to_owned();
        let model = get_env("OCR_MODEL", "").trim().to_owned();
        let timeout_seconds = get_env("OCR_TIMEOUT_SECONDS", "45").parse().unwrap_or(45);
        let prompt = optional_env("OCR_PROMPT");
        Self {
            protocol,
            base_url,
            api_key,
            model,
            timeout_seconds,
            prompt,
        }
    }

    pub fn is_ready(&self) -> bool {
        !self.base_url.is_empty() && !self.api_key.is_empty() && !self.model.is_empty()
    }
}

impl Config {
    /// Loads `.env` (when present) and validates the process environment.
    pub fn load() -> Result<Self> {
        let _ = dotenvy::dotenv();

        let turnstile = match (
            optional_env("TURNSTILE_SITE_KEY"),
            optional_env("TURNSTILE_SECRET_KEY"),
        ) {
            (Some(site_key), Some(secret_key)) => Some(TurnstileConfig {
                site_key,
                secret_key,
                expected_hostname: optional_env("TURNSTILE_EXPECTED_HOSTNAME"),
                action: optional_env("TURNSTILE_ACTION").or_else(|| Some("login".to_owned())),
            }),
            (None, None) => None,
            _ => bail!("TURNSTILE_SITE_KEY and TURNSTILE_SECRET_KEY must be set together"),
        };

        let config = Self {
            http_addr: get_env("HTTP_ADDR", "127.0.0.1:8090")
                .parse()
                .context("HTTP_ADDR must be a valid host:port (for example 127.0.0.1:8090)")?,
            database_url: get_env("DATABASE_URL", "sqlite://data/my-notes.db"),
            cors_allowed_origins: split_and_trim(&get_env(
                "CORS_ALLOWED_ORIGINS",
                "http://localhost:5173,http://127.0.0.1:5173,http://localhost:4173,http://127.0.0.1:4173",
            )),
            log_level: get_env("LOG_LEVEL", "info").to_lowercase(),
            auth_username: get_env("AUTH_USERNAME", "").trim().to_owned(),
            // Passwords are not trimmed: leading/trailing spaces are valid characters.
            auth_password: env::var("AUTH_PASSWORD").unwrap_or_default(),
            session_days: get_env("SESSION_DAYS", "90")
                .parse()
                .context("SESSION_DAYS must be a whole number of days")?,
            session_short_hours: get_env("SESSION_SHORT_HOURS", "12")
                .parse()
                .context("SESSION_SHORT_HOURS must be a whole number of hours")?,
            cookie_secure: parse_bool(&get_env("COOKIE_SECURE", "false")),
            vault_key_file: PathBuf::from(
                get_env("VAULT_KEY_FILE", "data/vault.key")
                    .trim()
                    .to_owned(),
            ),
            vault_unlock_minutes: get_env("VAULT_UNLOCK_MINUTES", "15")
                .parse()
                .context("VAULT_UNLOCK_MINUTES must be a whole number of minutes")?,
            turnstile,
            ai: AiConfig::from_env().context("invalid AI configuration")?,
            ocr: OcrConfig::from_env(),
            billsplit: BillsplitConfig::from_env(),
        };

        config.validate()?;
        Ok(config)
    }

    fn validate(&self) -> Result<()> {
        if self.database_url.trim().is_empty() {
            bail!("DATABASE_URL is required");
        }
        if self.cors_allowed_origins.is_empty() {
            bail!("CORS_ALLOWED_ORIGINS must contain at least one origin");
        }
        for origin in &self.cors_allowed_origins {
            if !origin.starts_with("http://") && !origin.starts_with("https://") {
                bail!("invalid CORS origin {origin:?}: must start with http:// or https://");
            }
        }
        if !matches!(self.log_level.as_str(), "debug" | "info" | "warn" | "error") {
            bail!("LOG_LEVEL must be one of: debug, info, warn, error");
        }
        if self.auth_username.is_empty() {
            bail!("AUTH_USERNAME is required");
        }
        if self.auth_password.chars().count() < 8 {
            bail!("AUTH_PASSWORD must be at least 8 characters");
        }
        if !(1..=MAX_SESSION_DAYS).contains(&self.session_days) {
            bail!("SESSION_DAYS must be between 1 and {MAX_SESSION_DAYS}");
        }
        if !(1..=720).contains(&self.session_short_hours) {
            bail!("SESSION_SHORT_HOURS must be between 1 and 720");
        }
        if self.vault_key_file.as_os_str().is_empty() {
            bail!("VAULT_KEY_FILE is required");
        }
        if !(1..=60).contains(&self.vault_unlock_minutes) {
            bail!("VAULT_UNLOCK_MINUTES must be between 1 and 60");
        }
        if self.billsplit.guest_max_bills < 0 {
            bail!("BILLSPLIT_GUEST_MAX_BILLS must be 0 or greater");
        }
        if self.billsplit.guest_ttl_days < 0 {
            bail!("BILLSPLIT_GUEST_TTL_DAYS must be 0 or greater");
        }
        Ok(())
    }
}

fn get_env(key: &str, fallback: &str) -> String {
    match env::var(key) {
        Ok(value) if !value.trim().is_empty() => value,
        _ => fallback.to_owned(),
    }
}

fn optional_env(key: &str) -> Option<String> {
    env::var(key)
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn split_and_trim(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

fn parse_bool(raw: &str) -> bool {
    matches!(raw.to_lowercase().as_str(), "true" | "1" | "yes" | "on")
}
