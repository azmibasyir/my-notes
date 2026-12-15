use axum::Json;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde_json::json;

/// Every fallible handler returns this type. It renders a small
/// `{ "error": "..." }` body, and logs internal details instead of leaking them.
#[derive(Debug)]
pub enum AppError {
    NotFound(String),
    Unauthorized,
    InvalidCredentials,
    Forbidden(String),
    Conflict(String),
    Locked(String),
    TooManyRequests(u64),
    /// Per-account vault unlock throttle; carries seconds until retry.
    TooManyUnlocks(u64),
    /// Per-user AI request rate limit; carries seconds until retry.
    RateLimited(u64),
    BadRequest(String),
    /// Feature disabled by configuration.
    ServiceUnavailable(String),
    /// Every upstream provider failed before producing an answer.
    BadGateway(String),
    /// The provider chain ran out of time before the first token.
    GatewayTimeout,
    /// Daily AI quota is exhausted; carries the seconds until it resets.
    QuotaExceeded(u64),
    Internal(anyhow::Error),
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let mut retry_after = None;
        let (status, message) = match self {
            AppError::NotFound(message) => (StatusCode::NOT_FOUND, message),
            AppError::Unauthorized => (
                StatusCode::UNAUTHORIZED,
                "Sesi tidak valid. Silakan login lagi.".to_owned(),
            ),
            AppError::InvalidCredentials => (
                StatusCode::UNAUTHORIZED,
                "Username atau password salah.".to_owned(),
            ),
            AppError::Forbidden(message) => (StatusCode::FORBIDDEN, message),
            AppError::Conflict(message) => (StatusCode::CONFLICT, message),
            AppError::Locked(message) => (StatusCode::LOCKED, message),
            AppError::TooManyRequests(seconds) => {
                let seconds = seconds.max(1);
                retry_after = Some(seconds);
                (
                    StatusCode::TOO_MANY_REQUESTS,
                    format!("Terlalu banyak percobaan login. Coba lagi dalam {seconds} detik."),
                )
            }
            AppError::TooManyUnlocks(seconds) => {
                let seconds = seconds.max(1);
                retry_after = Some(seconds);
                (
                    StatusCode::TOO_MANY_REQUESTS,
                    format!(
                        "Terlalu banyak percobaan membuka brankas. Coba lagi dalam {seconds} detik."
                    ),
                )
            }
            AppError::RateLimited(seconds) => {
                let seconds = seconds.max(1);
                retry_after = Some(seconds);
                (
                    StatusCode::TOO_MANY_REQUESTS,
                    format!(
                        "Terlalu banyak permintaan ke asisten. Coba lagi dalam {seconds} detik."
                    ),
                )
            }
            AppError::BadRequest(message) => (StatusCode::BAD_REQUEST, message),
            AppError::ServiceUnavailable(message) => (StatusCode::SERVICE_UNAVAILABLE, message),
            AppError::BadGateway(message) => (StatusCode::BAD_GATEWAY, message),
            AppError::GatewayTimeout => (
                StatusCode::GATEWAY_TIMEOUT,
                "Provider AI tidak merespons tepat waktu.".to_owned(),
            ),
            AppError::QuotaExceeded(seconds) => {
                let seconds = seconds.max(1);
                retry_after = Some(seconds);
                (
                    StatusCode::TOO_MANY_REQUESTS,
                    format!("Kuota AI harian habis. Coba lagi dalam {seconds} detik."),
                )
            }
            AppError::Internal(error) => {
                tracing::error!(error = %error, "internal error");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Terjadi kesalahan di server.".to_owned(),
                )
            }
        };

        let mut response = (status, Json(json!({ "error": message }))).into_response();
        let retry_header =
            retry_after.and_then(|seconds| HeaderValue::from_str(&seconds.to_string()).ok());
        if let Some(value) = retry_header {
            response.headers_mut().insert(header::RETRY_AFTER, value);
        }
        response
    }
}

impl From<sqlx::Error> for AppError {
    fn from(error: sqlx::Error) -> Self {
        match error {
            sqlx::Error::RowNotFound => AppError::NotFound("Data tidak ditemukan.".to_owned()),
            other => AppError::Internal(other.into()),
        }
    }
}
