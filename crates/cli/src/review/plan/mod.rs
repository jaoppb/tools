//! `tools review plan snapshot|diff`.

pub mod cli;

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use tools_core::adapters::review::plan::{
    diff_json, extract, snapshot_from_json, snapshot_to_json,
};
use tools_core::domain::review::plan::{PlanDiff, PlanSnapshot};

use crate::Exit;
use cli::Arguments;

/// Runs a `tools review plan` verb, writing standard output to `out`.
///
/// # Errors
///
/// Returns an [`Exit`] with code 2 when an input is unreadable or not a plan.
pub fn run_to(arguments: &Arguments, out: &mut dyn Write) -> Result<Exit, Exit> {
    match arguments {
        Arguments::Snapshot {
            inputs,
            id,
            out: target,
        } => snapshot(inputs, id.as_deref(), target.as_deref(), out),
        Arguments::Diff { old, new, json } => diff(old, new, *json, out),
    }
}

fn snapshot(
    inputs: &[PathBuf],
    id: Option<&str>,
    target: Option<&Path>,
    out: &mut dyn Write,
) -> Result<Exit, Exit> {
    let mut issues = Vec::new();
    for input in inputs {
        let (name, text) = read(input)?;
        let id = issue_id(input, id, inputs.len())?;
        let issue =
            extract(&id, &text).map_err(|error| Exit::failed(format!("{name}: {error}")))?;
        if issues
            .iter()
            .any(|seen: &tools_core::domain::review::plan::PlanIssue| seen.id == id)
        {
            return Err(Exit::failed(format!("duplicate issue id `{id}`")));
        }
        issues.push(issue);
    }
    let json = snapshot_to_json(&PlanSnapshot::new(issues)).map_err(Exit::failed)?;
    match target {
        Some(path) => std::fs::write(path, format!("{json}\n"))
            .map_err(|error| Exit::failed(format!("{}: {error}", path.display())))?,
        None => writeln!(out, "{json}").map_err(Exit::failed)?,
    }
    Ok(Exit::new(
        format!("snapshot of {} issue(s)", inputs.len()),
        0,
    ))
}

fn issue_id(input: &Path, id: Option<&str>, count: usize) -> Result<String, Exit> {
    let numeric = |text: &str| !text.is_empty() && text.chars().all(|c| c.is_ascii_digit());
    let stem = input.file_stem().and_then(|stem| stem.to_str());
    let chosen = match (id, stem) {
        (Some(id), _) if count == 1 => id.trim_start_matches('#'),
        (Some(_), _) => {
            return Err(Exit::failed("--id names one issue; pass one file"));
        }
        (None, Some(stem)) if input != Path::new("-") => stem,
        _ => "",
    };
    if numeric(chosen) {
        Ok(chosen.to_owned())
    } else {
        Err(Exit::failed(format!(
            "{}: the issue id must be a number (name the file <issue>.md or pass --id)",
            input.display()
        )))
    }
}

fn read(path: &Path) -> Result<(String, String), Exit> {
    let mut text = String::new();
    if path == Path::new("-") {
        std::io::stdin()
            .lock()
            .read_to_string(&mut text)
            .map_err(Exit::failed)?;
        return Ok(("standard input".to_owned(), text));
    }
    let text = std::fs::read_to_string(path)
        .map_err(|error| Exit::failed(format!("{}: {error}", path.display())))?;
    Ok((path.display().to_string(), text))
}

fn load(path: &Path) -> Result<PlanSnapshot, Exit> {
    let (name, text) = read(path)?;
    snapshot_from_json(&text).map_err(|error| Exit::failed(format!("{name}: {error}")))
}

fn diff(old: &Path, new: &Path, json: bool, out: &mut dyn Write) -> Result<Exit, Exit> {
    let diff = PlanDiff::between(&load(old)?, &load(new)?);
    let code = u8::from(diff.is_changed());
    if json {
        let text = diff_json(&diff).map_err(Exit::failed)?;
        writeln!(out, "{text}").map_err(Exit::failed)?;
        return Ok(Exit::new("", code));
    }
    let report = if diff.is_changed() {
        diff.to_string()
    } else {
        "plan: no semantic change".to_owned()
    };
    Ok(Exit::new(report, code))
}
