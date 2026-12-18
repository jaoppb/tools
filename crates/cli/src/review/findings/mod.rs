//! `tools review findings parse`.

pub mod cli;

use std::io::{Read, Write};
use std::path::Path;

use tools_core::adapters::review::findings::parse_json;
use tools_core::domain::review::findings::{Verdict, parse_output};

use crate::Exit;
use cli::Arguments;

/// Reads reviewer output from `input`, or from standard input.
///
/// # Errors
///
/// An [`Exit`] with code 2 when it cannot be read.
pub fn read_input(input: Option<&Path>) -> Result<String, Exit> {
    let mut text = String::new();
    match input {
        Some(path) => {
            text = std::fs::read_to_string(path)
                .map_err(|error| Exit::failed(format!("{}: {error}", path.display())))?;
        }
        None => {
            std::io::stdin()
                .lock()
                .read_to_string(&mut text)
                .map_err(Exit::failed)?;
        }
    }
    Ok(text)
}

/// Runs a `tools review findings` verb, writing standard output to `out`.
///
/// # Errors
///
/// Returns an [`Exit`] with code 2 when the output is malformed or unreadable.
pub fn run_to(arguments: &Arguments, out: &mut dyn Write) -> Result<Exit, Exit> {
    let Arguments::Parse {
        lens,
        round,
        input,
        json,
    } = arguments;
    let text = read_input(input.as_deref())?;
    let parsed = parse_output(&text).map_err(|errors| {
        let lines: Vec<String> = errors.iter().map(ToString::to_string).collect();
        Exit::failed(format!(
            "{} problem(s) in the {lens} output:\n{}",
            lines.len(),
            lines.join("\n")
        ))
    })?;
    let code = u8::from(parsed.verdict == Verdict::Reject);
    if *json {
        let text = parse_json(lens, *round, &parsed).map_err(Exit::failed)?;
        writeln!(out, "{text}").map_err(Exit::failed)?;
        return Ok(Exit::new("", code));
    }
    Ok(Exit::new(
        format!(
            "{lens} round {round}: {} finding(s), verdict {}",
            parsed.findings.len(),
            parsed.verdict.as_str()
        ),
        code,
    ))
}
