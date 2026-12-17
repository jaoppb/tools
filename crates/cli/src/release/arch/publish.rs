//! `tools release arch publish`: the packages that declare `aur` pushed to their AUR repository.
//!
//! Everything that can fail is done before the first push: the PKGBUILDs are checked at the
//! version, `.SRCINFO` is generated with `makepkg --printsrcinfo`, and every repository is cloned
//! and staged. Only then is each commit pushed, plainly (never forced); an unchanged package is
//! skipped. With `--dry-run` the clone is anonymous (https, no key) and the diff is shown instead.
//!
//! The SSH key is read from the environment by the caller, written to a `0600` file in a private
//! temporary directory for the run and removed afterwards. Nothing the commands print goes out
//! without the key scrubbed from it.

use std::path::{Path, PathBuf};
use std::process::Command;

use tools_core::domain::release::arch::{Arch, Kind, Package};
use tools_core::domain::release::{Release, Version};

use super::super::report::Reporter;
use crate::Exit;

/// Runs a program; tests replace it.
pub trait Runner {
    /// The stdout of `program args` run in `dir` with these extra environment variables.
    ///
    /// # Errors
    ///
    /// Returns the stderr (or a description) when the program cannot run or fails.
    fn run(
        &self,
        program: &str,
        args: &[&str],
        dir: Option<&Path>,
        env: &[(String, String)],
    ) -> Result<String, String>;
}

/// Runs real programs.
#[derive(Debug, Clone, Copy, Default)]
pub struct System;

impl Runner for System {
    fn run(
        &self,
        program: &str,
        args: &[&str],
        dir: Option<&Path>,
        env: &[(String, String)],
    ) -> Result<String, String> {
        let mut command = Command::new(program);
        command.args(args).stdin(std::process::Stdio::null());
        if let Some(dir) = dir {
            command.current_dir(dir);
        }
        for (name, value) in env {
            command.env(name, value);
        }
        let output = command
            .output()
            .map_err(|error| format!("cannot run {program}: {error}"))?;
        if output.status.success() {
            Ok(String::from_utf8_lossy(&output.stdout).into_owned())
        } else {
            Err(format!(
                "{program} {} failed ({}): {}",
                args.first().copied().unwrap_or_default(),
                output.status,
                String::from_utf8_lossy(&output.stderr).trim()
            ))
        }
    }
}

const AUR_SSH: &str = "ssh://aur@aur.archlinux.org";
const AUR_HTTPS: &str = "https://aur.archlinux.org";

/// A package ready to be pushed: its clone holds the staged files.
struct Staged {
    name: String,
    dir: PathBuf,
    changed: bool,
}

/// A private temporary directory removed on drop.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Result<Self, String> {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("tools-aur-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        restrict(&dir, 0o700)?;
        Ok(Self(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(unix)]
fn restrict(path: &Path, mode: u32) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
        .map_err(|e| format!("cannot restrict {}: {e}", path.display()))
}

#[cfg(not(unix))]
fn restrict(_: &Path, _: u32) -> Result<(), String> {
    Ok(())
}

/// `text` with every line of the key replaced, so a failing command cannot leak it.
fn scrub(text: &str, key: Option<&str>) -> String {
    let mut out = text.to_owned();
    for line in key.into_iter().flat_map(str::lines) {
        let line = line.trim();
        if line.len() >= 8 {
            out = out.replace(line, "***");
        }
    }
    out
}

/// Writes the key to `<scratch>/id` (`0600`) and returns the `GIT_SSH_COMMAND` that uses it.
fn ssh_command(scratch: &Path, key: &str) -> Result<String, String> {
    let file = scratch.join("id");
    let mut body = key.replace("\r\n", "\n");
    if !body.ends_with('\n') {
        body.push('\n');
    }
    std::fs::write(&file, body).map_err(|e| format!("cannot write the key file: {e}"))?;
    restrict(&file, 0o600)?;
    let known = scratch.join("known_hosts");
    Ok(format!(
        "ssh -i '{}' -o IdentitiesOnly=yes -o StrictHostKeyChecking=accept-new -o UserKnownHostsFile='{}'",
        file.display(),
        known.display()
    ))
}

