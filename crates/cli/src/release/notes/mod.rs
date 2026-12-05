//! `tools release notes <tag>`: the release notes of a tag, from its changelog section.
//!
//! The section `## [<version>]` of the changelog (`--changelog`, else `[release.changelog] file`)
//! is printed without its heading, to standard output or `--output`, with its relative links made
//! absolute at the tag (see [`tools_core::domain::release::notes`]). The version is the tag
//! without `[release]`'s `tag_prefix`, a release version `X.Y.Z` or `X.Y.Z-rc.N`; the links point
//! at `--repo`, else `$GITHUB_REPOSITORY`, else the `origin` remote. A link to a path that does
//! not exist in the checkout (the directory of `tools.toml`) is a warning and the notes are still
//! written. Exit 1 is a refusal (a tag that is not a release tag, a missing or empty section, a
//! malformed repository); exit 2 a run that cannot complete (configuration, reading the
//! changelog, writing the notes). Messages follow [`super::report`].

pub mod cli;

use std::io::Write;
use std::path::Path;

use tools_core::adapters::git::Git;
use tools_core::domain::release::notes::{NotesError, notes, repository_of_url};

use super::report::Reporter;
use super::{REMOTE, load};
use crate::Exit;
use cli::Arguments;

/// Runs `tools release notes` with this reporter.
///
/// # Errors
///
/// Returns an [`Exit`] with code 1 when the run refuses, and 2 when it cannot complete.
pub fn run_with(arguments: &Arguments, reporter: &Reporter) -> Result<Exit, Exit> {
    let fail = |message: &dyn ToString| Exit::failed(reporter.error(&message.to_string()));
    let refuse = |message: &dyn ToString| Exit::new(reporter.error(&message.to_string()), 1);
    let (release, root) = load(arguments.config(), reporter)?;
    let tag = arguments.tag();
    let version = release.version_of_tag(tag).ok_or_else(|| {
        refuse(&format!(
            "'{tag}' is not a release tag (the prefix '{}' then X.Y.Z or X.Y.Z-rc.N)",
            release.tag_prefix()
        ))
    })?;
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
    let repository = repository(arguments.repo(), &root).map_err(|message| fail(&message))?;
    let found = notes(&text, &version, &repository, tag).map_err(|error| match error {
        NotesError::Missing(_) | NotesError::Empty(_) => {
            refuse(&format!("{}: {error}", file.display()))
        }
        NotesError::Repository(_) => refuse(&error),
    })?;
    write(arguments.output(), found.text())
        .map_err(|error| fail(&format!("cannot write the notes: {error}")))?;
    let warnings: Vec<String> = found
        .paths()
        .iter()
        .filter(|path| !root.join(path).exists())
        .map(|path| {
            reporter.warning(&format!(
                "release notes link to '{path}', which does not exist at {tag}"
            ))
        })
        .collect();
    Ok(Exit::new(warnings.join("\n"), 0))
}

/// `--repo`, else `$GITHUB_REPOSITORY`, else the `origin` remote of the checkout.
fn repository(given: Option<&str>, root: &Path) -> Result<String, String> {
    if let Some(repo) = given {
        return Ok(repo.to_owned());
    }
    if let Some(repo) = std::env::var("GITHUB_REPOSITORY")
        .ok()
        .filter(|repo| !repo.is_empty())
    {
        return Ok(repo);
    }
    let url = Git::new(root)
        .remote_url(REMOTE)
        .map_err(|error| format!("no repository: pass --repo ({error})"))?;
    repository_of_url(&url)
        .ok_or_else(|| format!("no repository: pass --repo ('{url}' is not <owner>/<repo>)"))
}

fn write(output: Option<&Path>, text: &str) -> std::io::Result<()> {
    match output {
        Some(path) => std::fs::write(path, text),
        None => std::io::stdout().lock().write_all(text.as_bytes()),
    }
}
