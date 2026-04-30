//! # Sentinel-Core
//!
//! Multi-source threat intelligence scanner library.
//!
//! Aggregates data from Shodan, VirusTotal, AbuseIPDB, and Google Safe Browsing
//! to produce a unified threat assessment for IP addresses and domains.

pub mod adapters;
pub mod config;
pub mod models;
pub mod output;
pub mod scanner;