/// `tools release arch publish`.
///
/// `key` is the private key, when the environment has one; a dry run never uses it.
///
/// # Errors
///
/// Returns an [`Exit`] with code 1 when the run refuses or a push fails, and 2 when it cannot
/// complete (unreadable files, no scratch space).
#[allow(clippy::too_many_arguments)]
pub fn publish(
    release: &Release,
    arch: &Arch,
    root: &Path,
    version: &str,
    dry_run: bool,
    key: Option<&str>,
    runner: &dyn Runner,
    reporter: &Reporter,
) -> Result<Exit, Exit> {
    let key = if dry_run { None } else { key };
    let scrubbed = |text: &str| scrub(text, key);
    let refuse = |message: &str| Exit::new(reporter.error(&scrubbed(message)), 1);
    let fail = |message: &str| Exit::failed(reporter.error(&scrubbed(message)));
    let parsed = Version::new(version);
    if !parsed.release().is_some_and(|r| !r.is_prerelease()) {
        return Err(refuse(&format!(
            "'{version}' is not X.Y.Z: a release candidate is not published"
        )));
    }
    let tag = release.tag_for(&parsed);
    let mut lines = Vec::new();
    let mut targets: Vec<&Package> = Vec::new();
    for package in arch.packages() {
        match (package.aur(), package.kind()) {
            (Some(_), Kind::Release) => targets.push(package),
            (Some(name), Kind::Git) => {
                lines.push(reporter.notice(&format!("{name} follows the branch: not published")))
            }
            (None, _) => {}
        }
    }
    if targets.is_empty() {
        return Err(refuse(
            "no release package declares `aur`: add `aur = \"<package>\"` to a [[release.arch.packages]]",
        ));
    }

    // Everything that can be wrong, before anything is cloned or pushed.
    let mut problems = Vec::new();
    let mut srcinfos = Vec::new();
    for package in &targets {
        let path = root.join(package.file());
        let text = std::fs::read_to_string(&path)
            .map_err(|e| fail(&format!("cannot read {}: {e}", path.display())))?;
        let found = package.problems(&text, Some(version));
        let dir = path.parent().unwrap_or_else(|| Path::new("."));
        for extra in package.files() {
            if !dir.join(extra).is_file() {
                problems.push(format!("{}: `{extra}` is not a file", package.file()));
            }
        }
        if found.is_empty() {
            let file = path.file_name().map_or_else(
                || "PKGBUILD".into(),
                |name| name.to_string_lossy().into_owned(),
            );
            // `-p`: a directory can hold several declared PKGBUILDs; read this one, not `./PKGBUILD`.
            match runner.run("makepkg", &["--printsrcinfo", "-p", &file], Some(dir), &[]) {
                Ok(srcinfo) => srcinfos.push(srcinfo),
                Err(error) => {
                    problems.push(format!(
                        "{}: cannot generate .SRCINFO: {error}",
                        package.file()
                    ));
                    srcinfos.push(String::new());
                }
            }
        } else {
            problems.extend(found);
            srcinfos.push(String::new());
        }
    }
    if !problems.is_empty() {
        let lines: Vec<String> = problems
            .iter()
            .map(|p| reporter.error(&scrubbed(p)))
            .collect();
        return Err(Exit::new(lines.join("\n"), 1));
    }

    let scratch = Scratch::new().map_err(|e| fail(&e))?;
    let mut env: Vec<(String, String)> = Vec::new();
    if let Some(key) = key {
        env.push((
            "GIT_SSH_COMMAND".to_owned(),
            ssh_command(&scratch.0, key).map_err(|e| fail(&e))?,
        ));
    }
    let base = if dry_run { AUR_HTTPS } else { AUR_SSH };
    let git = |args: &[&str], dir: Option<&Path>| {
        runner.run("git", args, dir, &env).map_err(|e| scrubbed(&e))
    };

    // Clone and stage every package; nothing is pushed unless all of it worked.
    let mut staged: Vec<Staged> = Vec::new();
    let mut errors = Vec::new();
    for (package, srcinfo) in targets.iter().zip(&srcinfos) {
        let name = package.aur().unwrap_or_default().to_owned();
        let clone = scratch.0.join(&name);
        let result = stage(
            package,
            srcinfo,
            root,
            &clone,
            &format!("{base}/{name}.git"),
            &git,
        );
        match result {
            Ok(changed) => staged.push(Staged {
                name,
                dir: clone,
                changed,
            }),
            Err(error) => errors.push(format!("{name}: {error}")),
        }
    }
    if !errors.is_empty() {
        let lines: Vec<String> = errors
            .iter()
            .map(|e| reporter.error(&scrubbed(e)))
            .collect();
        return Err(Exit::new(lines.join("\n"), 1));
    }

    let mut published: Vec<String> = Vec::new();
    for item in &staged {
        if !item.changed {
            lines.push(reporter.notice(&format!("{}: up to date", item.name)));
            continue;
        }
        if dry_run {
            let diff = git(&["diff", "--cached", "--stat", "--patch"], Some(&item.dir))
                .map_err(|e| refuse(&format!("{}: {e}", item.name)))?;
            lines.push(reporter.notice(&format!(
                "{}: would publish {version}\n{}",
                item.name,
                scrubbed(diff.trim_end())
            )));
            continue;
        }
        let message = arch.aur().message(version, &tag, &item.name);
        let pushed = commit_and_push(&message, &item.dir, &git);
        if let Err(error) = pushed {
            let done = if published.is_empty() {
                "nothing was published".to_owned()
            } else {
                format!("already published: {}", published.join(", "))
            };
            return Err(refuse(&format!("{}: {error} ({done})", item.name)));
        }
        published.push(item.name.clone());
        lines.push(reporter.notice(&format!("{}: published {version}", item.name)));
    }
    Ok(Exit::new(lines.join("\n"), 0))
}

