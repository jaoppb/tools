//! `tools release package <tag> <target> <out>`: the release archive of one target.
//!
//! `[release.package]` declares the binaries and the extra paths. The command writes
//! `<out>/<name>-<tag>-<target>.tar.gz`, holding one top-level directory of the same name, and
//! `<out>/<name>-<tag>-<target>.tar.gz.sha256` in `sha256sum` format. Binary and extra paths may
//! use `{target}`; directories are copied recursively and symlinks are followed. Unless
//! `static = false` (or `static` names target patterns the target does not match), every binary
//! must be a statically linked ELF file (see [`elf`]). The archive
//! is reproducible: entries are sorted, owned by 0:0 and carry no time. Nothing is written
//! unless every input was read and checked. The archive path goes to standard output, and the
//! outputs `archive`, `checksum`, `sha256` and `name` follow [`super::report`].
//!
//! Exit 1 is a refusal (a tag that is not a release tag, a target that is not a file name part,
//! a missing input, a binary that is not statically linked); exit 2 a run that cannot complete
//! (configuration, I/O).

pub mod cli;
pub mod elf;

use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;

use tools_core::adapters::download::sha256_hex;
use tools_core::domain::release::package::{Package, file_name, is_component, resolve};

use super::load;
use super::report::Reporter;
use crate::Exit;
use cli::Arguments;

/// What to say when `tools.toml` has no `[release.package]` table.
const NO_PACKAGE: &str = "tools.toml has no [release.package] table: declare the archive, for example\n\n[release.package]\nname = \"app\"\nbinaries = [\"target/{target}/release/app\"]\nextra = [\"LICENSE\", \"README.md\"]";

/// Why a run stops: a refusal (exit 1) or a failure to complete (exit 2).
#[derive(Debug)]
enum Stop {
    Refused(String),
    Failed(String),
}

/// One path of the archive.
#[derive(Debug)]
enum Entry {
    Dir,
    File { bytes: Vec<u8>, mode: u32 },
}

/// Runs `tools release package` with this reporter.
///
/// # Errors
///
/// Returns an [`Exit`] with code 1 when the run refuses, and 2 when it cannot complete.
pub fn run_with(arguments: &Arguments, reporter: &Reporter) -> Result<Exit, Exit> {
    let (release, root) = load(arguments.config(), reporter)?;
    let package = release
        .package()
        .ok_or_else(|| Exit::failed(reporter.error(NO_PACKAGE)))?;
    let (tag, target) = (arguments.tag(), arguments.target());
    let refuse = |message: String| Exit::new(reporter.error(&message), 1);
    if release.version_of_tag(tag).is_none() {
        return Err(refuse(format!(
            "'{tag}' is not a release tag (the prefix '{}' then X.Y.Z or X.Y.Z-rc.N)",
            release.tag_prefix()
        )));
    }
    if !is_component(target) {
        return Err(refuse(format!(
            "'{target}' is not a target triple (letters, digits, '.', '_' and '-')"
        )));
    }
    let stem = package.stem(tag, target);
    let entries =
        collect(package, &root, target, &stem).map_err(|stop| stop_exit(stop, reporter))?;
    let archive = pack(&entries).map_err(|stop| stop_exit(stop, reporter))?;
    let digest = sha256_hex(&archive);
    let fail = |message: String| Exit::failed(reporter.error(&message));
    let out = arguments.out();
    std::fs::create_dir_all(out)
        .map_err(|e| fail(format!("cannot create {}: {e}", out.display())))?;
    let archive_file = format!("{stem}.tar.gz");
    let archive_path = out.join(&archive_file);
    let checksum_path = out.join(format!("{archive_file}.sha256"));
    std::fs::write(&archive_path, &archive)
        .map_err(|e| fail(format!("cannot write {}: {e}", archive_path.display())))?;
    std::fs::write(&checksum_path, format!("{digest}  {archive_file}\n"))
        .map_err(|e| fail(format!("cannot write {}: {e}", checksum_path.display())))?;
    writeln!(std::io::stdout().lock(), "{}", archive_path.display())
        .map_err(|e| fail(format!("cannot write the archive path: {e}")))?;
    reporter
        .outputs_to_file(&[
            ("archive", &archive_path.display().to_string()),
            ("checksum", &checksum_path.display().to_string()),
            ("sha256", digest.as_str()),
            ("name", stem.as_str()),
        ])
        .map_err(|e| fail(format!("cannot write the outputs: {e}")))?;
    Ok(Exit::new(String::new(), 0))
}

fn stop_exit(stop: Stop, reporter: &Reporter) -> Exit {
    match stop {
        Stop::Refused(message) => Exit::new(reporter.error(&message), 1),
        Stop::Failed(message) => Exit::failed(reporter.error(&message)),
    }
}

