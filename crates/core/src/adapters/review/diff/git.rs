//! Reads the facts of a range from `git diff`.

use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::Path;
use std::process::Command;

use crate::domain::review::diff::{Facts, FileChange, Kinds, Signals, Status, scan_line};

use super::DiffError;

fn git(directory: &Path, arguments: &[&str]) -> Result<Vec<u8>, DiffError> {
    // The repository is the one holding `directory`, even under a git hook that exports
    // `GIT_DIR` and its companions for another one.
    let output = Command::new("git")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_COMMON_DIR")
        .arg("-C")
        .arg(directory)
        .args([
            "-c",
            "core.quotepath=off",
            "diff",
            "-M",
            "--no-ext-diff",
            "--no-textconv",
            "--no-color",
        ])
        .args(arguments)
        .output()
        .map_err(|error| {
            if error.kind() == ErrorKind::NotFound {
                DiffError::Git("git is not installed or is not on the PATH".to_owned())
            } else {
                DiffError::Git(error.to_string())
            }
        })?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(DiffError::Git(
            String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        ))
    }
}

/// The files `range` (`a..b` or `a...b`) changes, each with its kind, line counts and signals.
///
/// # Errors
///
/// [`DiffError::Git`] when git is missing, the directory is not a repository or the range names
/// no commit.
pub fn facts(directory: &Path, range: &str, kinds: &Kinds) -> Result<Facts, DiffError> {
    if range.starts_with('-') {
        return Err(DiffError::Range(range.to_owned()));
    }
    let status = git(directory, &["--name-status", "-z", range, "--"])?;
    let numstat = git(directory, &["--numstat", "-z", range, "--"])?;
    let patch = git(
        directory,
        &["-U0", "--src-prefix=a/", "--dst-prefix=b/", range, "--"],
    )?;
    let counts = parse_numstat(&String::from_utf8_lossy(&numstat));
    let mut signals = parse_patch(&String::from_utf8_lossy(&patch));
    let mut files = Vec::new();
    let text = String::from_utf8_lossy(&status);
    let mut tokens = text.split('\0').filter(|token| !token.is_empty());
    while let Some(code) = tokens.next() {
        let first = tokens.next().unwrap_or_default();
        let (path, old_path) = if code.starts_with('R') || code.starts_with('C') {
            (tokens.next().unwrap_or_default(), Some(first.to_owned()))
        } else {
            (first, None)
        };
        let (added, removed) = counts.get(path).copied().unwrap_or((0, 0));
        files.push(FileChange {
            path: path.to_owned(),
            old_path,
            status: match code.chars().next() {
                Some('A') => Status::Added,
                Some('D') => Status::Removed,
                Some('R' | 'C') => Status::Renamed,
                _ => Status::Modified,
            },
            kind: kinds.classify(path),
            added,
            removed,
            signals: signals.remove(path).unwrap_or_default(),
        });
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(Facts { files })
}

fn parse_numstat(text: &str) -> HashMap<String, (u64, u64)> {
    let mut counts = HashMap::new();
    // A rename is `added\tremoved\t`, then the old and the new path as tokens of their own.
    let mut raw = text.split('\0');
    while let Some(entry) = raw.next() {
        let mut parts = entry.splitn(3, '\t');
        let (Some(added), Some(removed), Some(path)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let path = if path.is_empty() {
            let _old = raw.next();
            raw.next().unwrap_or_default()
        } else {
            path
        };
        let number = |text: &str| text.parse().unwrap_or(0);
        counts.insert(path.to_owned(), (number(added), number(removed)));
    }
    counts
}

fn unquote(path: &str) -> &str {
    let path = path.trim_end_matches('\t');
    path.strip_prefix('"')
        .and_then(|inner| inner.strip_suffix('"'))
        .unwrap_or(path)
}

fn parse_patch(text: &str) -> HashMap<String, Signals> {
    let mut by_path: HashMap<String, Signals> = HashMap::new();
    let mut current: Option<String> = None;
    let mut before: Option<String> = None;
    let mut in_hunk = false;
    for line in text.lines() {
        if line.starts_with("diff --git ") {
            current = None;
            before = None;
            in_hunk = false;
        } else if !in_hunk {
            if let Some(path) = line.strip_prefix("--- a/") {
                before = Some(unquote(path).to_owned());
            } else if let Some(path) = line.strip_prefix("+++ b/") {
                current = Some(unquote(path).to_owned());
            } else if let Some(path) = line.strip_prefix("rename to ") {
                current = Some(unquote(path).to_owned());
            } else if line.starts_with("@@") {
                in_hunk = true;
                if current.is_none() {
                    current.clone_from(&before);
                }
            }
            continue;
        }
        if let Some(path) = &current {
            let entry = by_path.entry(path.clone()).or_default();
            if let Some(content) = line.strip_prefix('+') {
                scan_line(entry, path, true, content);
            } else if let Some(content) = line.strip_prefix('-') {
                scan_line(entry, path, false, content);
            }
        }
    }
    by_path
}
