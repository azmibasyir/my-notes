use std::net::IpAddr;
use std::time::Duration;

use anyhow::{Context, Result};
use reqwest::Client;
use serde::{Deserialize, Serialize};

use crate::config::TurnstileConfig;

const SITEVERIFY_URL: &str = "https://challenges.cloudflare.com/turnstile/v0/siteverify";
const TIMEOUT: Duration = Duration::from_secs(10);

/// Why a challenge was not accepted.
#[derive(Debug)]
pub enum VerifyError {
    /// Cloudflare answered, but the token is invalid, expired, reused, or did
    /// not come from the expected site/action.
    Rejected(String),
    /// Siteverify could not be reached or returned something unusable. Login
    /// fails closed in this case.
    Unavailable(anyhow::Error),
}

/// Server-side Turnstile verifier. Tokens are single use and short lived, so
/// every login needs a fresh one from the widget. No `Debug` derive: the
/// struct holds the secret key.
#[derive(Clone)]
pub struct Turnstile {
    client: Client,
    secret_key: String,
    expected_hostname: Option<String>,
    expected_action: Option<String>,
}

#[derive(Debug, Serialize)]
struct SiteverifyForm<'a> {
    secret: &'a str,
    response: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    remoteip: Option<&'a str>,
}

#[derive(Debug, Deserialize)]
struct SiteverifyResponse {
    #[serde(default)]
    success: bool,
    #[serde(default)]
    hostname: Option<String>,
    #[serde(default)]
    action: Option<String>,
    #[serde(default, rename = "error-codes")]
    error_codes: Vec<String>,
}

impl Turnstile {
    pub fn new(config: &TurnstileConfig) -> Result<Self> {
        let client = Client::builder()
            .timeout(TIMEOUT)
            .build()
            .context("failed to build the Turnstile HTTP client")?;

        Ok(Self {
            client,
            secret_key: config.secret_key.clone(),
            expected_hostname: config.expected_hostname.clone(),
            expected_action: config.action.clone(),
        })
    }

    pub async fn verify(&self, token: &str, remote_ip: Option<IpAddr>) -> Result<(), VerifyError> {
        let token = token.trim();
        if token.is_empty() {
            return Err(VerifyError::Rejected("missing token".to_owned()));
        }

        let remote_ip = remote_ip.map(|ip| ip.to_string());
        let form = SiteverifyForm {
            secret: &self.secret_key,
            response: token,
            remoteip: remote_ip.as_deref(),
        };

        let response = self
            .client
            .post(SITEVERIFY_URL)
            .form(&form)
            .send()
            .await
            .map_err(|error| VerifyError::Unavailable(error.into()))?;

        if !response.status().is_success() {
            return Err(VerifyError::Unavailable(anyhow::anyhow!(
                "siteverify returned HTTP {}",
                response.status()
            )));
        }

        let body: SiteverifyResponse = response
            .json()
            .await
            .map_err(|error| VerifyError::Unavailable(error.into()))?;

        self.validate(&body)
    }

    fn validate(&self, body: &SiteverifyResponse) -> Result<(), VerifyError> {
        if !body.success {
            let codes = body.error_codes.join(", ");
            return Err(VerifyError::Rejected(if codes.is_empty() {
                "challenge failed".to_owned()
            } else {
                codes
            }));
        }

        if self
            .expected_hostname
            .as_deref()
            .is_some_and(|expected| body.hostname.as_deref() != Some(expected))
        {
            return Err(VerifyError::Rejected("hostname mismatch".to_owned()));
        }

        if self
            .expected_action
            .as_deref()
            .is_some_and(|expected| body.action.as_deref() != Some(expected))
        {
            return Err(VerifyError::Rejected("action mismatch".to_owned()));
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verifier(expected_hostname: Option<&str>) -> Turnstile {
        Turnstile::new(&TurnstileConfig {
            site_key: "test-site-key".to_owned(),
            secret_key: "test-secret-key".to_owned(),
            expected_hostname: expected_hostname.map(ToOwned::to_owned),
            action: Some("login".to_owned()),
        })
        .expect("HTTP client builds")
    }

    fn response(hostname: Option<&str>, action: Option<&str>) -> SiteverifyResponse {
        SiteverifyResponse {
            success: true,
            hostname: hostname.map(ToOwned::to_owned),
            action: action.map(ToOwned::to_owned),
            error_codes: Vec::new(),
        }
    }

    #[test]
    fn accepts_a_matching_response() {
        let result = verifier(Some("notes.example.com"))
            .validate(&response(Some("notes.example.com"), Some("login")));
        assert!(result.is_ok());
    }

    #[test]
    fn accepts_any_hostname_when_not_configured() {
        let result = verifier(None).validate(&response(Some("elsewhere.example"), Some("login")));
        assert!(result.is_ok());
    }

    #[test]
    fn rejects_a_failed_challenge_and_keeps_the_error_codes() {
        let mut body = response(Some("notes.example.com"), Some("login"));
        body.success = false;
        body.error_codes = vec!["timeout-or-duplicate".to_owned()];

        match verifier(None).validate(&body) {
            Err(VerifyError::Rejected(reason)) => assert_eq!(reason, "timeout-or-duplicate"),
            other => panic!("expected rejection, got {other:?}"),
        }
    }

    #[test]
    fn rejects_a_hostname_mismatch() {
        let result = verifier(Some("notes.example.com"))
            .validate(&response(Some("evil.example"), Some("login")));
        assert!(matches!(result, Err(VerifyError::Rejected(_))));
    }

    #[test]
    fn rejects_a_missing_or_wrong_action() {
        let verifier = verifier(None);
        assert!(matches!(
            verifier.validate(&response(Some("notes.example.com"), None)),
            Err(VerifyError::Rejected(_))
        ));
        assert!(matches!(
            verifier.validate(&response(Some("notes.example.com"), Some("register"))),
            Err(VerifyError::Rejected(_))
        ));
    }
}
