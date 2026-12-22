//! `tools release`: the release version declared under `[release]` in `tools.toml`.
//!
//! - [`check`]: report the version, its tag and whether `origin` has it; check a tag offline.
//! - [`tag`]: create and push the release tag after a push, or as a manual recovery.
//! - [`bump`]: open the pull request that bumps the version and rotates the changelog.
//! - [`issue`]: file the issue a bump is made for.
//! - [`arch`]: update and check the Arch PKGBUILDs of a release.
//! - [`image`]: the container image tags of a release tag.
//! - [`package`]: the release archive of one target, with its checksum.
//! - [`changelog`]: check that a release's changelog section holds the required headings.
//! - [`notes`]: the release notes of a tag, from its changelog section.
//!
//! Messages and outputs of every verb follow [`report`].

pub mod arch;
pub mod bump;
pub mod changelog;
pub mod check;
pub mod cli;
pub mod image;
pub mod issue;
pub mod notes;
pub mod package;
pub mod pins;
pub mod report;
pub mod tag;
pub mod targets;

use std::path::{Path, PathBuf};

use tools_core::config::load_or_find;
use tools_core::domain::release::required::missing;
use tools_core::domain::release::{Release, Version};

use crate::Exit;
use crate::cli::config_root;
use cli::Arguments;
use report::Reporter;

/// The remote whose tags count.
const REMOTE: &str = "origin";

/// What to say when `tools.toml` has no `[release]` table.
const NO_RELEASE: &str = "tools.toml has no [release] table: declare where the version lives, for example\n\n[release.version]\nsource = \"builtin:cargo\" # or builtin:npm, builtin:pnpm, builtin:yarn";

/// Runs a `tools release` verb, reporting as the environment says (see [`Reporter::from_env`]).
///
/// # Errors
///
/// Returns an [`Exit`] with code 1 when the verb refuses, and 2 when the run cannot complete.
pub fn run(arguments: &Arguments) -> Result<Exit, Exit> {
    run_with(arguments, &Reporter::from_env())
}

/// Runs a `tools release` verb with this reporter.
///
/// # Errors
///
/// As [`run`].
pub fn run_with(arguments: &Arguments, reporter: &Reporter) -> Result<Exit, Exit> {
    match arguments {
        Arguments::Check(arguments) => check::run_with(arguments, reporter),
        Arguments::Tag(arguments) => tag::run_with(arguments, reporter),
        Arguments::Bump(arguments) => bump::run_with(arguments, reporter),
        Arguments::Issue(arguments) => issue::run_with(arguments, reporter),
        Arguments::Changelog(arguments) => changelog::run_with(arguments, reporter),
        Arguments::Notes(arguments) => notes::run_with(arguments, reporter),
        Arguments::Arch(arguments) => arch::run_with(arguments, reporter),
        Arguments::Image(arguments) => image::run_with(arguments, reporter),
        Arguments::Package(arguments) => package::run_with(arguments, reporter),
    }
}

/// The `[release]` settings and the directory of `tools.toml`, which manifest paths are relative
/// to.
fn load(config: Option<&Path>, reporter: &Reporter) -> Result<(Release, PathBuf), Exit> {
    let fail = |message: &dyn ToString| Exit::failed(reporter.error(&message.to_string()));
    let loaded = load_or_find(config).map_err(|error| fail(&error))?;
    let release = loaded
        .release()
        .map_err(|error| fail(&error))?
        .ok_or_else(|| fail(&NO_RELEASE))?;
    Ok((release, config_root(config)))
}

/// `$GITHUB_REPOSITORY`, else the `<owner>/<repo>` of the `origin` remote of the checkout.
fn repository_of_checkout(root: &Path) -> Result<String, String> {
    if let Some(repo) = std::env::var("GITHUB_REPOSITORY")
        .ok()
        .filter(|repo| !repo.is_empty())
    {
        return Ok(repo);
    }
    let url = tools_core::adapters::git::Git::new(root)
        .remote_url(REMOTE)
        .map_err(|error| format!("no repository: set GITHUB_REPOSITORY ({error})"))?;
    tools_core::domain::release::notes::repository_of_url(&url)
        .ok_or_else(|| format!("no repository: '{url}' is not <owner>/<repo>"))
}

/// The refusal when the section of `version` in the changelog `text` (read from `file`) lacks
/// headings `[[release.changelog.required_sections]]` requires, `None` when none is missing.
fn missing_sections(
    release: &Release,
    text: &str,
    version: &Version,
    file: &str,
) -> Option<String> {
    let absent = missing(release.required_sections(), text, version);
    if absent.is_empty() {
        return None;
    }
    let list: Vec<String> = absent
        .iter()
        .map(|heading| format!("'{heading}'"))
        .collect();
    Some(format!(
        "{file}: the '## [{version}]' section has no {} heading",
        list.join(", ")
    ))
}
