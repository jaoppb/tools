//! `tools release tag`: create and push the release tag, never moving one.
//!
//! - `push <before> <after>`: a push moved the release branch from `before` to `after`. Tag
//!   `after` only when the push changed the version (see [`Release::decide_push`]), so a later
//!   unrelated manifest change never releases under a version an earlier commit bumped. A push
//!   that cannot be compared (a new branch, rewritten history) is never tagged.
//! - `dispatch <tag> [<ref>]`: manual recovery. A missing tag is created at `ref` (default
//!   `HEAD`) after checking the version there; an existing tag is released as it is, and a given
//!   `ref` must resolve to its commit.
//!
//! A release version is `X.Y.Z`, or `X.Y.Z-rc.N`, released as a pre-release. When the release
//! should run, the outputs are `tag` and `prerelease` (`true` for a release candidate); there are
//! none otherwise, and none with `--dry-run`, which also creates and pushes nothing. Tags are
//! annotated (the message is the tag), by `github-actions[bot]` inside GitHub Actions and by git's
//! configured identity elsewhere. Exit 1 is a refusal (a malformed tag, a version mismatch, a tag
//! that would move, an unresolvable ref); exit 2 a run that cannot complete (configuration,
//! querying `origin`, creating or pushing the tag). The version is read at a commit from the
//! manifest `[release.version]` names, relative to the directory of `tools.toml`, which must be in
//! the repository with the compared commits fetched.

use tools_core::adapters::git::{Git, Identity};
use tools_core::adapters::manifest::read_version;
use tools_core::domain::release::{Before, PushOutcome, Release, Version};

use super::cli::{TagArguments, TagMode};
use super::report::Reporter;
use super::{REMOTE, load};
use crate::Exit;

/// The `before` of a push that created the branch.
const ZERO_SHA: &str = "0000000000000000000000000000000000000000";

/// How to release a version this run could not tag.
const RECOVERY: &str = "run `tools release tag dispatch <tag> <commit>` (in GitHub Actions, the tagging workflow's manual run) with that tag and the commit to release";

/// Runs `tools release tag` with this reporter.
///
/// # Errors
///
/// Returns an [`Exit`] with code 1 when the run refuses, and 2 when it cannot complete.
pub fn run_with(arguments: &TagArguments, reporter: &Reporter) -> Result<Exit, Exit> {
    let (release, root) = load(arguments.config(), reporter)?;
    let tagger = Tagger {
        release: &release,
        git: Git::new(&root),
        reporter,
        dry_run: arguments.dry_run(),
    };
    match arguments.mode() {
        TagMode::Push { before, after } => tagger.push(before, after),
        TagMode::Dispatch { tag, reference } => tagger.dispatch(tag, reference.as_deref()),
    }
}

struct Tagger<'a> {
    release: &'a Release,
    git: Git,
    reporter: &'a Reporter,
    dry_run: bool,
}

