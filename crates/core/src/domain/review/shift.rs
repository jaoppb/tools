//! Re-mapping line numbers across a delta: a unified diff (`git diff`, any context size) is
//! parsed into per-file change blocks, and a line is moved by the blocks above it.

use std::fmt;

/// A run of removed and added lines: `old_len` lines from `old_start` became `new_len`.
///
/// For a pure insertion `old_len` is 0 and `old_start` is the first old line that moves down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Block {
    /// First old line of the block.
    pub old_start: u32,
    /// Old lines removed.
    pub old_len: u32,
    /// Lines added.
    pub new_len: u32,
}

/// What a delta did to one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileChange {
    /// The path before the delta.
    pub old: String,
    /// The path after it; `None` for a deleted file.
    pub new: Option<String>,
    /// The change blocks, in order.
    pub blocks: Vec<Block>,
}

/// Where a line went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mapped {
    /// The line is untouched, now at this number.
    Moved(u32),
    /// The line was rewritten or removed.
    Changed,
}

impl FileChange {
    /// Where `line` of the old file is after the delta.
    #[must_use]
    pub fn map(&self, line: u32) -> Mapped {
        if self.new.is_none() {
            return Mapped::Changed;
        }
        let mut shift: i64 = 0;
        for block in &self.blocks {
            if block.old_len > 0
                && block.old_start <= line
                && line < block.old_start + block.old_len
            {
                return Mapped::Changed;
            }
            if block.old_start + block.old_len <= line {
                shift += i64::from(block.new_len) - i64::from(block.old_len);
            } else {
                break;
            }
        }
        let moved = i64::from(line) + shift;
        u32::try_from(moved)
            .ok()
            .filter(|n| *n >= 1)
            .map_or(Mapped::Changed, Mapped::Moved)
    }
}

/// A unified diff that cannot be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffError {
    /// The 1-based line of the diff.
    pub line: usize,
    /// What is wrong.
    pub message: String,
}

impl fmt::Display for DiffError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "diff line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for DiffError {}

#[derive(Default)]
struct Section {
    old: Option<String>,
    new: Option<String>,
    deleted: bool,
    seen_old: bool,
    seen_new: bool,
    blocks: Vec<Block>,
}

impl Section {
    fn finish(self, out: &mut Vec<FileChange>) {
        let Some(old) = self.old else { return };
        let new = if self.deleted { None } else { self.new };
        if self.blocks.is_empty() && new.as_deref() == Some(old.as_str()) {
            return;
        }
        out.push(FileChange {
            old,
            new,
            blocks: self.blocks,
        });
    }
}

/// Reads the file changes of a unified diff. Pure text: files with no hunk (renames, deletions)
/// are reported too, an unchanged file is not.
///
/// # Errors
///
/// A [`DiffError`] for a hunk header that cannot be read or a hunk that ends early.
pub fn parse_diff(text: &str) -> Result<Vec<FileChange>, DiffError> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    let mut section: Option<Section> = None;
    let mut index = 0;
    while index < lines.len() {
        let line = lines[index];
        index += 1;
        if let Some(rest) = line.strip_prefix("diff --git ") {
            if let Some(done) = section.take() {
                done.finish(&mut out);
            }
            let (old, new) = rest
                .split_once(" b/")
                .map(|(a, b)| (a.trim_start_matches("a/").to_owned(), b.to_owned()))
                .unwrap_or_default();
            section = Some(Section {
                old: Some(old),
                new: Some(new),
                ..Section::default()
            });
        } else if let Some(path) = line.strip_prefix("rename from ") {
            section.get_or_insert_with(Section::default).old = Some(path.to_owned());
        } else if let Some(path) = line.strip_prefix("rename to ") {
            section.get_or_insert_with(Section::default).new = Some(path.to_owned());
        } else if line.starts_with("deleted file mode") {
            section.get_or_insert_with(Section::default).deleted = true;
        } else if let Some(path) = line.strip_prefix("--- ") {
            let current = section.get_or_insert_with(Section::default);
            if current.seen_old
                && let Some(done) = section.take()
            {
                done.finish(&mut out);
            }
            let current = section.get_or_insert_with(Section::default);
            current.seen_old = true;
            match header_path(path, "a/") {
                Some(path) => current.old = Some(path),
                None => current.old = current.old.take().or_else(|| Some(String::new())),
            }
        } else if let Some(path) = line.strip_prefix("+++ ") {
            let current = section.get_or_insert_with(Section::default);
            current.seen_new = true;
            match header_path(path, "b/") {
                Some(path) => current.new = Some(path),
                None => current.deleted = true,
            }
        } else if line.starts_with("@@") {
            let (old_start, old_count, _, new_count) =
                hunk_header(line).ok_or_else(|| DiffError {
                    line: index,
                    message: format!("cannot read the hunk header `{line}`"),
                })?;
            let current = section.get_or_insert_with(Section::default);
            let mut old_line = if old_count == 0 {
                old_start + 1
            } else {
                old_start
            };
            let (mut seen_old, mut seen_new) = (0, 0);
            let mut run: Option<Block> = None;
            while seen_old < old_count || seen_new < new_count {
                let Some(body) = lines.get(index) else {
                    return Err(DiffError {
                        line: index,
                        message: "the hunk ends before its line counts are reached".to_owned(),
                    });
                };
                index += 1;
                match body.chars().next() {
                    Some('-') => {
                        let block = run.get_or_insert(Block {
                            old_start: old_line,
                            old_len: 0,
                            new_len: 0,
                        });
                        block.old_len += 1;
                        old_line += 1;
                        seen_old += 1;
                    }
                    Some('+') => {
                        let block = run.get_or_insert(Block {
                            old_start: old_line,
                            old_len: 0,
                            new_len: 0,
                        });
                        block.new_len += 1;
                        seen_new += 1;
                    }
                    Some('\\') => {}
                    _ => {
                        if let Some(block) = run.take() {
                            current.blocks.push(block);
                        }
                        old_line += 1;
                        seen_old += 1;
                        seen_new += 1;
                    }
                }
            }
            if let Some(block) = run.take() {
                current.blocks.push(block);
            }
            while lines.get(index).is_some_and(|l| l.starts_with('\\')) {
                index += 1;
            }
        }
    }
    if let Some(done) = section.take() {
        done.finish(&mut out);
    }
    Ok(out)
}

fn header_path(raw: &str, prefix: &str) -> Option<String> {
    let path = raw.split('\t').next().unwrap_or(raw).trim();
    if path == "/dev/null" {
        None
    } else {
        Some(path.strip_prefix(prefix).unwrap_or(path).to_owned())
    }
}

fn hunk_header(line: &str) -> Option<(u32, u32, u32, u32)> {
    let rest = line.strip_prefix("@@ -")?;
    let (old, rest) = rest.split_once(" +")?;
    let (new, _) = rest.split_once(" @@")?;
    let pair = |text: &str| -> Option<(u32, u32)> {
        match text.split_once(',') {
            Some((start, count)) => Some((start.parse().ok()?, count.parse().ok()?)),
            None => Some((text.parse().ok()?, 1)),
        }
    };
    let (old_start, old_count) = pair(old)?;
    let (new_start, new_count) = pair(new)?;
    Some((old_start, old_count, new_start, new_count))
}
