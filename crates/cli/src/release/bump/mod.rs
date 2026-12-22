//! `tools release bump`: opens a pull request that bumps the version declared under `[release]`,
//! syncs the lockfile and rotates the changelog.
//!
//! It starts at `origin/<base>` (`--base`, else `[release.bump] base`, else `main`) with a clean
//! tree and an authenticated `gh`, from the base branch, the bump branch (a worktree made for the
//! bump issue, with no commits of its own) or a detached `HEAD` (see [`start`]), and neither the
//! new tag nor a conflicting bump branch existing. On a maintenance base `release/vX.Y` the
//! default bump branch is `chore/<issue>-vX.Y`. It writes the version, runs the lock command, rotates the changelog, commits
//! the manifest, the lockfile and the changelog on the bump branch, runs the `verify` commands on
//! that commit, pushes it (`--no-verify` when `verify` already ran the checks) and opens the pull
//! request. A failure before the push puts the tree back on its starting point as it was. It never
//! pushes to the base branch and never tags: the merged bump is tagged by the tag workflow.
//!
//! The `[release.version]` mirrors and version code are checked first (a bump over one that is
//! not at the current version is refused) and written into the same commit.
//!
//! With `[[release.bump.pins]]` declared, a second branch stacked on the bump branch (`gh stack`)
//! moves the release workflow version pins to the new release tag and opens its own pull request
//! (output `pins-pr`); merge it once the new tag is released. The bump pull request never touches
//! the workflows. The pins pull request is the release's last step, so it carries the closing
//! keyword (`Closes #<issue>` for a final release) and the bump's `{closes}` renders `Refs`.
//!
//! A final release also closes its milestone: it sets `state = "closed"` on the `<tag prefix>X.Y.Z`
//! item of `[github.milestones]` in the config file, in the same commit, after checking that the
//! live milestone has no open issue or pull request (see [`milestone`]). A release candidate
//! changes nothing and only warns.
//!
//! A final release also points the declared `kind = "release"` Arch packages
//! (`[[release.arch.packages]]`) at the new version in the same commit: `pkgver` and `pkgrel=1`,
//! never the checksums, which `tools release arch update` writes once the release is published. A
//! PKGBUILD without exactly one of those lines refuses the bump. A release candidate and the
//! `-git` packages change nothing.
//!
//! `--dry-run` checks every precondition, including the rotation, and prints the plan without
//! running the lock or verify commands. Outputs (see [`super::report`]): `version`, `previous`,
//! `tag`, `branch`, and `pr` once the pull request is open. Exits 0 on success and 2 otherwise.

pub mod cli;
mod milestone;
mod start;

use std::collections::BTreeSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use tools_core::adapters::git::worktree::Worktree;
use tools_core::adapters::github::runner::GhRunner;
use tools_core::adapters::manifest::pins::{rewrite_pins, workspace_members};
use tools_core::adapters::manifest::{read_version, write_version};
use tools_core::adapters::shell;
use tools_core::domain::release::Release;
use tools_core::domain::release::arch::Kind;
use tools_core::domain::release::bump::{DEFAULT_BRANCH, ReleaseDate, Target, Values};
use tools_core::domain::release::changelog::rotate;
use tools_core::domain::release::issue::maintenance_line;

use super::report::Reporter;
use super::{REMOTE, load, pins, targets};
use crate::Exit;
use cli::Arguments;
use milestone::Milestone;
use start::Start;

