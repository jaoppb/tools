//! The structural Rust rules of `[architecture]`: what a check reports ([`Report`]) and what a
//! repository configures ([`Architecture`]).
//!
//! This layer imports only `std`: reading files and parsing Rust belong to
//! [`crate::adapters::architecture`].

pub mod glob;
pub mod report;
pub mod settings;

pub use glob::Glob;
pub use report::{Location, Report, Rule, Violation};
pub use settings::{Architecture, ArchitectureError, Layer};
