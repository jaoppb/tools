//! The mirrors of the version and the version code declared under `[release.version]`: what
//! `release check` verifies and `release bump` refuses to bump over and then writes.

use std::path::Path;

use tools_core::adapters::manifest::{read_code, read_version, write_code, write_version};
use tools_core::domain::release::{Release, Target, Version};

/// What the declared targets hold, compared with the version they should follow.
#[derive(Debug, Default)]
pub struct Report {
    /// One line per target that differs from what the version requires.
    pub drift: Vec<String>,
    /// The version code derived from the version, when a code is declared and derivable.
    pub code: Option<u64>,
}

/// Reads every mirror and the version code under `root` and compares them with `version`.
///
/// # Errors
///
/// Returns a message when a target file cannot be read or its key is missing or of the wrong
/// kind (the run cannot complete); a value that merely differs is reported in [`Report::drift`].
pub fn verify(release: &Release, root: &Path, version: &Version) -> Result<Report, String> {
    let source = release.source();
    let mut report = Report::default();
    for mirror in source.mirrors() {
        let found = read_version(&mirror.source(), &text(root, mirror)?)
            .map_err(|error| error.to_string())?;
        if found.version != *version {
            report.drift.push(format!(
                "{} ({}) is '{}' but {} is '{version}'",
                mirror.file(),
                mirror.key(),
                found.version,
                source.file()
            ));
        }
    }
    if let Some(target) = source.version_code() {
        let current = read_code(target, &text(root, target)?).map_err(|error| error.to_string())?;
        match code(version) {
            Ok(expected) => {
                report.code = Some(expected);
                if current != expected {
                    report.drift.push(format!(
                        "{} ({}) is {current} but version {version} has code {expected}",
                        target.file(),
                        target.key()
                    ));
                }
            }
            Err(reason) => report.drift.push(reason),
        }
    }
    Ok(report)
}

/// The version code of `version`, or why it has none.
///
/// # Errors
///
/// Returns the reason when `version` is not a release version or its code is out of range.
pub fn code(version: &Version) -> Result<u64, String> {
    version
        .release()
        .ok_or_else(|| {
            format!("version '{version}' is not a release version (X.Y.Z or X.Y.Z-rc.N), so no version code is derived")
        })?
        .code()
        .map_err(|error| error.to_string())
}

/// Writes `version` into every mirror and its code into the version code file under `root`, one
/// file at a time (so targets sharing a file all land), returning the files written, relative to
/// the root, in order and without repeats.
///
/// # Errors
///
/// Returns a message when a file cannot be read, edited or written, or the code cannot be derived.
pub fn write_all(release: &Release, root: &Path, version: &Version) -> Result<Vec<String>, String> {
    let source = release.source();
    let mut files: Vec<String> = Vec::new();
    let mut touched = |file: &str| {
        if !files.iter().any(|known| known == file) {
            files.push(file.to_owned());
        }
    };
    for mirror in source.mirrors() {
        let edited = write_version(&mirror.source(), &text(root, mirror)?, version.as_str())
            .map_err(|error| error.to_string())?;
        put(root, mirror, &edited)?;
        touched(mirror.file());
    }
    if let Some(target) = source.version_code() {
        let edited = write_code(target, &text(root, target)?, code(version)?)
            .map_err(|error| error.to_string())?;
        put(root, target, &edited)?;
        touched(target.file());
    }
    Ok(files)
}

fn text(root: &Path, target: &Target) -> Result<String, String> {
    let path = root.join(target.file());
    std::fs::read_to_string(&path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))
}

fn put(root: &Path, target: &Target, text: &str) -> Result<(), String> {
    let path = root.join(target.file());
    std::fs::write(&path, text).map_err(|error| format!("cannot write {}: {error}", path.display()))
}
