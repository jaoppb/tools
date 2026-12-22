//! `tools release arch`: the Arch PKGBUILDs declared under `[[release.arch.packages]]`.
//!
//! - `update <X.Y.Z>` points every release package at the version: `pkgver`, `pkgrel=1` and the
//!   declared `sha256sums` arrays, whose digests are fetched (a `url` is hashed, a `checksum_url`
//!   read). Everything is fetched and rewritten in memory first; the files are written only when
//!   all of it worked, and not with `--dry-run`. `kind = "git"` packages are never touched.
//! - `publish <X.Y.Z> [--dry-run]` pushes the packages that declare `aur` to the AUR: see
//!   [`publish`].
//! - `check [<X.Y.Z> | --manifest]` reads the PKGBUILDs offline: the lines to maintain are
//!   present, the version matches when given (`--manifest`: the one of the `[release.version]`
//!   manifest, not compared at a release candidate), and `bash -n` and `makepkg --printsrcinfo` accept them
//!   (`makepkg` is skipped with a notice where it is not installed).
//!
//! Exit 1 is a refusal (a version that is not `X.Y.Z`, a fetch or digest that fails, a PKGBUILD
//! that is wrong); exit 2 a run that cannot complete (configuration, unreadable files).

pub mod cli;
pub mod publish;

use std::collections::HashMap;
use std::path::Path;
use std::process::Command;

use tools_core::adapters::download::{Curl, Download, sha256_hex};
use tools_core::adapters::manifest::read_version;
use tools_core::domain::release::arch::{Arch, Kind, Package, Source, is_digest, parse_digest};
use tools_core::domain::release::{Release, Version};

use super::report::Reporter;
use super::{load, repository_of_checkout};
use crate::Exit;
use cli::{Arguments, Verb};

/// What to say when `tools.toml` has no `[release.arch]` table.
const NO_ARCH: &str = "tools.toml has no [release.arch] table: declare the PKGBUILDs, for example\n\n[[release.arch.packages]]\nfile = \"contrib/arch/app/PKGBUILD\"\nsums = { sha256sums = { url = \"https://github.com/{repo}/archive/{tag}/app-{version}.tar.gz\" } }";

/// Runs `tools release arch` with this reporter.
///
/// # Errors
///
/// Returns an [`Exit`] with code 1 when the run refuses, and 2 when it cannot complete.
pub fn run_with(arguments: &Arguments, reporter: &Reporter) -> Result<Exit, Exit> {
    let (release, root) = load(arguments.config(), reporter)?;
    let arch = release
        .arch()
        .ok_or_else(|| Exit::failed(reporter.error(NO_ARCH)))?;
    match arguments.verb() {
        Verb::Update { version, dry_run } => {
            let repo =
                repository_of_checkout(&root).map_err(|e| Exit::failed(reporter.error(&e)))?;
            update(
                &release, arch, &root, version, &repo, *dry_run, &Curl, reporter,
            )
        }
        Verb::Publish { version, dry_run } => {
            let key = std::env::var(arch.aur().key_env())
                .ok()
                .filter(|k| !k.trim().is_empty());
            publish::publish(
                &release,
                arch,
                &root,
                version,
                *dry_run,
                key.as_deref(),
                &publish::System,
                reporter,
            )
        }
        Verb::Check { version, manifest } => {
            if *manifest {
                let (version, notes) = manifest_version(&release, &root, reporter)?;
                check_with(arch, &root, version.as_deref(), &notes, reporter)
            } else {
                check(arch, &root, version.as_deref(), reporter)
            }
        }
    }
}

/// `tools release arch update`, downloading with `download`.
///
/// # Errors
///
/// As [`run_with`].
#[allow(clippy::too_many_arguments)]
pub fn update(
    release: &Release,
    arch: &Arch,
    root: &Path,
    version: &str,
    repo: &str,
    dry_run: bool,
    download: &dyn Download,
    reporter: &Reporter,
) -> Result<Exit, Exit> {
    let refuse = |message: &str| Exit::new(reporter.error(message), 1);
    let parsed = Version::new(version);
    if !parsed.release().is_some_and(|r| !r.is_prerelease()) {
        return Err(refuse(&format!(
            "'{version}' is not X.Y.Z: a release candidate has no PKGBUILD"
        )));
    }
    let tag = release.tag_for(&parsed);
    let mut cache: HashMap<String, Result<Vec<u8>, String>> = HashMap::new();
    let mut writes: Vec<(std::path::PathBuf, String, &Package)> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    for package in arch.packages().iter().filter(|p| p.kind() == Kind::Release) {
        let path = root.join(package.file());
        let text = std::fs::read_to_string(&path).map_err(|error| {
            Exit::failed(reporter.error(&format!("cannot read {}: {error}", path.display())))
        })?;
        errors.extend(package.uncovered(&text));
        let mut digests: Vec<(String, String)> = Vec::new();
        for sum in package.sums() {
            let url = sum.url(version, &tag, repo);
            let body = cache
                .entry(url.clone())
                .or_insert_with(|| download.get(&url))
                .clone();
            let digest = body.and_then(|bytes| match sum.source() {
                Source::Url(_) => Ok(sha256_hex(&bytes)),
                Source::Checksum(_) => parse_digest(&String::from_utf8_lossy(&bytes))
                    .map_err(|error| format!("{url}: {error}")),
            });
            match digest {
                Ok(digest) if is_digest(&digest) => {
                    digests.push((sum.array().to_owned(), digest));
                }
                Ok(digest) => errors.push(format!("{url}: '{digest}' is not a sha256 digest")),
                Err(error) => errors.push(format!("{}: {error}", package.file())),
            }
        }
        let pairs: Vec<(&str, &str)> = digests
            .iter()
            .map(|(a, d)| (a.as_str(), d.as_str()))
            .collect();
        match package.rewrite(&text, version, &pairs) {
            Ok(new) => writes.push((path, new, package)),
            Err(error) => errors.push(error),
        }
    }
    if !errors.is_empty() {
        let lines: Vec<String> = errors.iter().map(|e| reporter.error(e)).collect();
        return Err(Exit::new(lines.join("\n"), 1));
    }
    let mut lines = Vec::new();
    for (path, new, package) in &writes {
        let verb = if dry_run { "Would update" } else { "Updated" };
        if !dry_run {
            std::fs::write(path, new).map_err(|error| {
                Exit::failed(reporter.error(&format!("cannot write {}: {error}", path.display())))
            })?;
        }
        lines.push(reporter.notice(&format!("{verb} {} to {version}", package.file())));
    }
    for package in arch.packages().iter().filter(|p| p.kind() == Kind::Git) {
        lines.push(reporter.notice(&format!(
            "{} follows the branch: left alone",
            package.file()
        )));
    }
    Ok(Exit::new(lines.join("\n"), 0))
}

