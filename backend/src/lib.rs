//! Shared library for the my-notes API so integration tests and binaries
//! (server, seed helpers) can reuse the same modules.

pub mod config;
pub mod db;
pub mod error;
pub mod models;
pub mod routes;
pub mod vault;
