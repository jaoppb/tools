//! `tools review ledger init|add|dispose|brief|verdict|shift`.

pub mod cli;

use std::io::{Read, Write};
use std::path::Path;

use tools_core::adapters::review::findings::ids;
use tools_core::adapters::review::ledger::{
    added_json, brief_json, load, save, shifted_json, summary, verdict_json,
};
use tools_core::domain::review::findings::{Disposition, parse_output};
use tools_core::domain::review::ledger::Ledger;
use tools_core::domain::review::shift::parse_diff;

use super::findings::read_input;
use crate::Exit;
use cli::Arguments;

fn json_line(
    out: &mut dyn Write,
    text: Result<String, tools_core::adapters::review::ledger::JsonError>,
) -> Result<(), Exit> {
    writeln!(out, "{}", text.map_err(Exit::failed)?).map_err(Exit::failed)
}

fn done(text: String, json: bool) -> Exit {
    Exit::new(if json { String::new() } else { text }, 0)
}

/// Runs a `tools review ledger` verb, writing standard output to `out`.
///
/// # Errors
///
/// Returns an [`Exit`] with code 2 when the ledger or the input is unusable or a move is refused.
pub fn run_to(arguments: &Arguments, out: &mut dyn Write) -> Result<Exit, Exit> {
    match arguments {
        Arguments::Init {
            ledger,
            base,
            lenses,
            max_rounds,
            force,
        } => {
            if ledger.exists() && !force {
                return Err(Exit::failed(format!(
                    "{}: already exists (pass --force to overwrite)",
                    ledger.display()
                )));
            }
            if *max_rounds == 0 {
                return Err(Exit::failed("--max-rounds must be 1 or more"));
            }
            save(ledger, &Ledger::new(base, lenses.clone(), *max_rounds)).map_err(Exit::failed)?;
            Ok(Exit::new(format!("ledger {} created", ledger.display()), 0))
        }
        Arguments::Add {
            ledger: path,
            lens,
            round,
            sha,
            input,
            json,
        } => {
            let mut ledger = load(path).map_err(Exit::failed)?;
            let text = read_input(input.as_deref())?;
            let parsed = parse_output(&text).map_err(|errors| {
                let lines: Vec<String> = errors.iter().map(ToString::to_string).collect();
                Exit::failed(format!(
                    "{} problem(s) in the {lens} output, nothing recorded:\n{}",
                    lines.len(),
                    lines.join("\n")
                ))
            })?;
            let found = ids(&parsed);
            let added = ledger
                .add(lens, *round, sha.as_deref(), parsed, found)
                .map_err(Exit::failed)?;
            save(path, &ledger).map_err(Exit::failed)?;
            if *json {
                json_line(out, added_json(lens, *round, &added))?;
            }
            Ok(done(
                format!(
                    "{lens} round {round}: {} added, {} recurred, {} fixed",
                    added.added.len(),
                    added.recurred.len(),
                    added.fixed.len()
                ),
                *json,
            ))
        }
        Arguments::Dispose {
            ledger: path,
            id,
            lens,
            to,
            reason,
        } => {
            let mut ledger = load(path).map_err(Exit::failed)?;
            let to = Disposition::parse(to)
                .ok_or_else(|| Exit::failed(format!("unknown disposition `{to}`")))?;
            let finding = ledger
                .dispose(id, lens.as_deref(), to, reason.as_deref())
                .map_err(Exit::failed)?
                .clone();
            save(path, &ledger).map_err(Exit::failed)?;
            Ok(Exit::new(summary(&finding), 0))
        }
        Arguments::Brief {
            ledger: path,
            lens,
            json,
        } => {
            let ledger = load(path).map_err(Exit::failed)?;
            let brief = ledger.brief(lens);
            if *json {
                json_line(out, brief_json(&brief))?;
                return Ok(Exit::new("", 0));
            }
            let mut lines = vec![format!("{lens}: round {}", brief.round)];
            for f in &brief.open {
                lines.push(format!(
                    "open {} {} {}:{} {} | fix: {}",
                    f.id,
                    f.severity.as_str(),
                    f.file,
                    f.line,
                    f.issue,
                    f.fix
                ));
            }
            lines.extend(
                brief
                    .settled
                    .iter()
                    .map(|f| format!("settled {}", summary(f))),
            );
            Ok(Exit::new(lines.join("\n"), 0))
        }
        Arguments::Verdict { ledger: path, json } => {
            let ledger = load(path).map_err(Exit::failed)?;
            let verdict = ledger.verdict();
            let code = u8::from(!verdict.approve);
            if *json {
                json_line(out, verdict_json(&verdict))?;
                return Ok(Exit::new("", code));
            }
            let blocking: Vec<String> = verdict
                .blocking
                .iter()
                .map(|(lens, ids)| format!("{lens}: {}", ids.join(", ")))
                .collect();
            let limit = if verdict.max_rounds_reached {
                " (max rounds reached)"
            } else {
                ""
            };
            let text = if verdict.approve {
                format!("approve, round {}{limit}", verdict.round)
            } else {
                format!(
                    "reject, round {}{limit}; blocking {}",
                    verdict.round,
                    blocking.join("; ")
                )
            };
            Ok(Exit::new(text, code))
        }
        Arguments::Shift {
            ledger: path,
            diff,
            sha,
            lenses,
            json,
        } => {
            let mut ledger = load(path).map_err(Exit::failed)?;
            let shifted = match diff {
                Some(source) => {
                    let text = read_diff(source)?;
                    let changes = parse_diff(&text).map_err(Exit::failed)?;
                    ledger.shift(&changes)
                }
                None => tools_core::domain::review::ledger::Shifted::default(),
            };
            if let Some(sha) = sha {
                ledger.prev_round_sha = Some(sha.clone());
            }
            if let Some(lenses) = lenses {
                let mut unique: Vec<String> = Vec::new();
                for lens in lenses {
                    if !unique.contains(lens) {
                        unique.push(lens.clone());
                    }
                }
                ledger.active_lenses = unique;
            }
            save(path, &ledger).map_err(Exit::failed)?;
            if *json {
                json_line(out, shifted_json(&shifted, &ledger))?;
            }
            Ok(done(
                format!(
                    "{} line(s) moved, {} marked changed",
                    shifted.moved, shifted.changed
                ),
                *json,
            ))
        }
    }
}

fn read_diff(source: &Path) -> Result<String, Exit> {
    if source == Path::new("-") {
        let mut text = String::new();
        std::io::stdin()
            .lock()
            .read_to_string(&mut text)
            .map_err(Exit::failed)?;
        return Ok(text);
    }
    std::fs::read_to_string(source)
        .map_err(|error| Exit::failed(format!("{}: {error}", source.display())))
}
