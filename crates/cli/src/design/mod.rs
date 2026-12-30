//! `tools design`: the design token file, the documents and surfaces that describe it, and the
//! lint rule catalogue, configured by `[design]` in `tools.toml`.
//!
//! - `check` exits with 0 when no finding is an error, 1 when one is, and 2 when the run cannot
//!   complete. `--format json|sarif` writes the report to standard output.
//! - `rules --format json` writes the rule catalogue to standard output, so a lint adapter can
//!   check in a copy (`[design.adapters].rules_copies` keeps that copy current).
//! - `migrate` converts a legacy `design.json` into the token file, once.
//! - `generate` writes platform theme files from the token file.

pub mod cli;

use std::io::Write;
use std::path::Path;

use tools_core::adapters::design::{self as adapter, report};
use tools_core::config::load_or_find;
use tools_core::domain::design::Design;

use crate::Exit;
use crate::cli::config_root;
use cli::{Arguments, Format};

const NO_DESIGN: &str = "tools.toml has no [design] table: declare the token file and themes, for example\n\n[design]\ntokens = \"design/tokens.json\"\nthemes = [\"Dark\", \"Light\"]";

/// Runs a `tools design` verb; machine-readable output goes to standard output.
///
/// # Errors
///
/// Returns an [`Exit`] with code 2 when the run cannot complete.
pub fn run(arguments: &Arguments) -> Result<Exit, Exit> {
    run_to(arguments, &mut std::io::stdout().lock())
}

/// Runs a `tools design` verb, writing machine-readable output to `out`.
///
/// # Errors
///
/// As [`run`].
pub fn run_to(arguments: &Arguments, out: &mut dyn Write) -> Result<Exit, Exit> {
    let config = arguments.config();
    let root = config_root(config);
    match arguments {
        Arguments::Check { format, .. } => check(&root, &load(config)?, *format, out),
        Arguments::Rules { .. } => {
            let design = load(config)?;
            let json = adapter::rules_json(&root, &design);
            write(out, &json)?;
            Ok(Exit::new("rule catalogue written", 0))
        }
        Arguments::Migrate {
            legacy,
            out: target,
            force,
            ..
        } => migrate(config, &root, legacy, target.as_deref(), *force),
        Arguments::Generate { platform, .. } => {
            generate(&root, &load(config)?, platform.as_deref())
        }
    }
}

fn load(config: Option<&Path>) -> Result<Design, Exit> {
    let loaded = load_or_find(config).map_err(Exit::failed)?;
    loaded
        .design()
        .map_err(Exit::failed)?
        .ok_or_else(|| Exit::failed(NO_DESIGN))
}

fn write(out: &mut dyn Write, text: &str) -> Result<(), Exit> {
    out.write_all(text.as_bytes())
        .map_err(|error| Exit::failed(format!("cannot write the report: {error}")))
}

fn check(root: &Path, design: &Design, format: Format, out: &mut dyn Write) -> Result<Exit, Exit> {
    let checked = match adapter::check(root, design) {
        Ok(checked) => checked,
        Err(error) => {
            if !error.findings.is_empty() {
                match format {
                    Format::Text => {
                        let rendered = report::render(&error.findings, report::Format::Text);
                        return Err(Exit::failed(format!(
                            "{}\n{}",
                            rendered.trim_end(),
                            error.message
                        )));
                    }
                    Format::Json | Format::Sarif => {
                        let kind = if format == Format::Json {
                            report::Format::Json
                        } else {
                            report::Format::Sarif
                        };
                        write(out, &report::render(&error.findings, kind))?;
                    }
                }
            }
            return Err(Exit::failed(error.message));
        }
    };
    let errors = report::errors(&checked.findings);
    let code = u8::from(errors > 0);
    let summary = format!(
        "{errors} error(s), {} warning(s)",
        checked.findings.len() - errors
    );
    match format {
        Format::Text => Ok(Exit::new(
            report::render(&checked.findings, report::Format::Text),
            code,
        )),
        Format::Json | Format::Sarif => {
            let kind = if format == Format::Json {
                report::Format::Json
            } else {
                report::Format::Sarif
            };
            write(out, &report::render(&checked.findings, kind))?;
            Ok(Exit::new(summary, code))
        }
    }
}

fn migrate(
    config: Option<&Path>,
    root: &Path,
    legacy: &Path,
    target: Option<&Path>,
    force: bool,
) -> Result<Exit, Exit> {
    let text = std::fs::read_to_string(legacy)
        .map_err(|error| Exit::failed(format!("cannot read {}: {error}", legacy.display())))?;
    let destination = match target {
        Some(path) => path.to_path_buf(),
        None => root.join(load(config)?.tokens),
    };
    if destination.exists() && !force {
        return Err(Exit::failed(format!(
            "{} exists; pass --force to overwrite it",
            destination.display()
        )));
    }
    let migrated = adapter::migrate::migrate(&text).map_err(Exit::failed)?;
    if let Some(parent) = destination
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        std::fs::create_dir_all(parent).map_err(|error| {
            Exit::failed(format!("cannot create {}: {error}", parent.display()))
        })?;
    }
    std::fs::write(&destination, &migrated.tokens).map_err(|error| {
        Exit::failed(format!("cannot write {}: {error}", destination.display()))
    })?;
    let mut report = format!("wrote {}", destination.display());
    for warning in &migrated.warnings {
        report.push_str(&format!("\nwarning: {warning}"));
    }
    report.push_str(&format!(
        "\nadd to tools.toml, then run `tools design check`:\n\n{}",
        migrated.snippet
    ));
    Ok(Exit::new(report, 0))
}

fn generate(root: &Path, design: &Design, platform: Option<&str>) -> Result<Exit, Exit> {
    if let Some(name) = platform
        && name.trim().is_empty()
    {
        return Err(Exit::failed("`--platform` must not be empty"));
    }
    let written = adapter::generate::generate(root, design, platform).map_err(Exit::failed)?;
    let mut report = String::new();
    for path in &written {
        if !report.is_empty() {
            report.push('\n');
        }
        report.push_str(&format!("wrote {path}"));
    }
    Ok(Exit::new(report, 0))
}
