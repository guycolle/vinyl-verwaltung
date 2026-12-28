//! Vinyl collection manager: HTTP API and embedded web frontend in one binary.

pub mod ai;
pub mod auth;
pub mod backup;
pub mod barcode;
pub mod catalog;
pub mod check;
pub mod collection;
pub mod config;
pub mod covers;
pub mod data_dir;
pub mod db;
pub mod error;
pub mod healthcheck;
pub mod http;
pub mod images;
mod keyed_locks;
pub mod maintenance;
pub mod releases;
pub mod sources;
pub mod state;
pub mod statistics;
pub mod telemetry;
pub mod text;
pub mod users;
pub mod wishlist;