/// Reads and checks every input, as the entries of the archive under `stem`.
fn collect(
    package: &Package,
    root: &Path,
    target: &str,
    stem: &str,
) -> Result<BTreeMap<String, Entry>, Stop> {
    let mut entries = BTreeMap::new();
    entries.insert(format!("{stem}/"), Entry::Dir);
    for binary in package.binaries() {
        let declared = resolve(binary, target);
        let path = root.join(&declared);
        let bytes = read_file(&path, &declared)?;
        if package.static_check(target) {
            elf::check_static(&bytes).map_err(|why| Stop::Refused(format!("{declared} {why}")))?;
        }
        let name = file_name(&declared).unwrap_or_default();
        add(
            &mut entries,
            format!("{stem}/{name}"),
            Entry::File { bytes, mode: 0o755 },
        )?;
    }
    for extra in package.extra() {
        let from = resolve(extra.from(), target);
        let to = format!("{stem}/{}", resolve(extra.to(), target).trim_matches('/'));
        copy(&mut entries, &root.join(&from), &from, &to)?;
    }
    Ok(entries)
}

fn add(entries: &mut BTreeMap<String, Entry>, path: String, entry: Entry) -> Result<(), Stop> {
    if let Some((parents, _)) = path.rsplit_once('/') {
        let mut dir = String::new();
        for part in parents.split('/') {
            dir.push_str(part);
            dir.push('/');
            entries.entry(dir.clone()).or_insert(Entry::Dir);
        }
    }
    match (entries.get(&path), &entry) {
        (Some(Entry::Dir), Entry::Dir) => Ok(()),
        (Some(_), _) => Err(Stop::Refused(format!("{path} is in the archive twice"))),
        (None, _) => {
            entries.insert(path, entry);
            Ok(())
        }
    }
}

/// Copies `source` (a file or a directory) to `to`, following symlinks.
fn copy(
    entries: &mut BTreeMap<String, Entry>,
    source: &Path,
    declared: &str,
    to: &str,
) -> Result<(), Stop> {
    let metadata = std::fs::metadata(source).map_err(|e| io_stop(declared, &e))?;
    if metadata.is_dir() {
        add(entries, format!("{to}/"), Entry::Dir)?;
        let mut children = std::fs::read_dir(source)
            .and_then(|read| {
                read.map(|e| e.map(|e| e.file_name()))
                    .collect::<Result<Vec<_>, _>>()
            })
            .map_err(|e| io_stop(declared, &e))?;
        children.sort();
        for child in children {
            let name = child.to_string_lossy();
            copy(
                entries,
                &source.join(&child),
                &format!("{declared}/{name}"),
                &format!("{to}/{name}"),
            )?;
        }
        Ok(())
    } else {
        let bytes = read_file(source, declared)?;
        let mode = if is_executable(&metadata) {
            0o755
        } else {
            0o644
        };
        add(entries, to.to_owned(), Entry::File { bytes, mode })
    }
}

#[cfg(unix)]
fn is_executable(metadata: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    metadata.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn is_executable(_: &std::fs::Metadata) -> bool {
    false
}

fn read_file(path: &Path, declared: &str) -> Result<Vec<u8>, Stop> {
    let metadata = std::fs::metadata(path).map_err(|e| io_stop(declared, &e))?;
    if !metadata.is_file() {
        return Err(Stop::Refused(format!("{declared} is not a file")));
    }
    std::fs::read(path).map_err(|e| io_stop(declared, &e))
}

fn io_stop(declared: &str, error: &std::io::Error) -> Stop {
    if error.kind() == std::io::ErrorKind::NotFound {
        Stop::Refused(format!("{declared} not found: build it first"))
    } else {
        Stop::Failed(format!("cannot read {declared}: {error}"))
    }
}

/// The reproducible `.tar.gz` of `entries`.
fn pack(entries: &BTreeMap<String, Entry>) -> Result<Vec<u8>, Stop> {
    let failed = |e: std::io::Error| Stop::Failed(format!("cannot build the archive: {e}"));
    let encoder = flate2::GzBuilder::new().write(Vec::new(), flate2::Compression::best());
    let mut builder = tar::Builder::new(encoder);
    for (path, entry) in entries {
        let mut header = tar::Header::new_gnu();
        header.set_mtime(0);
        header.set_uid(0);
        header.set_gid(0);
        match entry {
            Entry::Dir => {
                header.set_entry_type(tar::EntryType::Directory);
                header.set_mode(0o755);
                header.set_size(0);
                builder
                    .append_data(&mut header, path, std::io::empty())
                    .map_err(failed)?;
            }
            Entry::File { bytes, mode } => {
                header.set_entry_type(tar::EntryType::Regular);
                header.set_mode(*mode);
                header.set_size(bytes.len() as u64);
                builder
                    .append_data(&mut header, path, bytes.as_slice())
                    .map_err(failed)?;
            }
        }
    }
    builder
        .into_inner()
        .and_then(flate2::write::GzEncoder::finish)
        .map_err(failed)
}

#[cfg(test)]
mod tests;
