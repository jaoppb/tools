//! `tools release check`: the version declared under `[release]` in `tools.toml`, the tag it is
//! released under, and whether `origin` has that tag.
//!
//! Without `--tag` it prints the version, the tag and whether `origin` has it (outputs
//! `version`, `tag`, `tag-exists`, and `prerelease` for a release version) and exits 0. With
//! `--tag <tag>` it does not query `origin`: it exits 0 when the tag is the version's release tag
//! (outputs `version`, `tag`, `prerelease`) and 1 otherwise, also when the version is not a
//! release version (`X.Y.Z` or `X.Y.Z-rc.N`). It exits 2 when the configuration, the manifest or
//! `origin` cannot be read. Both modes also read the `[release.version]` mirrors and version
//! code: a value that differs from the version exits 1 with one error per difference, and so do
//! the `[[release.bump.pins]]` workflow pins when they disagree, are not release tags or are ahead
//! of the version (a pin that lags only prints a notice), and the
//! output `version-code` is added when a code is declared. Messages and outputs follow [`super::report`].

use tools_core::adapters::git::Git;
use tools_core::adapters::manifest::{Found, read_version};
use tools_core::domain::release::{Release, TagMismatch, Version};

use super::cli::CheckArguments;
use super::report::Reporter;
use super::{REMOTE, load};
use super::{pins, targets};
use crate::Exit;

/// Runs `tools release check` with this reporter.
///
/// # Errors
///
/// Returns an [`Exit`] with code 1 when `--tag` is not the release tag, and 2 when the run
/// cannot complete.
pub fn run_with(arguments: &CheckArguments, reporter: &Reporter) -> Result<Exit, Exit> {
    let fail = |message: &dyn ToString| Exit::failed(reporter.error(&message.to_string()));
    let (release, root) = load(arguments.config(), reporter)?;
    let path = root.join(release.source().file());
    let text = std::fs::read_to_string(&path)
        .map_err(|error| fail(&format!("cannot read {}: {error}", path.display())))?;
    let found = read_version(release.source(), &text).map_err(|error| fail(&error))?;
    let synced = targets::verify(&release, &root, &found.version).map_err(|error| fail(&error))?;
    let pinned = pins::verify(&release, &root, &found.version).map_err(|error| fail(&error))?;
    let drift: Vec<&String> = synced.drift.iter().chain(&pinned.drift).collect();
    if !drift.is_empty() {
        let lines: Vec<String> = drift.iter().map(|line| reporter.error(line)).collect();
        return Err(Exit::new(lines.join("\n"), 1));
    }
    let code = synced.code.map(|code| code.to_string());
    if let Some(given) = arguments.tag() {
        return check_tag(&release, &found, given, code.as_deref(), reporter);
    }
    let tag = release.tag_for(&found.version);
    let existing = Git::new(&root)
        .remote_tag_commit(REMOTE, &tag)
        .map_err(|error| fail(&format!("could not query tags on {REMOTE}: {error}")))?;
    let mut outputs = vec![
        ("version", found.version.as_str()),
        ("tag", &tag),
        (
            "tag-exists",
            if existing.is_some() { "true" } else { "false" },
        ),
    ];
    if let Some(prerelease) = prerelease(&found.version) {
        outputs.push(("prerelease", prerelease));
    }
    if let Some(code) = code.as_deref() {
        outputs.push(("version-code", code));
    }
    reporter
        .outputs(&outputs)
        .map_err(|error| fail(&format!("cannot write the outputs: {error}")))?;
    let mut lines = describe(&release, &found, &tag, existing.as_deref(), reporter);
    lines.extend(pinned.notices.iter().map(|line| reporter.notice(line)));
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
    if !found.version.is_taggable() {
        lines.push(reporter.notice(&format!(
            "{} is not a release version (X.Y.Z or X.Y.Z-rc.N): it is never tagged",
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
    code: Option<&str>,
    reporter: &Reporter,
) -> Result<Exit, Exit> {
    let file = release.source().file();
    let version = &found.version;
    match release.check_tag(version, given) {
        Ok(()) => {
            let mut outputs = vec![
                ("version", version.as_str()),
                ("tag", given),
                ("prerelease", prerelease(version).unwrap_or("false")),
            ];
            if let Some(code) = code {
                outputs.push(("version-code", code));
            }
            reporter
                .outputs(&outputs)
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
        Err(TagMismatch::NotTaggable) => Err(Exit::new(
            reporter.error(&format!(
                "{file} has version '{version}', which is not a release version (X.Y.Z or X.Y.Z-rc.N), so no tag releases it"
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

/// The `prerelease` output of a release version: `true` for a release candidate; `None` when the
/// version is never tagged.
pub(super) fn prerelease(version: &Version) -> Option<&'static str> {
    version.release().map(|release| {
        if release.is_prerelease() {
            "true"
        } else {
            "false"
        }
    })
}