type Git<'a> = dyn Fn(&[&str], Option<&Path>) -> Result<String, String> + 'a;

/// Clones `url` into `clone`, copies the PKGBUILD, extra files and `.SRCINFO` in, stages them and
/// says whether anything changed.
fn stage(
    package: &Package,
    srcinfo: &str,
    root: &Path,
    clone: &Path,
    url: &str,
    git: &Git<'_>,
) -> Result<bool, String> {
    let clone_arg = clone.to_string_lossy();
    git(&["clone", "--quiet", "--", url, &clone_arg], None)?;
    let from = root.join(package.file());
    let from_dir = from.parent().unwrap_or_else(|| Path::new("."));
    let mut copies = vec![("PKGBUILD".to_owned(), from.clone())];
    copies.extend(
        package
            .files()
            .iter()
            .map(|f| (f.clone(), from_dir.join(f))),
    );
    for (name, source) in copies {
        let target = clone.join(&name);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
        }
        std::fs::copy(&source, &target)
            .map_err(|e| format!("cannot copy {}: {e}", source.display()))?;
    }
    std::fs::write(clone.join(".SRCINFO"), srcinfo)
        .map_err(|e| format!("cannot write .SRCINFO: {e}"))?;
    git(&["add", "--all"], Some(clone))?;
    Ok(!git(&["status", "--porcelain"], Some(clone))?
        .trim()
        .is_empty())
}

fn commit_and_push(message: &str, dir: &Path, git: &Git<'_>) -> Result<(), String> {
    if git(&["config", "user.email"], Some(dir)).is_err() {
        git(&["config", "user.name", "tools release"], Some(dir))?;
        git(
            &[
                "config",
                "user.email",
                "tools-release@users.noreply.github.com",
            ],
            Some(dir),
        )?;
    }
    git(&["commit", "--quiet", "-m", message], Some(dir))?;
    git(&["push", "--quiet", "origin", "HEAD:master"], Some(dir))?;
    Ok(())
}

#[cfg(test)]
mod tests;
