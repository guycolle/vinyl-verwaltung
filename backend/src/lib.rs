//! Vinyl collection manager: HTTP API and embedded web frontend in one binary.

pub mod auth;
pub mod barcode;
pub mod config;
pub mod data_dir;
pub mod db;
pub mod error;
pub mod healthcheck;
pub mod http;
pub mod sources;
pub mod state;
pub mod telemetry;
pub mod text;
pub mod users;
