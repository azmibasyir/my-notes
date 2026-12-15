use std::collections::BTreeMap;
use std::env;
use std::fmt;

use anyhow::{Result, bail};
use serde::Deserialize;

/// Provider protocol the adapter speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AiProtocol {
    Openai,
    Anthropic,
}

impl AiProtocol {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Openai => "openai",
            Self::Anthropic => "anthropic",
        }
    }
}

/// Per-token prices in the provider's billing currency, quoted per 1M tokens.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiPricing {
    pub input_per_million: f64,
    pub output_per_million: f64,
    pub currency: String,
}

/// One entry in the ordered provider chain.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiProviderConfig {
    pub id: String,
    #[serde(default)]
    pub label: Option<String>,
    pub protocol: AiProtocol,
    #[serde(default)]
    pub base_url: String,
    #[serde(default)]
    pub api_key: String,
    #[serde(default)]
    pub model: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub pricing: Option<AiPricing>,
    /// Defaults to `2023-06-01` for the Anthropic protocol.
    #[serde(default)]
    pub anthropic_version: Option<String>,
    /// `x-api-key` (Anthropic default) or `bearer` (OpenAI default).
    #[serde(default)]
    pub auth_header: Option<String>,
    #[serde(default)]
    pub extra_headers: BTreeMap<String, String>,
    /// Optional per-attempt cap; it can never exceed the global budget.
    #[serde(default)]
    pub timeout_seconds: Option<u64>,
}

impl AiProviderConfig {
    pub fn label(&self) -> &str {
        self.label.as_deref().unwrap_or(&self.id)
    }

    pub fn uses_bearer_auth(&self) -> bool {
        match self.auth_header.as_deref() {
            Some(header) => header.eq_ignore_ascii_case("bearer"),
            None => self.protocol == AiProtocol::Openai,
        }
    }

    pub fn anthropic_version(&self) -> &str {
        self.anthropic_version.as_deref().unwrap_or("2023-06-01")
    }
}

// `Config` derives `Debug`, so keys and custom headers must never be printed.
impl fmt::Debug for AiProviderConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AiProviderConfig")
            .field("id", &self.id)
            .field("label", &self.label)
            .field("protocol", &self.protocol)
            .field("base_url", &self.base_url)
            .field("api_key", &"<redacted>")
            .field("model", &self.model)
            .field("enabled", &self.enabled)
            .field("pricing", &self.pricing)
            .field("anthropic_version", &self.anthropic_version)
            .field("auth_header", &self.auth_header)
            .field("extra_headers", &"<redacted>")
            .field("timeout_seconds", &self.timeout_seconds)
            .finish()
    }
}

#[derive(Debug, Clone)]
pub struct AiConfig {
    pub enabled: bool,
    pub providers: Vec<AiProviderConfig>,
    pub request_timeout_seconds: u64,
    pub first_token_timeout_seconds: u64,
    pub max_output_tokens: u32,
    pub max_input_chars: usize,
    pub context_messages: usize,
    pub max_message_chars: usize,
    pub rpm_per_user: u32,
    pub daily_requests_per_user: i64,
    pub daily_tokens_per_user: i64,
    pub stream_checkpoint_ms: u64,
}

impl Default for AiConfig {
    fn default() -> Self {
        Self::disabled()
    }
}

impl AiConfig {
    pub fn disabled() -> Self {
        Self {
            enabled: false,
            providers: Vec::new(),
            request_timeout_seconds: 60,
            first_token_timeout_seconds: 20,
            max_output_tokens: 1024,
            max_input_chars: 12_000,
            context_messages: 20,
            max_message_chars: 8_000,
            rpm_per_user: 10,
            daily_requests_per_user: 100,
            daily_tokens_per_user: 100_000,
            stream_checkpoint_ms: 1_000,
        }
    }

