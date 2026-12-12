//! The workflow version pins declared under `[[release.bump.pins]]`: what `release check`
//! verifies and what `release bump` rewrites on its stacked pull request.

use std::path::Path;

use tools_core::adapters::manifest::workflow::{read, rewrite};
use tools_core::domain::release::bump::precedence;
use tools_core::domain::release::{Release, Version};

/// What the declared pins hold, compared with the release version.
#[derive(Debug, Default)]
pub struct Report {
    /// One line per pin problem: not a release tag, ahead of the version, or disagreeing.
    pub drift: Vec<String>,
    /// One line per pin that merely lags the version (the pins pull request is still to merge).
    pub notices: Vec<String>,
}

/// Reads every declared pin under `root` and compares it with `version`: all pins must hold one
/// release tag and it must not be ahead of `version`; a lagging one is only noticed.
///
/// # Errors
///
/// Returns a message when a workflow cannot be read or has no step to pin.
pub fn verify(release: &Release, root: &Path, version: &Version) -> Result<Report, String> {
    let mut report = Report::default();
    let mut seen: Vec<(String, Version)> = Vec::new();
    for pin in release.bump().pins() {
        let text = text(root, pin.file())?;
        for site in read(pin.file(), &text, pin.uses()).map_err(|error| error.to_string())? {
            let place = format!("{}:{}", pin.file(), site.line);
            let Some(pinned) = release.version_of_tag(&site.value) else {
                report.drift.push(format!(
                    "{place} pins '{}', which is not a release tag of this repository",
                    site.value
                ));
                continue;
            };
            if precedence(&pinned, version) == Some(std::cmp::Ordering::Greater) {
                report.drift.push(format!(
                    "{place} pins {} but the release version is {version}",
                    site.value
                ));
            }
            seen.push((place, pinned));
        }
    }
    if let Some((_, first)) = seen.first()
        && seen.iter().any(|(_, other)| other != first)
    {
        let all: Vec<String> = seen
            .iter()
            .map(|(place, pinned)| format!("{place} = {}", release.tag_for(pinned)))
            .collect();
        report
            .drift
            .push(format!("the workflow pins disagree: {}", all.join(", ")));
    }
    if report.drift.is_empty()
        && let Some((_, pinned)) = seen.first()
        && pinned != version
    {
        report.notices.push(format!(
            "the workflow pins are at {} while the version is {version}: merge the pins pull request once {} is released",
            release.tag_for(pinned),
            release.tag_for(version)
        ));
    }
    Ok(report)
}

/// A workflow file with its pins moved.
pub struct Edit {
    /// Relative to the root.
    pub file: String,
    /// The new text.
    pub text: String,
}

/// Every declared workflow with its pins set to the release tag of `version`, one edit per
/// file whose text changes.
///
/// # Errors
///
/// Returns a message when a workflow cannot be read or has no step to pin.
pub fn rewrite_all(release: &Release, root: &Path, version: &Version) -> Result<Vec<Edit>, String> {
    let tag = release.tag_for(version);
    let mut edits: Vec<Edit> = Vec::new();
    for pin in release.bump().pins() {
        let current = match edits.iter().find(|edit| edit.file == pin.file()) {
            Some(edit) => edit.text.clone(),
            None => text(root, pin.file())?,
        };
        let new =
            rewrite(pin.file(), &current, pin.uses(), &tag).map_err(|error| error.to_string())?;
        match edits.iter_mut().find(|edit| edit.file == pin.file()) {
            Some(edit) => edit.text = new,
            None => edits.push(Edit {
                file: pin.file().to_owned(),
                text: new,
            }),
        }
    }
    edits.retain(|edit| {
        std::fs::read_to_string(root.join(&edit.file)).map_or(true, |old| old != edit.text)
    });
    Ok(edits)
}

fn text(root: &Path, file: &str) -> Result<String, String> {
    let path = root.join(file);
    std::fs::read_to_string(&path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))
}
