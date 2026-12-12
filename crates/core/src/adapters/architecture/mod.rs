//! The structural Rust checks behind `tools architecture check`: struct shape, public fields, file
//! size, tuple groupings, bag names, lint exceptions and manifest rules.
//!
//! [`check`] reads the workspace under a root once and reports every violation of the rules the
//! [`Architecture`] settings leave enabled.

mod exceptions;
mod fields;
mod manifests;
mod names;
mod size;
mod tuples;
mod workspace;

use std::path::{Path, PathBuf};

use crate::domain::architecture::{Architecture, Report, Violation};
pub use workspace::{Manifest, SourceFile, Workspace};

/// A workspace file could not be read or parsed, so the checks cannot vouch for it.
#[derive(Debug, thiserror::Error)]
pub enum CheckError {
    /// A file or directory could not be read.
    #[error("cannot read {path}: {source}")]
    Read {
        /// The path that failed.
        path: PathBuf,
        /// The IO failure.
        source: std::io::Error,
    },
    /// A Rust file is not valid syntax.
    #[error("cannot parse {path}: {source}")]
    Syntax {
        /// The path that failed.
        path: PathBuf,
        /// The parser's complaint.
        source: syn::Error,
    },
    /// A `Cargo.toml` is not valid TOML.
    #[error("cannot parse {path}: {source}")]
    Manifest {
        /// The path that failed.
        path: PathBuf,
        /// The parser's complaint.
        source: toml::de::Error,
    },
}

/// Runs every enabled rule on the workspace rooted at `root`.
///
/// # Errors
///
/// [`CheckError`] when a file cannot be read or parsed.
pub fn check(root: &Path, settings: &Architecture) -> Result<Report, CheckError> {
    let workspace = Workspace::open(root, settings)?;
    Ok(run_all(&workspace, settings))
}

/// Runs every enabled rule on an already loaded `workspace`.
#[must_use]
pub fn run_all(workspace: &Workspace, settings: &Architecture) -> Report {
    let families: [fn(&Workspace, &Architecture) -> Vec<Violation>; 6] = [
        fields::check,
        size::check,
        tuples::check,
        names::check,
        exceptions::check,
        manifests::check,
    ];
    let found = families
        .into_iter()
        .flat_map(|family| family(workspace, settings))
        .filter(|violation| settings.enabled(violation.rule()))
        .collect();
    Report::new(found)
}
