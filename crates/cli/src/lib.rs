//! The `tools` command line: `tools <noun> <verb>` over the issue, repository and project
//! workflows.
//!
//! Each noun is a cargo feature (`issues`, `repo`, `project`, `changelog`, `actions`, `release`, `design`,
//! `architecture`, `review`,
//! `agents`, all on by default), so a
//! build can carry only the groups it needs; `config`, which only rewrites `tools.toml`, is always
//! built. Read-only verbs are always `check`; verbs that write are `sync` and `migrate`.

#[cfg(feature = "actions")]
pub mod actions;
#[cfg(feature = "agents")]
pub mod agents;
#[cfg(feature = "architecture")]
pub mod architecture;
#[cfg(feature = "changelog")]
pub mod changelog;
pub mod cli;
pub mod config;
#[cfg(feature = "design")]
pub mod design;
mod exit;
#[cfg(feature = "issues")]
pub mod issues;
#[cfg(feature = "project")]
pub mod project;
#[cfg(feature = "release")]
pub mod release;
#[cfg(feature = "repo")]
pub mod repo;
#[cfg(feature = "review")]
pub mod review;

pub use exit::Exit;

use cli::Invocation;

/// Runs a parsed command line.
///
/// # Errors
///
/// Returns the [`Exit`] (text and code) of a run that stops early; a finished run is an
/// [`Exit`] too, with the code its verb defines.
pub fn run(invocation: Invocation) -> Result<Exit, Exit> {
    match invocation {
        Invocation::Config(arguments) => config::run(&arguments),
        #[cfg(feature = "actions")]
        Invocation::Actions(arguments) => actions::run(&arguments),
        #[cfg(feature = "agents")]
        Invocation::Agents(arguments) => agents::run(&arguments),
        #[cfg(feature = "architecture")]
        Invocation::Architecture(arguments) => architecture::run(&arguments),
        #[cfg(feature = "changelog")]
        Invocation::Changelog(arguments) => changelog::run(&arguments),
        #[cfg(feature = "design")]
        Invocation::Design(arguments) => design::run(&arguments),
        #[cfg(feature = "issues")]
        Invocation::Issues(arguments) => issues::run(&arguments),
        #[cfg(feature = "repo")]
        Invocation::Repo(arguments) => repo::run(&arguments),
        #[cfg(feature = "project")]
        Invocation::Project(arguments) => project::run(&arguments),
        #[cfg(feature = "release")]
        Invocation::Release(arguments) => release::run(&arguments),
        #[cfg(feature = "review")]
        Invocation::Review(arguments) => review::run(&arguments),
    }
}