pub fn run_with(arguments: &Arguments, reporter: &Reporter) -> Result<Exit, Exit> {
    let fail = |message: &dyn ToString| Exit::failed(reporter.error(&message.to_string()));
    let (release, root) = load(arguments.config(), reporter)?;
    let plan = Plan::new(arguments, &release, &root).map_err(|message| fail(&message))?;
    let start = plan
        .check_preconditions()
        .map_err(|message| fail(&message))?;
    plan.check_targets().map_err(|message| fail(&message))?;
    let milestone = plan
        .check_milestone(arguments.config(), reporter)
        .map_err(|message| fail(&message))?;
    let rotated = plan.rotated_changelog().map_err(|message| fail(&message))?;
    if let (Some(text), Some(file)) = (rotated.as_deref(), release.changelog())
        && let Some(message) = super::missing_sections(&release, text, &plan.values.version, file)
    {
        return Err(Exit::new(reporter.error(&message), 1));
    }
    let outputs = [
        ("version", plan.values.version.as_str()),
        ("previous", plan.values.previous.as_str()),
        ("tag", plan.values.tag.as_str()),
        ("branch", plan.branch.as_str()),
    ];
    if arguments.dry_run() {
        reporter
            .outputs(&outputs)
            .map_err(|error| fail(&format!("cannot write the outputs: {error}")))?;
        return Ok(Exit::new(
            plan.describe_dry_run(&start, &milestone, reporter),
            0,
        ));
    }
    let say = |line: String| {
        let _ = writeln!(std::io::stderr().lock(), "{line}");
    };
    say(reporter.notice(&format!(
        "Bumping version: {} -> {}",
        plan.values.previous, plan.values.version
    )));
    for note in &milestone.notes {
        say(note.clone());
    }
    plan.change(
        &start,
        rotated.as_deref(),
        milestone.edit.as_ref(),
        reporter,
        &say,
    )
    .map_err(|message| {
        start.roll_back(&plan.git);
        fail(&format!(
            "{message}\nThe working tree is back on {} as it was (untracked files are left alone).",
            start.back_on()
        ))
    })?;
    let url = plan.publish(&start, reporter, &say)?;
    let pins_url = plan.publish_pins(&url, reporter, &say)?;
    let mut all = outputs.to_vec();
    all.push(("pr", url.as_str()));
    if let Some(pins_url) = pins_url.as_deref() {
        all.push(("pins-pr", pins_url));
    }
    reporter
        .outputs(&all)
        .map_err(|error| fail(&format!("cannot write the outputs: {error}")))?;
    let stacked = pins_url.map_or_else(String::new, |pins_url| {
        format!(
            " The workflow pins move to {} on the stacked PR {pins_url}: merge it once the release is published.",
            plan.values.tag
        )
    });
    Ok(Exit::new(
        reporter.notice(&format!(
            "Opened the bump PR on {}: {url}. Merging it tags {} and publishes the release.{stacked}",
            plan.branch, plan.values.tag
        )),
        0,
    ))
}

/// Everything a bump decides before it changes anything.
struct Plan<'a> {
    release: &'a Release,
    root: PathBuf,
    git: Worktree,
    base: String,
    branch: String,
    title: String,
    body: String,
    values: Values,
    date: ReleaseDate,
    manifest: String,
}

impl<'a> Plan<'a> {
    fn new(arguments: &Arguments, release: &'a Release, root: &Path) -> Result<Self, String> {
        let bump = release.bump();
        let issue = match arguments.issue() {
            Some(text) => Some(
                text.parse::<u64>()
                    .ok()
                    .filter(|_| text.bytes().all(|byte| byte.is_ascii_digit()))
                    .ok_or_else(|| format!("--issue `{text}` is not an issue number"))?,
            ),
            None if bump.needs_issue() => {
                return Err(
                    "--issue <n> is required: a [release.bump] template uses {issue} (file the bump issue first)"
                        .to_owned(),
                );
            }
            None => None,
        };
        let target =
            Target::parse(arguments.target(), arguments.rc()).map_err(|error| error.to_string())?;
        let date = match arguments.date() {
            Some(text) => ReleaseDate::parse(text).map_err(|error| error.to_string())?,
            None => ReleaseDate::from_unix_seconds(
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |elapsed| elapsed.as_secs()),
            ),
        };
        let file = release.source().file();
        let path = root.join(file);
        let manifest = std::fs::read_to_string(&path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        let current = read_version(release.source(), &manifest)
            .map_err(|error| error.to_string())?
            .version;
        let version = target.apply(&current).map_err(|error| error.to_string())?;
        let values = Values {
            tag: release.tag_for(&version),
            version,
            previous: current,
            issue,
            pins_follow: !bump.pins().is_empty(),
        };
        let base = arguments.base().unwrap_or(bump.base()).to_owned();
        let mut branch = bump.branch().render(&values);
        if bump.branch().as_str() == DEFAULT_BRANCH
            && let Some(line) = maintenance_line(&base)
        {
            branch = format!("{branch}-v{line}");
        }
        Ok(Self {
            release,
            root: root.to_path_buf(),
            git: Worktree::new(root),
            base,
            branch,
            title: bump.title().render(&values),
            body: bump.body().render(&values),
            values,
            date,
            manifest,
        })
    }

