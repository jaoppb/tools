//! `tools architecture check`: the structural Rust rules of `[architecture]` in `tools.toml`.
//!
//! Exits with 0 when the code is clean, 1 when it breaks a rule (every violation is listed as
//! `file:line [rule] message`) and 2 when `tools.toml` has no `[architecture]` table or a file
//! cannot be read or parsed.

pub mod cli;

use tools_core::adapters::architecture::check;
use tools_core::config::load_or_find;

use crate::Exit;
use crate::cli::config_root;
use cli::Arguments;

/// What to say when `tools.toml` has no `[architecture]` table.
const NO_ARCHITECTURE: &str = "tools.toml has no [architecture] table: declare the layers and limits to check, for example\n\n[architecture]\nmax_file_lines = 250";

/// Runs `tools architecture check`.
///
/// # Errors
///
/// Returns an [`Exit`] with code 2 when the settings or a source file cannot be read.
pub fn run(arguments: &Arguments) -> Result<Exit, Exit> {
    let settings = load_or_find(arguments.config())
        .map_err(Exit::failed)?
        .architecture()
        .map_err(Exit::failed)?
        .ok_or_else(|| Exit::failed(NO_ARCHITECTURE))?;
    let root = config_root(arguments.config());
    let report = check(&root, &settings).map_err(Exit::failed)?;
    if report.is_clean() {
        return Ok(Exit::new("architecture: no violations", 0));
    }
    Ok(Exit::new(
        format!("{report}architecture: {} violation(s)", report.len()),
        1,
    ))
}
