//! `tools release changelog check <version>`: whether the changelog section of a release holds
//! the headings `[[release.changelog.required_sections]]` requires of it.
//!
//! `<version>` is `X.Y.Z` or `X.Y.Z-rc.N`, with or without the `[release]` tag prefix. A version
//! with no `## [<version>]` section is not released yet and passes. Exit 0 when nothing is
//! missing, 1 listing each missing heading, 2 when the run cannot complete (configuration,
//! unreadable changelog, a version that is not a release version). Messages follow
//! [`super::report`].

pub mod cli;

use super::report::Reporter;
use super::{load, missing_sections};
use crate::Exit;
use cli::Arguments;
use tools_core::domain::release::Version;

/// Runs `tools release changelog check` with this reporter.
///
/// # Errors
///
/// Returns an [`Exit`] with code 1 when a required heading is missing, and 2 when the run cannot
/// complete.
pub fn run_with(arguments: &Arguments, reporter: &Reporter) -> Result<Exit, Exit> {
    let fail = |message: &dyn ToString| Exit::failed(reporter.error(&message.to_string()));
    let (release, root) = load(arguments.config(), reporter)?;
    let given = arguments.version();
    let version = release
        .version_of_tag(given)
        .unwrap_or_else(|| Version::new(given));
    if !version.is_taggable() {
        return Err(fail(&format!(
            "'{given}' is not a release version (X.Y.Z or X.Y.Z-rc.N)"
        )));
    }
    let file = match (arguments.changelog(), release.changelog()) {
        (Some(path), _) => path.to_path_buf(),
        (None, Some(file)) => root.join(file),
        (None, None) => {
            return Err(fail(
                &"no changelog: pass --changelog or declare [release.changelog] file in tools.toml",
            ));
        }
    };
    let text = std::fs::read_to_string(&file)
        .map_err(|error| fail(&format!("cannot read {}: {error}", file.display())))?;
    match missing_sections(&release, &text, &version, &file.display().to_string()) {
        Some(message) => Err(Exit::new(reporter.error(&message), 1)),
        None => Ok(Exit::new(String::new(), 0)),
    }
}
