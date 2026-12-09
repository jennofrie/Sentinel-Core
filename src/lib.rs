//! # Sentinel-Core
//!
//! Threat-intelligence lookups for IP addresses, domains, URLs and file
//! hashes. Sources are queried concurrently with per-source rate limits and a
//! disk cache; answers become findings, and a pure scorer turns findings into
//! an explainable four-level verdict.

pub mod cache;
pub mod config;
pub mod feeds;
pub mod hashing;
pub mod http;
pub mod output;
pub mod scanner;
pub mod scoring;
pub mod sources;
pub mod target;