    /// Checks the repository state, `gh` and the names the bump would create.
    fn check_preconditions(&self) -> Result<Start, String> {
        let git = |error: tools_core::adapters::git::GitError| error.to_string();
        let gh = GhRunner::default();
        gh.auth_status().map_err(|error| match error {
            tools_core::adapters::github::error::GhError::Missing => {
                "the GitHub CLI `gh` is required to open the pull request".to_owned()
            }
            _ => "`gh` is not authenticated: run `gh auth login` first".to_owned(),
        })?;
        if !self.release.bump().pins().is_empty() {
            gh.stack_available().map_err(|_| {
                "[[release.bump.pins]] are declared, which needs the `gh stack` extension: install it with `gh extension install github/gh-stack`"
                    .to_owned()
            })?;
        }
        let kind = Start::kind(&self.git, &self.base, &self.branch)?;
        if !self.git.changed_paths().map_err(git)?.is_empty() {
            return Err(
                "the working tree is not clean: commit or stash your changes before bumping"
                    .to_owned(),
            );
        }
        self.git.fetch(REMOTE, &self.base).map_err(git)?;
        let tag = &self.values.tag;
        if self
            .git
            .resolve(&format!("refs/tags/{tag}"))
            .map_err(git)?
            .is_some()
        {
            return Err(format!("tag '{tag}' already exists"));
        }
        Start::check(&self.git, kind, &self.base, &self.branch)
    }

    /// Refuses to bump over a mirror or version code that is not at the current version, and a
    /// new version that has no version code.
    fn check_targets(&self) -> Result<(), String> {
        let source = self.release.source();
        if !self.release.bump().pins().is_empty() {
            pins::rewrite_all(self.release, &self.root, &self.values.version)?;
            let report = pins::verify(self.release, &self.root, &self.values.previous)?;
            if !report.drift.is_empty() {
                return Err(format!(
                    "not bumping over inconsistent workflow pins (fix them or run `tools release check`):\n{}",
                    report.drift.join("\n")
                ));
            }
        }
        self.arch_edits()?;
        if source.mirrors().is_empty() && source.version_code().is_none() {
            return Ok(());
        }
        let report = targets::verify(self.release, &self.root, &self.values.previous)?;
        if !report.drift.is_empty() {
            return Err(format!(
                "not bumping over out-of-sync targets (fix them or run `tools release check`):\n{}",
                report.drift.join("\n")
            ));
        }
        if source.version_code().is_some() {
            targets::code(&self.values.version)?;
        }
        Ok(())
    }

    /// The PKGBUILDs a final release points at the new version (`pkgver`, `pkgrel=1`), with their
    /// new text; empty for a candidate (a candidate has no PKGBUILD) and for a `-git` package. An
    /// unchanged file is not listed.
    fn arch_edits(&self) -> Result<Vec<Edit>, String> {
        let Some(arch) = self.release.arch() else {
            return Ok(Vec::new());
        };
        let finale = self
            .values
            .version
            .release()
            .is_some_and(|release| !release.is_prerelease());
        let mut edits = Vec::new();
        for package in arch.packages().iter().filter(|p| p.kind() == Kind::Release) {
            if !finale {
                break;
            }
            let path = self.root.join(package.file());
            let text = std::fs::read_to_string(&path)
                .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
            let new = package
                .retarget(&text, self.values.version.as_str())
                .map_err(|error| {
                    format!("not bumping over a PKGBUILD it cannot rewrite: {error}")
                })?;
            if new != text {
                edits.push(Edit {
                    file: package.file().to_owned(),
                    text: new,
                });
            }
        }
        Ok(edits)
    }

    /// The milestone this bump closes (final release) or warns about (candidate).
    fn check_milestone(
        &self,
        config: Option<&Path>,
        reporter: &Reporter,
    ) -> Result<Milestone, String> {
        let path = tools_core::config::resolve_path(config).map_err(|error| error.to_string())?;
        Milestone::check(self.release, &self.values, &self.root, &path, reporter)
    }

