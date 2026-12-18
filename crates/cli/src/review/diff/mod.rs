//! `tools review diff classify`.

pub mod cli;

use std::io::Write;
use std::path::Path;

use tools_core::adapters::review::diff::{Request, classify, read_ledger, report_json};
use tools_core::config::{ConfigError, load_or_find};
use tools_core::domain::review::diff::{Kinds, Overrides, Rules};

use crate::Exit;
use cli::Arguments;

/// Runs a `tools review diff` verb, writing standard output to `out`.
///
/// # Errors
///
/// Returns an [`Exit`] with code 2 for a bad range, a missing repository, an invalid rule or an
/// unreadable ledger.
pub fn run_to(arguments: &Arguments, out: &mut dyn Write) -> Result<Exit, Exit> {
    let Arguments::Classify {
        range,
        prev,
        ledger,
        json,
        directory,
        config,
    } = arguments;
    let overrides = load_overrides(config.as_deref())?;
    let rules = Rules::builtin().with(&overrides).map_err(Exit::failed)?;
    let kinds = Kinds::new(overrides.kinds);
    let ledger = ledger
        .as_deref()
        .map(|path| {
            let text = std::fs::read_to_string(path)
                .map_err(|error| Exit::failed(format!("{}: {error}", path.display())))?;
            read_ledger(&text).map_err(|error| Exit::failed(format!("{}: {error}", path.display())))
        })
        .transpose()?;
    let prev = prev.clone().or_else(|| {
        ledger
            .as_ref()
            .and_then(|ledger| ledger.prev_round_sha.clone())
    });
    let prev_lenses = ledger
        .as_ref()
        .and_then(|ledger| ledger.active_lenses.clone());
    let report = classify(&Request {
        directory: directory.as_deref().unwrap_or_else(|| Path::new(".")),
        range,
        prev: prev.as_deref(),
        prev_lenses: prev_lenses.as_deref(),
        rules: &rules,
        kinds: &kinds,
    })
    .map_err(Exit::failed)?;
    if *json {
        let text = report_json(&report).map_err(Exit::failed)?;
        writeln!(out, "{text}").map_err(Exit::failed)?;
        return Ok(Exit::new("", 0));
    }
    Ok(Exit::new(report.to_string().trim_end(), 0))
}

/// `[review]` of the configuration file; none when the repository has no `tools.toml`.
fn load_overrides(config: Option<&Path>) -> Result<Overrides, Exit> {
    match load_or_find(config) {
        Ok(loaded) => Ok(loaded.review().unwrap_or_default()),
        Err(ConfigError::NotFound) if config.is_none() => Ok(Overrides::default()),
        Err(error) => Err(Exit::failed(error)),
    }
}
