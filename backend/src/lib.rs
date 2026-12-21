//! Shared library for the my-notes API so integration tests and binaries
//! (server, seed helpers) can reuse the same modules.

pub mod ai;
pub mod chat;
pub mod config;
pub mod db;
pub mod error;
pub mod identity;
pub mod login_limit;
pub mod models;
pub mod password;
pub mod rbac;
pub mod receipt;
pub mod routes;
pub mod turnstile;
pub mod vault;
pub mod version;