    /// Reads `AI_*` variables. When `AI_ENABLED` is false the provider list is
    /// deliberately not parsed, so the feature can ship dark without a valid
    /// provider configuration.
    pub fn from_env() -> Result<Self> {
        let enabled = parse_bool(&get_env("AI_ENABLED", "false"));
        if !enabled {
            return Ok(Self::disabled());
        }

        let raw = optional_env("AI_PROVIDERS")
            .ok_or_else(|| anyhow::anyhow!("AI_PROVIDERS is required when AI_ENABLED=true"))?;
        let providers = parse_providers(&raw)?;
        if !providers.iter().any(|provider| provider.enabled) {
            bail!("AI_PROVIDERS must contain at least one enabled provider");
        }

        let request_timeout_seconds = parse_number("AI_REQUEST_TIMEOUT_SECONDS", "60", 1, 300)?;
        let first_token_timeout_seconds = parse_number(
            "AI_FIRST_TOKEN_TIMEOUT_SECONDS",
            "20",
            1,
            request_timeout_seconds,
        )?;

        Ok(Self {
            enabled,
            providers,
            request_timeout_seconds,
            first_token_timeout_seconds,
            max_output_tokens: parse_number("AI_MAX_OUTPUT_TOKENS", "1024", 1, 32_000)?,
            max_input_chars: parse_number("AI_MAX_INPUT_CHARS", "12000", 1_000, 200_000)? as usize,
            context_messages: parse_number("AI_CONTEXT_MESSAGES", "20", 1, 100)? as usize,
            max_message_chars: parse_number("AI_MAX_MESSAGE_CHARS", "8000", 1, 100_000)? as usize,
            rpm_per_user: parse_number("AI_RPM_PER_USER", "10", 1, 1_000)?,
            daily_requests_per_user: parse_number(
                "AI_DAILY_REQUESTS_PER_USER",
                "100",
                1,
                1_000_000,
            )?,
            daily_tokens_per_user: parse_number(
                "AI_DAILY_TOKENS_PER_USER",
                "100000",
                1,
                1_000_000_000,
            )?,
            stream_checkpoint_ms: parse_number("AI_STREAM_CHECKPOINT_MS", "1000", 100, 10_000)?,
        })
    }

    pub fn enabled_providers(&self) -> impl Iterator<Item = &AiProviderConfig> {
        self.providers.iter().filter(|provider| provider.enabled)
    }

    pub fn is_ready(&self) -> bool {
        self.enabled && self.providers.iter().any(|provider| provider.enabled)
    }
}

/// Parses and validates the `AI_PROVIDERS` JSON array. Kept separate from env
/// reading so it can be unit tested without touching process state.
pub fn parse_providers(raw: &str) -> Result<Vec<AiProviderConfig>> {
    let mut providers: Vec<AiProviderConfig> = serde_json::from_str(raw)
        .map_err(|error| anyhow::anyhow!("AI_PROVIDERS is not valid JSON: {error}"))?;
    if providers.is_empty() {
        bail!("AI_PROVIDERS must not be empty");
    }
    if providers.len() > 8 {
        bail!("AI_PROVIDERS supports at most 8 providers");
    }

    let mut seen = std::collections::HashSet::new();
    for provider in &mut providers {
        validate_provider(provider)?;
        if !seen.insert(provider.id.clone()) {
            bail!("AI_PROVIDERS contains duplicate id {:?}", provider.id);
        }
    }
    Ok(providers)
}

fn validate_provider(provider: &mut AiProviderConfig) -> Result<()> {
    if !valid_id(&provider.id) {
        bail!(
            "AI_PROVIDERS id {:?} must match [a-z0-9][a-z0-9_-]{{0,31}}",
            provider.id
        );
    }
    let context = provider.id.clone();

    provider.base_url = provider.base_url.trim().trim_end_matches('/').to_owned();
    if provider.base_url.is_empty() {
        bail!("AI_PROVIDERS[{context}]: baseUrl is required");
    }
    if !provider.base_url.starts_with("http://") && !provider.base_url.starts_with("https://") {
        bail!("AI_PROVIDERS[{context}]: baseUrl must start with http:// or https://");
    }
    if provider.api_key.trim().is_empty() {
        bail!("AI_PROVIDERS[{context}]: apiKey is required");
    }
    if provider.model.trim().is_empty() {
        bail!("AI_PROVIDERS[{context}]: model is required");
    }
    if let Some(header) = provider.auth_header.as_deref()
        && !header.eq_ignore_ascii_case("bearer")
        && !header.eq_ignore_ascii_case("x-api-key")
    {
        bail!("AI_PROVIDERS[{context}]: authHeader must be \"bearer\" or \"x-api-key\"");
    }
    if let Some(timeout) = provider.timeout_seconds
        && !(1..=300).contains(&timeout)
    {
        bail!("AI_PROVIDERS[{context}]: timeoutSeconds must be between 1 and 300");
    }
    if let Some(pricing) = provider.pricing.as_mut() {
        if !pricing.input_per_million.is_finite()
            || pricing.input_per_million < 0.0
            || !pricing.output_per_million.is_finite()
            || pricing.output_per_million < 0.0
        {
            bail!("AI_PROVIDERS[{context}]: pricing values must be non-negative numbers");
        }
        pricing.currency = pricing.currency.trim().to_uppercase();
        if pricing.currency.len() != 3 {
            bail!("AI_PROVIDERS[{context}]: pricing.currency must be a 3-letter ISO code");
        }
    }
    Ok(())
}

