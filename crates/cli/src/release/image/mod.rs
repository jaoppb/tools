//! `tools release image tags <tag>`: the container image tags of a release tag.
//!
//! The tag is the `[release]` `tag_prefix` followed by a release version, `X.Y.Z` or
//! `X.Y.Z-rc.N`. A final release prints `X.Y.Z`, `X.Y` and `latest` (only `X.Y.Z` when
//! `[release.image] floating = false`); a release candidate prints only `X.Y.Z-rc.N`, so it never
//! moves a floating tag. The tags go one per line to standard output, and the outputs `tags`
//! (comma-separated), `version` and `prerelease` follow [`super::report`]. Nothing is read from
//! the network or the checkout. Exit 1 is a refusal (a tag that is not a release tag); exit 2 a
//! run that cannot complete (configuration, writing the outputs).

pub mod cli;

use std::io::Write;

use super::load;
use super::report::Reporter;
use crate::Exit;
use cli::Arguments;

/// Runs `tools release image tags` with this reporter.
///
/// # Errors
///
/// Returns an [`Exit`] with code 1 when the tag is not a release tag, and 2 when the run cannot
/// complete.
pub fn run_with(arguments: &Arguments, reporter: &Reporter) -> Result<Exit, Exit> {
    let fail = |message: &dyn ToString| Exit::failed(reporter.error(&message.to_string()));
    let (release, _) = load(arguments.config(), reporter)?;
    let tag = arguments.tag();
    let version = release.version_of_tag(tag).ok_or_else(|| {
        Exit::new(
            reporter.error(&format!(
                "'{tag}' is not a release tag (the prefix '{}' then X.Y.Z or X.Y.Z-rc.N)",
                release.tag_prefix()
            )),
            1,
        )
    })?;
    let Some(parsed) = version.release() else {
        return Err(fail(&"a release tag always names a release version"));
    };
    let tags = release.image().tags(&parsed);
    let mut stdout = std::io::stdout().lock();
    for line in &tags {
        writeln!(stdout, "{line}")
            .map_err(|error| fail(&format!("cannot write the tags: {error}")))?;
    }
    drop(stdout);
    let joined = tags.join(",");
    let prerelease = parsed.is_prerelease().to_string();
    reporter
        .outputs_to_file(&[
            ("tags", joined.as_str()),
            ("version", version.as_str()),
            ("prerelease", prerelease.as_str()),
        ])
        .map_err(|error| fail(&format!("cannot write the outputs: {error}")))?;
    Ok(Exit::new(String::new(), 0))
}
