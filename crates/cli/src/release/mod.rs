//! `tools release check`: the version declared under `[release]` in `tools.toml`, the tag it is
//! released under, and whether `origin` has that tag.
//!
//! Without `--tag` it prints the version, the tag and whether `origin` has it (outputs
//! `version`, `tag`, `tag-exists`) and exits 0. With `--tag <tag>` it does not query `origin`:
//! it exits 0 when the tag is the version's release tag and 1 otherwise, also when the version
//! is not a plain `X.Y.Z` release version. It exits 2 when the configuration, the manifest or
//! `origin` cannot be read. Messages and outputs follow [`report`].

pub mod cli;
pub mod report;

use tools_core::adapters::git::Git;
use tools_core::adapters::manifest::{Found, read_version};
use tools_core::config::load_or_find;
use tools_core::domain::release::{Release, TagMismatch};

use crate::Exit;
use crate::cli::config_root;
use cli::Arguments;
use report::Reporter;

/// The remote whose tags count.
const REMOTE: &str = "origin";

/// What to say when `tools.toml` has no `[release]` table.
const NO_RELEASE: &str = "tools.toml has no [release] table: declare where the version lives, for example\n\n[release.version]\nsource = \"builtin:cargo\" # or builtin:npm, builtin:pnpm, builtin:yarn";

/// Runs `tools release check`, reporting as the environment says (see [`Reporter::from_env`]).
///
/// # Errors
///
/// Returns an [`Exit`] with code 1 when `--tag` is not the release tag, and 2 when the run
/// cannot complete.
pub fn run(arguments: &Arguments) -> Result<Exit, Exit> {
    run_with(arguments, &Reporter::from_env())
}

/// Runs `tools release check` with this reporter.
///
/// # Errors
///
/// As [`run`].
pub fn run_with(arguments: &Arguments, reporter: &Reporter) -> Result<Exit, Exit> {
    let fail = |message: &dyn ToString| Exit::failed(reporter.error(&message.to_string()));
    let config = load_or_find(arguments.config()).map_err(|error| fail(&error))?;
    let release = config
        .release()
        .map_err(|error| fail(&error))?
        .ok_or_else(|| fail(&NO_RELEASE))?;
    let root = config_root(arguments.config());
    let path = root.join(release.source().file());
    let text = std::fs::read_to_string(&path)
        .map_err(|error| fail(&format!("cannot read {}: {error}", path.display())))?;
    let found = read_version(release.source(), &text).map_err(|error| fail(&error))?;
    if let Some(given) = arguments.tag() {
        return check_tag(&release, &found, given, reporter);
    }
    let tag = release.tag_for(&found.version);
    let existing = Git::new(&root)
        .remote_tag_commit(REMOTE, &tag)
        .map_err(|error| fail(&format!("could not query tags on {REMOTE}: {error}")))?;
    reporter
        .outputs(&[
            ("version", found.version.as_str()),
            ("tag", &tag),
            (
                "tag-exists",
                if existing.is_some() { "true" } else { "false" },
            ),
        ])
        .map_err(|error| fail(&format!("cannot write the outputs: {error}")))?;
    let lines = describe(&release, &found, &tag, existing.as_deref(), reporter);
    Ok(Exit::new(lines.join("\n"), 0))
}

fn describe(
    release: &Release,
    found: &Found,
    tag: &str,
    existing: Option<&str>,
    reporter: &Reporter,
) -> Vec<String> {
    let mut lines = vec![reporter.notice(&format!(
        "version {} ({}: {})",
        found.version,
        release.source().file(),
        found.key
    ))];
    if !found.version.is_plain() {
        lines.push(reporter.notice(&format!(
            "{} is not a plain release version (X.Y.Z): it is never tagged",
            found.version
        )));
    }
    lines.push(reporter.notice(&existing.map_or_else(
        || format!("tag {tag} is not on {REMOTE}"),
        |commit| format!("tag {tag} exists on {REMOTE} at {commit}"),
    )));
    lines
}

fn check_tag(
    release: &Release,
    found: &Found,
    given: &str,
    reporter: &Reporter,
) -> Result<Exit, Exit> {
    let file = release.source().file();
    let version = &found.version;
    match release.check_tag(version, given) {
        Ok(()) => {
            reporter
                .outputs(&[("version", version.as_str()), ("tag", given)])
                .map_err(|error| {
                    Exit::failed(reporter.error(&format!("cannot write the outputs: {error}")))
                })?;
            Ok(Exit::new(
                reporter.notice(&format!(
                    "Release tag {given} matches {file} version {version}"
                )),
                0,
            ))
        }
        Err(TagMismatch::NotPlain) => Err(Exit::new(
            reporter.error(&format!(
                "{file} has version '{version}', which is not a plain release version (X.Y.Z), so no tag releases it"
            )),
            1,
        )),
        Err(TagMismatch::Differs { expected }) => Err(Exit::new(
            reporter.error(&format!(
                "Tag '{given}' does not match {file} version '{version}' (expected '{expected}')"
            )),
            1,
        )),
    }
}