/// The version `check --manifest` compares with: the manifest's, `None` (with a notice) while it
/// is a release candidate, which has no PKGBUILD.
fn manifest_version(
    release: &Release,
    root: &Path,
    reporter: &Reporter,
) -> Result<(Option<String>, Vec<String>), Exit> {
    let path = root.join(release.source().file());
    let text = std::fs::read_to_string(&path).map_err(|error| {
        Exit::failed(reporter.error(&format!("cannot read {}: {error}", path.display())))
    })?;
    let found = read_version(release.source(), &text)
        .map_err(|error| Exit::failed(reporter.error(&error.to_string())))?;
    match found.version.release() {
        Some(r) if r.is_prerelease() => Ok((
            None,
            vec![reporter.notice(&format!(
                "{} is a release candidate, which has no PKGBUILD: the pkgver comparison is skipped",
                found.version
            ))],
        )),
        Some(_) => Ok((Some(found.version.to_string()), Vec::new())),
        None => Err(Exit::new(
            reporter.error(&format!(
                "{} is '{}', which is not a release version (X.Y.Z)",
                release.source().file(),
                found.version
            )),
            1,
        )),
    }
}

fn check(
    arch: &Arch,
    root: &Path,
    version: Option<&str>,
    reporter: &Reporter,
) -> Result<Exit, Exit> {
    check_with(arch, root, version, &[], reporter)
}

fn check_with(
    arch: &Arch,
    root: &Path,
    version: Option<&str>,
    notes: &[String],
    reporter: &Reporter,
) -> Result<Exit, Exit> {
    let mut problems = Vec::new();
    let mut lines = notes.to_vec();
    let makepkg = on_path("makepkg");
    for package in arch.packages() {
        let path = root.join(package.file());
        let text = std::fs::read_to_string(&path).map_err(|error| {
            Exit::failed(reporter.error(&format!("cannot read {}: {error}", path.display())))
        })?;
        let found = package.problems(&text, version);
        let clean = found.is_empty();
        problems.extend(found);
        if clean && let Err(error) = lint(&path, makepkg) {
            problems.push(format!("{}: {error}", package.file()));
        } else if clean {
            lines.push(reporter.notice(&format!("ok: {}", package.file())));
        }
    }
    if !makepkg {
        lines.push(reporter.notice("makepkg not found: skipped the makepkg --printsrcinfo check"));
    }
    if problems.is_empty() {
        Ok(Exit::new(lines.join("\n"), 0))
    } else {
        let errors: Vec<String> = problems.iter().map(|p| reporter.error(p)).collect();
        Err(Exit::new(errors.join("\n"), 1))
    }
}

fn on_path(program: &str) -> bool {
    Command::new(program).arg("--version").output().is_ok()
}

/// `bash -n` on the PKGBUILD, then `makepkg --printsrcinfo -p <file>` in its directory when installed.
fn lint(path: &Path, makepkg: bool) -> Result<(), String> {
    let syntax = Command::new("bash")
        .arg("-n")
        .arg(path)
        .output()
        .map_err(|error| format!("cannot run bash: {error}"))?;
    if !syntax.status.success() {
        return Err(format!(
            "bash -n failed: {}",
            String::from_utf8_lossy(&syntax.stderr).trim()
        ));
    }
    if makepkg {
        let dir = path.parent().unwrap_or_else(|| Path::new("."));
        let file = path.file_name().unwrap_or_else(|| "PKGBUILD".as_ref());
        let parsed = Command::new("makepkg")
            .arg("--printsrcinfo")
            .arg("-p")
            .arg(file)
            .current_dir(dir)
            .output()
            .map_err(|error| format!("cannot run makepkg: {error}"))?;
        if !parsed.status.success() {
            return Err(format!(
                "makepkg --printsrcinfo failed: {}",
                String::from_utf8_lossy(&parsed.stderr).trim()
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
