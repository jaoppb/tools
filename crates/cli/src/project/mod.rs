//! `tools project cards|settings check|sync`.
//!
//! `cards check` prints the planned Status moves and the frozen cards and exits with 1 when there
//! are any; `cards sync` writes the moves. `settings check` prints the drift of the Project
//! settings against `[github.project]` and exits with 1 on drift; `settings sync` writes the
//! title, links, fields, options and missing views and exits with 1 while a manual step (a view
//! difference, a workflow, a field's kind) or an undeclared item at `error` remains.

pub mod cli;

use tools_core::adapters::github::{GhProject, GhProjectSettings};
use tools_core::application::{Mode, Outcome, SettingsError, SettingsSync, Sync};
use tools_core::workflow::Decision;

use crate::Exit;
use cli::{Arguments, Part};

/// Runs `tools project cards|settings check|sync`.
///
/// # Errors
///
/// Returns an [`Exit`] with code 2 when the run cannot complete. A `check` that finds something
/// to do is an [`Exit`] with code 1.
pub fn run(arguments: &Arguments) -> Result<Exit, Exit> {
    match arguments.part() {
        Part::Cards => cards(arguments),
        Part::Settings => settings(arguments),
    }
}

fn cards(arguments: &Arguments) -> Result<Exit, Exit> {
    let (target, workflow) = arguments.resolve().map_err(Exit::failed)?;
    let project = GhProject::with_statuses(target, workflow.statuses().clone());
    let mut sync = Sync::new(project, workflow);
    let outcome = sync.run(arguments.mode()).map_err(Exit::failed)?;
    if let Some(selector) = arguments.explain() {
        return explain(&outcome, selector);
    }
    let pending = arguments.mode() == Mode::Preview && outcome.pending();
    Ok(Exit::new(outcome.to_string(), u8::from(pending)))
}

fn settings(arguments: &Arguments) -> Result<Exit, Exit> {
    let (target, spec, repos) = arguments.resolve_settings().map_err(Exit::failed)?;
    let sync = SettingsSync::new(GhProjectSettings::new(target), spec, repos);
    match sync.run(arguments.settings_mode()) {
        Ok(outcome) => Ok(Exit::new(outcome.to_string(), 0)),
        Err(SettingsError::Drift(outcome)) => Err(Exit::new(outcome.to_string(), 1)),
        Err(error) => Err(Exit::failed(error)),
    }
}

/// The trace of the card `selector` names. Exit 0: it is a view, not a verdict.
fn explain(outcome: &Outcome, selector: &str) -> Result<Exit, Exit> {
    let matching: Vec<&Decision> = outcome
        .evaluation()
        .iter()
        .filter(|decision| crate::cli::selects(selector, decision.number()))
        .collect();
    match matching.as_slice() {
        [decision] => Ok(Exit::new(decision.explain().to_string(), 0)),
        [] => Err(Exit::failed(format!(
            "{selector} is not a card of the Project"
        ))),
        _ => Err(Exit::failed(format!(
            "{selector} is ambiguous: name it as repo#number"
        ))),
    }
}
