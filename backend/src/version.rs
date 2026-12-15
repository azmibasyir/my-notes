//! Build metadata for the running API process. Values are embedded at compile
//! time by `build.rs`; a build without git history still reports `version`.

use axum::Json;
use serde::Serialize;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionInfo {
    pub version: &'static str,
    pub commit: &'static str,
    pub commit_date: Option<&'static str>,
}

pub fn current() -> VersionInfo {
    VersionInfo {
        version: env!("CARGO_PKG_VERSION"),
        commit: option_env!("APP_GIT_COMMIT")
            .filter(|value| !value.is_empty())
            .unwrap_or("unknown"),
        commit_date: option_env!("APP_GIT_COMMIT_DATE").filter(|value| !value.is_empty()),
    }
}

pub async fn info() -> Json<VersionInfo> {
    Json(current())
}