    /// The rotated changelog text, `None` when the bump rotates no changelog.
    fn rotated_changelog(&self) -> Result<Option<String>, String> {
        let Some(file) = self.release.changelog() else {
            return Ok(None);
        };
        let path = self.root.join(file);
        let text = std::fs::read_to_string(&path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        rotate(
            &text,
            &self.values.version,
            &self.date,
            self.release.tag_prefix(),
        )
        .map(Some)
        .map_err(|error| format!("{file} {error}"))
    }

    fn describe_dry_run(
        &self,
        start: &Start,
        milestone: &Milestone,
        reporter: &Reporter,
    ) -> String {
        let rotation = if self.release.changelog().is_some() {
            ", including the changelog rotation"
        } else {
            ""
        };
        let mut lines = vec![reporter.notice(&format!(
            "Dry run: all preconditions pass{rotation}; the lock and verify commands are not run, and nothing is changed."
        ))];
        lines.push(format!(
            "Version: {} -> {} (tag {} is created after the PR merges)",
            self.values.previous, self.values.version, self.values.tag
        ));
        let source = self.release.source();
        for mirror in source.mirrors() {
            lines.push(format!("Mirror:  {} ({})", mirror.file(), mirror.key()));
        }
        if let Some(target) = source.version_code() {
            let code = targets::code(&self.values.version).unwrap_or_default();
            lines.push(format!(
                "Code:    {} ({}) = {code}",
                target.file(),
                target.key()
            ));
        }
        for pin in self.release.bump().pins() {
            lines.push(format!(
                "Pins:    {} ({}) -> {} on {}",
                pin.file(),
                pin.uses().join(", "),
                self.release.tag_for(&self.values.version),
                self.pins_branch()
            ));
        }
        if let Some(arch) = self.release.arch() {
            for package in arch.packages().iter().filter(|p| p.kind() == Kind::Release) {
                lines.push(match self.arch_edits() {
                    Ok(edits) if edits.iter().any(|edit| edit.file == package.file()) => format!(
                        "Arch:    {} -> pkgver {}, pkgrel 1",
                        package.file(),
                        self.values.version
                    ),
                    Ok(_)
                        if self
                            .values
                            .version
                            .release()
                            .is_some_and(|r| r.is_prerelease()) =>
                    {
                        format!(
                            "Arch:    {} unchanged (a release candidate has no PKGBUILD)",
                            package.file()
                        )
                    }
                    Ok(_) => format!(
                        "Arch:    {} already at {}",
                        package.file(),
                        self.values.version
                    ),
                    Err(error) => format!("Arch:    {error}"),
                });
            }
        }
        for note in &milestone.notes {
            lines.push(format!("Milestone: {note}"));
        }
        lines.push(start.describe());
        lines.push(format!("Base:    {}", self.base));
        lines.push(format!("Branch:  {}", self.branch));
        lines.push(format!("Commit:  {}", self.title));
        lines.push(format!("PR title: {}", self.title));
        lines.push(format!("PR body:\n{}", self.body));
        lines.join("\n")
    }

    /// Writes the release files and commits them on the bump branch, then runs `verify`. The
    /// caller rolls back on failure.
    fn change(
        &self,
        start: &Start,
        rotated: Option<&str>,
        closed: Option<&Edit>,
        reporter: &Reporter,
        say: &dyn Fn(String),
    ) -> Result<(), String> {
        let source = self.release.source();
        let written = write_version(source, &self.manifest, self.values.version.as_str())
            .map_err(|error| error.to_string())?;
        write(&self.root.join(source.file()), &written)?;
        let extra = self.rewrite_targets(&written, say, reporter)?;
        for edit in &extra {
            write(&self.root.join(&edit.file), &edit.text)?;
        }
        self.check_rewritten(&extra)?;
        let arch = self.arch_edits()?;
        for edit in &arch {
            write(&self.root.join(&edit.file), &edit.text)?;
            say(reporter.notice(&format!(
                "{}: pkgver {}, pkgrel 1",
                edit.file, self.values.version
            )));
        }
        let mirrored = targets::write_all(self.release, &self.root, &self.values.version)?;
        for file in &mirrored {
            say(reporter.notice(&format!("{file}: now at {}", self.values.version)));
        }
        if let Some(lock) = source.lock() {
            say(reporter.notice(&format!("Syncing the lockfile: {}", lock.command())));
            shell::run(lock.command(), &self.root).map_err(|error| error.to_string())?;
        }
        if let (Some(text), Some(file)) = (rotated, self.release.changelog()) {
            write(&self.root.join(file), text)?;
        }
        if let Some(edit) = closed {
            write(&self.root.join(&edit.file), &edit.text)?;
        }
        let touched: Vec<&Edit> = extra.iter().chain(&arch).collect();
        let paths = self.release_paths(&touched, &mirrored, closed)?;
        if start.creates_branch() {
            self.git
                .create_branch(&self.branch)
                .map_err(|error| error.to_string())?;
        }
        self.git
            .commit(&paths, &self.title, &self.body)
            .map_err(|error| error.to_string())?;
        let verify = self.release.bump().verify();
        if !verify.is_empty() {
            say(reporter.notice(&format!(
                "Running the checks on the bump commit: {}",
                verify.join(", ")
            )));
        }
        for command in verify {
            shell::run(command, &self.root).map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    /// The files besides the version manifest that the bump rewrites, with their new text. Each
    /// rewrite target (today the workspace path dependency pins) adds its edits here.
    /// `written` is the version manifest after the version was written.
    fn rewrite_targets(
        &self,
        written: &str,
        say: &dyn Fn(String),
        reporter: &Reporter,
    ) -> Result<Vec<Edit>, String> {
        let source = self.release.source();
        if !source.pins() {
            return Ok(Vec::new());
        }
        let (old, new) = (self.values.previous.as_str(), self.values.version.as_str());
        let mut edits = Vec::new();
        let mut files = vec![(source.file().to_owned(), written.to_owned())];
        let base = Path::new(source.file()).parent().unwrap_or(Path::new(""));
        for member in self.member_manifests(source.file(), written, base)? {
            let path = self.root.join(&member);
            let text = std::fs::read_to_string(&path)
                .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
            files.push((member, text));
        }
        for (file, text) in files {
            let pins = rewrite_pins(&file, &text, old, new).map_err(|error| error.to_string())?;
            for skipped in &pins.skipped {
                say(reporter.notice(&format!(
                    "{file}: leaving the path dependency {skipped} (not {old})"
                )));
            }
            if pins.text != text {
                say(reporter.notice(&format!(
                    "{file}: pinning {} to {new}",
                    pins.rewritten.join(", ")
                )));
                edits.push(Edit {
                    file,
                    text: pins.text,
                });
            }
        }
        Ok(edits)
    }

    /// The manifests of the workspace members of `manifest` (relative to the root, besides the
    /// root manifest itself): literal paths and `dir/*` patterns, without the `exclude`d ones.
    fn member_manifests(
        &self,
        file: &str,
        manifest: &str,
        base: &Path,
    ) -> Result<Vec<String>, String> {
        let members = workspace_members(file, manifest).map_err(|error| error.to_string())?;
        let excluded: BTreeSet<PathBuf> = members.exclude.iter().map(|p| base.join(p)).collect();
        let mut directories = BTreeSet::new();
        for pattern in &members.members {
            if let Some(parent) = pattern.strip_suffix("/*") {
                let parent = base.join(parent);
                let entries = std::fs::read_dir(self.root.join(&parent)).map_err(|error| {
                    format!(
                        "cannot read the workspace member directory {}: {error}",
                        parent.display()
                    )
                })?;
                for entry in entries.flatten() {
                    if entry.path().is_dir() {
                        directories.insert(parent.join(entry.file_name()));
                    }
                }
            } else if pattern.contains(['*', '?', '[']) {
                return Err(format!(
                    "the workspace member pattern `{pattern}` is not supported by the pin rewrite: use literal paths or `dir/*`, or set `pins = false` under [release.version]"
                ));
            } else {
                directories.insert(base.join(pattern.trim_end_matches('/')));
            }
        }
        let root_manifest = Path::new(file);
        Ok(directories
            .into_iter()
            .filter(|directory| !excluded.contains(directory))
            .map(|directory| directory.join("Cargo.toml"))
            .filter(|manifest| manifest != root_manifest && self.root.join(manifest).is_file())
            .map(|manifest| manifest.to_string_lossy().replace('\\', "/"))
            .collect())
    }

    /// Fails when a rewritten file still pins the previous version, before anything uses it.
    fn check_rewritten(&self, edits: &[Edit]) -> Result<(), String> {
        let (old, new) = (self.values.previous.as_str(), self.values.version.as_str());
        for edit in edits {
            let text = std::fs::read_to_string(self.root.join(&edit.file))
                .map_err(|error| format!("cannot read {}: {error}", edit.file))?;
            let left = rewrite_pins(&edit.file, &text, old, new).map_err(|e| e.to_string())?;
            if !left.rewritten.is_empty() {
                return Err(format!(
                    "{} still pins {old}: {}",
                    edit.file,
                    left.rewritten.join(", ")
                ));
            }
        }
        Ok(())
    }

    /// The files to commit, relative to the root: the manifest, the lockfile when tracked and
    /// changed, and the changelog. Fails when anything else changed.
    fn release_paths(
        &self,
        extra: &[&Edit],
        mirrored: &[String],
        closed: Option<&Edit>,
    ) -> Result<Vec<String>, String> {
        let git = |error: tools_core::adapters::git::GitError| error.to_string();
        let prefix = self.git.prefix().map_err(git)?;
        let changed: BTreeSet<String> =
            self.git.changed_paths().map_err(git)?.into_iter().collect();
        let source = self.release.source();
        let lock_file = source.lock().and_then(|lock| lock.file());
        let mut paths = vec![source.file().to_owned()];
        let mut allowed: BTreeSet<String> = BTreeSet::from([format!("{prefix}{}", source.file())]);
        for edit in extra.iter().filter(|edit| edit.file != source.file()) {
            paths.push(edit.file.clone());
            allowed.insert(format!("{prefix}{}", edit.file));
        }
        if let Some(edit) = closed {
            paths.push(edit.file.clone());
            allowed.insert(format!("{prefix}{}", edit.file));
        }
        for file in mirrored {
            if !paths.contains(file) {
                paths.push(file.clone());
            }
            allowed.insert(format!("{prefix}{file}"));
        }
        if let Some(file) = lock_file {
            let full = format!("{prefix}{file}");
            if changed.contains(&full) && self.git.is_tracked(&full).map_err(git)? {
                paths.push(file.to_owned());
            }
            allowed.insert(full);
        }
        if let Some(file) = self.release.changelog() {
            paths.push(file.to_owned());
            allowed.insert(format!("{prefix}{file}"));
        }
        let unexpected: Vec<&String> = changed.difference(&allowed).collect();
        if !unexpected.is_empty() {
            let list: Vec<&str> = unexpected.iter().map(|path| path.as_str()).collect();
            return Err(format!(
                "the bump changed files it does not commit: {}. If the lock command rewrites one, declare it as `lock.file` under [release.version]",
                list.join(", ")
            ));
        }
        Ok(paths)
    }

    /// Pushes the bump branch and opens the pull request, returning its URL.
    fn publish(
        &self,
        start: &Start,
        reporter: &Reporter,
        say: &dyn Fn(String),
    ) -> Result<String, Exit> {
        let no_verify = !self.release.bump().verify().is_empty();
        let push_command = format!(
            "git push{} -u {REMOTE} {}",
            if no_verify { " --no-verify" } else { "" },
            quote(&self.branch)
        );
        let pr_command = format!(
            "gh pr create --base {} --head {} --title {} --body {}",
            quote(&self.base),
            quote(&self.branch),
            quote(&self.title),
            quote(&self.body)
        );
        let discard = start.discard();
        say(reporter.notice(&format!("Pushing {} to {REMOTE}", self.branch)));
        let pushed = self
            .git
            .push(REMOTE, &self.branch, no_verify)
            .map_err(|error| Exit::failed(reporter.error(&error.to_string())))?;
        if !pushed.success {
            return Err(Exit::failed(reporter.error(&format!(
                "git push of {branch} failed; no pull request was opened. git said:\n{said}\nFix the cause and retry with: {push_command} && {pr_command}\nor discard the bump with: {discard} (and git push {REMOTE} --delete {branch} if it reached {REMOTE})",
                branch = self.branch,
                said = or_nothing(&pushed.stderr),
            ))));
        }
        GhRunner::default()
            .pr_create(&self.base, &self.branch, &self.title, &self.body)
            .map_err(|error| {
                Exit::failed(reporter.error(&format!(
                    "{branch} was pushed, but opening the pull request failed. gh said:\n{error}\nFix the cause and open it with: {pr_command}\nor discard the bump with: {discard} && git push {REMOTE} --delete {branch}",
                    branch = self.branch,
                )))
            })
    }
}

impl Plan<'_> {
    /// The branch holding the workflow pins, stacked on the bump branch.
    fn pins_branch(&self) -> String {
        format!("{}-pins", self.branch)
    }

    /// Commits the workflow pins on a branch stacked on the bump branch and opens their pull
    /// request with `gh stack`, returning its URL; `None` when no pins are declared or they
    /// already hold the new tag. The bump pull request is already open, so a failure here is
    /// reported with the commands to finish by hand.
    fn publish_pins(
        &self,
        bump_url: &str,
        reporter: &Reporter,
        say: &dyn Fn(String),
    ) -> Result<Option<String>, Exit> {
        if self.release.bump().pins().is_empty() {
            return Ok(None);
        }
        let tag = self.release.tag_for(&self.values.version);
        let branch = self.pins_branch();
        let failed = |message: String| {
            Exit::failed(reporter.error(&format!(
                "the bump PR is open ({bump_url}), but the workflow pins PR failed: {message}\nMove the pins to {tag} by hand (tools.toml [[release.bump.pins]]) or stack them with `gh stack`."
            )))
        };
        let edits =
            pins::rewrite_all(self.release, &self.root, &self.values.version).map_err(failed)?;
        if edits.is_empty() {
            say(reporter.notice(&format!("The workflow pins already hold {tag}: no pins PR")));
            return Ok(None);
        }
        let issue = self
            .values
            .issue
            .map_or_else(String::new, |n| format!(" (#{n})"));
        let title = format!("chore: pin release workflows to {tag}{issue}");
        let body = format!(
            "Moves the release workflow version pins to {tag}. Stacked on the bump PR {bump_url}: merge it once {tag} is released, because the workflows install that binary.{}",
            self.values.issue.map_or_else(String::new, |n| {
                format!("\n\n{} #{n}", self.values.release_keyword())
            })
        );
        say(reporter.notice(&format!(
            "Pinning the release workflows to {tag} on {branch}"
        )));
        self.git
            .create_branch(&branch)
            .map_err(|e| failed(e.to_string()))?;
        for edit in &edits {
            write(&self.root.join(&edit.file), &edit.text).map_err(failed)?;
        }
        let files: Vec<String> = edits.iter().map(|edit| edit.file.clone()).collect();
        self.git
            .commit(&files, &title, &body)
            .map_err(|e| failed(e.to_string()))?;
        let gh = GhRunner::default();
        gh.stack_submit(&self.root, &[self.branch.as_str(), branch.as_str()])
            .map_err(|e| failed(e.to_string()))?;
        gh.pr_edit(&self.root, &branch, &title, &body)
            .map_err(|e| failed(e.to_string()))?;
        let url = gh
            .pr_url(&self.root, &branch)
            .map_err(|e| failed(e.to_string()))?;
        self.git
            .switch(&self.branch)
            .map_err(|e| failed(e.to_string()))?;
        Ok(Some(url))
    }
}

/// A file the bump rewrites besides the version manifest.
#[derive(Debug)]
struct Edit {
    /// Relative to the repository root.
    file: String,
    /// The new text.
    text: String,
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    std::fs::write(path, text).map_err(|error| format!("cannot write {}: {error}", path.display()))
}

fn or_nothing(text: &str) -> &str {
    if text.is_empty() { "(no output)" } else { text }
}

/// `word` quoted for a POSIX shell when it needs it.
fn quote(word: &str) -> String {
    let plain = !word.is_empty()
        && word
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_./:@%+=,".contains(&byte));
    if plain {
        word.to_owned()
    } else {
        format!("'{}'", word.replace('\'', r"'\''"))
    }
}

#[cfg(test)]
mod tests {
    use super::quote;

    #[test]
    fn quoting_leaves_plain_words_and_wraps_the_rest() {
        assert_eq!(quote("chore/90"), "chore/90");
        assert_eq!(quote("chore: bump (#9)"), "'chore: bump (#9)'");
        assert_eq!(quote("it's"), r"'it'\''s'");
        assert_eq!(quote(""), "''");
    }
}
