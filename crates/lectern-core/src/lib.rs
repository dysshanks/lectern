//! Shared, dependency-light types: configuration, identifiers, cursors and text keys.
//!
//! This crate deliberately has no async runtime, no database and no HTTP types, so the
//! rules it encodes can be tested and (later) modelled in Lean without dragging in a
//! server.

#![forbid(unsafe_code)]

pub mod config;
pub mod cursor;
pub mod ids;
pub mod text;

pub use config::{Config, ConfigError};
pub use cursor::Cursor;
pub use ids::{BookId, IdError, StorageKey};