fn valid_id(id: &str) -> bool {
    let mut chars = id.chars();
    match chars.next() {
        Some(first) if first.is_ascii_lowercase() || first.is_ascii_digit() => {}
        _ => return false,
    }
    id.len() <= 32
        && chars.all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_' || ch == '-')
}

fn default_true() -> bool {
    true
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

fn parse_bool(raw: &str) -> bool {
    matches!(raw.to_lowercase().as_str(), "true" | "1" | "yes" | "on")
}

fn parse_number<T>(key: &str, fallback: &str, min: T, max: T) -> Result<T>
where
    T: std::str::FromStr + PartialOrd + Copy + std::fmt::Display,
{
    let raw = get_env(key, fallback);
    let value = raw
        .parse::<T>()
        .map_err(|_| anyhow::anyhow!("{key} must be a number"))?;
    if value < min || value > max {
        bail!("{key} must be between {min} and {max}");
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUMOPOD: &str = r#"{
        "id": "sumopod",
        "protocol": "openai",
        "baseUrl": "https://ai.sumopod.com/v1/",
        "apiKey": "secret-one",
        "model": "model-one",
        "pricing": { "inputPerMillion": 1.5, "outputPerMillion": 2.0, "currency": "idr" }
    }"#;

    #[test]
    fn parses_both_protocols_and_normalizes_fields() {
        let raw = format!(
            "[{SUMOPOD}, {{
                \"id\": \"deepseek\",
                \"protocol\": \"anthropic\",
                \"baseUrl\": \"https://api.deepseek.com/anthropic\",
                \"apiKey\": \"secret-two\",
                \"model\": \"model-two\",
                \"enabled\": false
            }}]"
        );
        let providers = parse_providers(&raw).expect("providers");
        assert_eq!(providers.len(), 2);
        assert_eq!(providers[0].base_url, "https://ai.sumopod.com/v1");
        assert_eq!(providers[0].pricing.as_ref().unwrap().currency, "IDR");
        assert_eq!(providers[1].protocol, AiProtocol::Anthropic);
        assert!(!providers[1].enabled);
    }

    #[test]
    fn debug_redacts_keys_and_headers() {
        let mut providers = parse_providers(&format!("[{SUMOPOD}]")).expect("providers");
        providers[0]
            .extra_headers
            .insert("x-custom".to_owned(), "super-secret".to_owned());
        let rendered = format!("{:?}", providers[0]);
        assert!(!rendered.contains("secret-one"));
        assert!(!rendered.contains("super-secret"));
        assert!(rendered.contains("<redacted>"));
    }

    #[test]
    fn rejects_duplicate_ids_and_bad_urls() {
        let duplicate = format!("[{SUMOPOD}, {SUMOPOD}]");
        assert!(parse_providers(&duplicate).is_err());

        let bad_url = SUMOPOD.replace("https://ai.sumopod.com/v1/", "ftp://example.com");
        assert!(parse_providers(&format!("[{bad_url}]")).is_err());
    }

    #[test]
    fn rejects_missing_required_fields() {
        let missing_key = SUMOPOD.replace("secret-one", "");
        assert!(parse_providers(&format!("[{missing_key}]")).is_err());

        let missing_model = SUMOPOD.replace("model-one", "");
        assert!(parse_providers(&format!("[{missing_model}]")).is_err());
    }
}