impl Tagger<'_> {
    fn push(&self, before: &str, after: &str) -> Result<Exit, Exit> {
        let after_version = self.version_at(after)?;
        let comparable =
            before != ZERO_SHA && self.git.has_commit(before).map_err(|e| self.broken(&e))?;
        let previous = if comparable {
            Before::Known(self.version_at(before)?.ok())
        } else {
            Before::Unknown
        };
        let outcome = self
            .release
            .decide_push(&previous, after_version.as_ref().ok(), |tag| {
                self.remote_tag_commit(tag)
            })?;
        let version = after_version
            .as_ref()
            .map(Version::as_str)
            .unwrap_or_default();
        let notice = |message: String| Ok(Exit::new(self.reporter.notice(&message), 0));
        match outcome {
            PushOutcome::NoVersion => notice(format!(
                "Cannot read the version at {after}: {}; not tagging",
                after_version.err().unwrap_or_default()
            )),
            PushOutcome::CannotCompare { tag } => Ok(Exit::new(
                self.reporter.warning(&format!(
                    "Cannot compare with the commit before this push ('{before}'); not tagging {tag}. If this push bumped the version, {RECOVERY}"
                )),
                0,
            )),
            PushOutcome::Unchanged { tag, tag_exists: false } => notice(format!(
                "This push did not change the version {version}; not tagging, although tag {tag} is missing. To release it, {RECOVERY}"
            )),
            PushOutcome::Unchanged { .. } => notice(format!(
                "This push did not change the version {version}; nothing to release"
            )),
            PushOutcome::NotTaggable => notice(format!(
                "Version '{version}' is not a release version (X.Y.Z or X.Y.Z-rc.N); not tagging"
            )),
            PushOutcome::AlreadyTagged { tag } => {
                notice(format!("Tag {tag} already exists; nothing to release"))
            }
            PushOutcome::Tag { tag, prerelease } => self.create(&tag, after, prerelease),
        }
    }

    fn dispatch(&self, tag: &str, reference: Option<&str>) -> Result<Exit, Exit> {
        let prefix = self.release.tag_prefix();
        let Some(wanted) = self.release.version_of_tag(tag) else {
            return Err(self.refuse(&format!(
                "Tag '{tag}' does not match '{prefix}<major>.<minor>.<patch>' or '{prefix}<major>.<minor>.<patch>-rc.<n>' (e.g. {prefix}0.1.0)"
            )));
        };
        let prerelease = wanted.release().is_some_and(|r| r.is_prerelease());
        if let Some(existing) = self.remote_tag_commit(tag)? {
            if let Some(reference) = reference {
                let commit = self.resolve(reference)?;
                if commit != existing {
                    return Err(self.refuse(&format!(
                        "Tag {tag} points at {existing}, not at '{reference}' ({commit}); a tag is never moved"
                    )));
                }
            }
            if self.dry_run {
                return Ok(Exit::new(
                    self.reporter.notice(&format!(
                        "Tag {tag} already exists at {existing}; would release it (dry run)"
                    )),
                    0,
                ));
            }
            let message = self.reporter.notice(&format!(
                "Tag {tag} already exists at {existing}; releasing it"
            ));
            self.release_outputs(tag, prerelease)?;
            return Ok(Exit::new(message, 0));
        }
        let commit = self.resolve(reference.unwrap_or("HEAD"))?;
        let file = self.release.source().file();
        match self.version_at(&commit)? {
            Ok(version) if version == wanted => self.create(tag, &commit, prerelease),
            Ok(version) => Err(self.refuse(&format!(
                "{file} at {commit} has version '{version}', which does not match {tag}"
            ))),
            Err(reason) => Err(self.refuse(&format!(
                "Cannot read the version at {commit} ({reason}), so it does not match {tag}"
            ))),
        }
    }

    /// Creates `tag` at `commit`, pushes it and writes the outputs; reports only with `--dry-run`.
    fn create(&self, tag: &str, commit: &str, prerelease: bool) -> Result<Exit, Exit> {
        if self.dry_run {
            return Ok(Exit::new(
                self.reporter
                    .notice(&format!("Would tag {commit} as {tag} (dry run)")),
                0,
            ));
        }
        let tagger = self
            .reporter
            .in_github_actions()
            .then(Identity::github_actions);
        self.git
            .create_annotated_tag(tag, commit, tagger.as_ref())
            .map_err(|error| self.broken(&format!("Could not create tag {tag}: {error}")))?;
        self.git.push_tag(REMOTE, tag).map_err(|error| {
            self.broken(&format!("Could not push tag {tag} to {REMOTE}: {error}"))
        })?;
        let message = self.reporter.notice(&format!("Tagged {commit} as {tag}"));
        self.release_outputs(tag, prerelease)?;
        Ok(Exit::new(message, 0))
    }

    fn release_outputs(&self, tag: &str, prerelease: bool) -> Result<(), Exit> {
        self.reporter
            .outputs(&[
                ("tag", tag),
                ("prerelease", if prerelease { "true" } else { "false" }),
            ])
            .map_err(|error| self.broken(&format!("cannot write the outputs: {error}")))
    }

    /// The version at `revision`, or why there is none (no such file, no key, invalid syntax).
    fn version_at(&self, revision: &str) -> Result<Result<Version, String>, Exit> {
        let file = self.release.source().file();
        let text = self
            .git
            .show_file(revision, file)
            .map_err(|error| self.broken(&error))?;
        Ok(match text {
            None => Err(format!("{file} does not exist there")),
            Some(text) => read_version(self.release.source(), &text)
                .map(|found| found.version)
                .map_err(|error| error.to_string()),
        })
    }

    fn remote_tag_commit(&self, tag: &str) -> Result<Option<String>, Exit> {
        self.git
            .remote_tag_commit(REMOTE, tag)
            .map_err(|error| self.broken(&format!("Could not query tags on {REMOTE}: {error}")))
    }

    fn resolve(&self, reference: &str) -> Result<String, Exit> {
        self.git
            .resolve_commit(REMOTE, reference)
            .map_err(|error| self.broken(&error))?
            .ok_or_else(|| self.refuse(&format!("Cannot resolve '{reference}' to a commit")))
    }

    fn refuse(&self, message: &str) -> Exit {
        Exit::new(self.reporter.error(message), 1)
    }

    fn broken(&self, message: &dyn ToString) -> Exit {
        Exit::failed(self.reporter.error(&message.to_string()))
    }
}
