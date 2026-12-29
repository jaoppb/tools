//! The root command line: the flags every verb shares and the dispatch to the enabled groups.

use clap::{Arg, ArgAction, Command};
use std::path::{Path, PathBuf};

use tools_core::config::find_config;

/// `--config`: the path to `tools.toml`.
pub const CONFIG: &str = "config";
/// `--owner` (alias `--org`): the GitHub owner or organization.
pub const OWNER: &str = "owner";
/// `--repo`: a repository name, repeatable.
pub const REPO: &str = "repo";

/// What `--version` prints: the version, then the commit, target and enabled cargo features.
const LONG_VERSION: &str = concat!(
    env!("CARGO_PKG_VERSION"),
    "\ncommit: ",
    env!("TOOLS_BUILD_COMMIT"),
    "\ntarget: ",
    env!("TOOLS_BUILD_TARGET"),
    "\nfeatures: ",
    env!("TOOLS_BUILD_FEATURES"),
);

/// `--project`: the GitHub Project number, on the verbs that read a Project.
pub const PROJECT: &str = "project";

/// The `--project <NUMBER>` flag shared by the issues and project verbs.
#[must_use]
pub fn project_flag() -> Arg {
    Arg::new(PROJECT)
        .long(PROJECT)
        .value_name("NUMBER")
        .help("GitHub Project number override")
}

/// The repository root: the directory holding `tools.toml`, found the way
/// [`tools_core::config::load_or_find`] finds it. That is the parent of `config` (the `--config`
/// path) when given, else of the `tools.toml` found walking up from the working directory, else
/// `.` (also for a bare `--config tools.toml`, whose parent is empty).
#[must_use]
pub fn config_root(config: Option<&Path>) -> PathBuf {
    let found = config.map(Path::to_path_buf).or_else(|| {
        std::env::current_dir()
            .ok()
            .and_then(|directory| find_config(&directory))
    });
    found
        .and_then(|path| path.parent().map(Path::to_path_buf))
        .filter(|directory| !directory.as_os_str().is_empty())
        .unwrap_or_else(|| PathBuf::from("."))
}

/// The repositories named by the global `--repo` flag.
#[must_use]
pub fn repos_of(matches: &clap::ArgMatches) -> Vec<String> {
    matches
        .get_many::<String>(REPO)
        .map(|values| values.cloned().collect())
        .unwrap_or_default()
}

/// A command line that was not run: an argument clap rejected, or `--help`.
#[derive(Debug, thiserror::Error)]
#[error(transparent)]
pub struct UsageError(#[from] clap::Error);

impl UsageError {
    /// The exit code clap gives it: 0 for `--help` and 2 for a rejected argument.
    #[must_use]
    pub fn exit_code(&self) -> u8 {
        u8::try_from(self.0.exit_code()).unwrap_or(2)
    }
}

/// A parsed command line: the group and verb it names, with their arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Invocation {
    /// `tools config check|migrate`.
    Config(crate::config::cli::Arguments),
    /// `tools actions check`.
    #[cfg(feature = "actions")]
    Actions(crate::actions::cli::Arguments),
    /// `tools architecture check`.
    #[cfg(feature = "architecture")]
    Architecture(crate::architecture::cli::Arguments),
    /// `tools changelog check`.
    #[cfg(feature = "changelog")]
    Changelog(crate::changelog::cli::Arguments),
    /// `tools design check|rules|migrate`.
    #[cfg(feature = "design")]
    Design(crate::design::cli::Arguments),
    /// `tools issues check|migrate`.
    #[cfg(feature = "issues")]
    Issues(crate::issues::cli::Arguments),
    /// `tools repo [settings|labels|milestones|rulesets] check|sync`.
    #[cfg(feature = "repo")]
    Repo(crate::repo::cli::Arguments),
    /// `tools project create` and `tools project cards|settings check|sync`.
    #[cfg(feature = "project")]
    Project(crate::project::cli::Arguments),
    /// `tools release check`.
    #[cfg(feature = "release")]
    Release(crate::release::cli::Arguments),
    /// `tools review plan snapshot|diff`.
    #[cfg(feature = "review")]
    Review(crate::review::cli::Arguments),
    /// `tools agents report|go|hold|status|spawn`.
    #[cfg(feature = "agents")]
    Agents(crate::agents::cli::Arguments),
}

/// The whole command tree: the shared flags and one subcommand per enabled group.
#[must_use]
pub fn command() -> Command {
    let root = Command::new("tools")
        .about("Issue workflow, repository and project automation")
        .version(env!("CARGO_PKG_VERSION"))
        .long_version(LONG_VERSION)
        .subcommand_required(true)
        .arg_required_else_help(true)
        .arg(
            Arg::new(CONFIG)
                .long(CONFIG)
                .global(true)
                .value_name("FILE")
                .help("Path to tools.toml configuration file"),
        )
        .arg(
            Arg::new(OWNER)
                .long(OWNER)
                .visible_alias("org")
                .global(true)
                .value_name("OWNER")
                .help("GitHub repository owner or organization override"),
        )
        .arg(
            Arg::new(REPO)
                .long(REPO)
                .global(true)
                .value_name("REPO")
                .action(ArgAction::Append)
                .help("GitHub repository name override"),
        );
    let root = root.subcommand(crate::config::cli::command());
    #[cfg(feature = "actions")]
    let root = root.subcommand(crate::actions::cli::command());
    #[cfg(feature = "agents")]
    let root = root.subcommand(crate::agents::cli::command());
    #[cfg(feature = "architecture")]
    let root = root.subcommand(crate::architecture::cli::command());
    #[cfg(feature = "changelog")]
    let root = root.subcommand(crate::changelog::cli::command());
    #[cfg(feature = "design")]
    let root = root.subcommand(crate::design::cli::command());
    #[cfg(feature = "issues")]
    let root = root.subcommand(crate::issues::cli::command());
    #[cfg(feature = "repo")]
    let root = root.subcommand(crate::repo::cli::command());
    #[cfg(feature = "project")]
    let root = root.subcommand(crate::project::cli::command());
    #[cfg(feature = "release")]
    let root = root.subcommand(crate::release::cli::command());
    #[cfg(feature = "review")]
    let root = root.subcommand(crate::review::cli::command());
    root
}

/// Reads the whole command line, program name first.
///
/// # Errors
///
/// Returns [`UsageError`] for an argument the tool does not know, and for `--help`, which asks
/// for the usage and is not a failure.
pub fn parse(arguments: impl IntoIterator<Item = String>) -> Result<Invocation, UsageError> {
    let matches = command().try_get_matches_from(arguments)?;
    match matches.subcommand() {
        Some(("config", group)) => group.subcommand().map_or_else(
            || Err(missing_verb()),
            |(verb, verb_matches)| {
                Ok(Invocation::Config(
                    crate::config::cli::Arguments::from_matches(verb, verb_matches),
                ))
            },
        ),
        #[cfg(feature = "actions")]
        Some(("actions", group)) => group.subcommand().map_or_else(
            || Err(missing_verb()),
            |(verb, verb_matches)| {
                Ok(Invocation::Actions(
                    crate::actions::cli::Arguments::from_matches(verb, verb_matches),
                ))
            },
        ),
        #[cfg(feature = "architecture")]
        Some(("architecture", group)) => group.subcommand().map_or_else(
            || Err(missing_verb()),
            |(verb, verb_matches)| {
                Ok(Invocation::Architecture(
                    crate::architecture::cli::Arguments::from_matches(verb, verb_matches),
                ))
            },
        ),
        #[cfg(feature = "changelog")]
        Some(("changelog", group)) => group.subcommand().map_or_else(
            || Err(missing_verb()),
            |(verb, verb_matches)| {
                Ok(Invocation::Changelog(
                    crate::changelog::cli::Arguments::from_matches(verb, verb_matches),
                ))
            },
        ),
        #[cfg(feature = "design")]
        Some(("design", group)) => group.subcommand().map_or_else(
            || Err(missing_verb()),
            |(verb, verb_matches)| {
                Ok(Invocation::Design(
                    crate::design::cli::Arguments::from_matches(verb, verb_matches),
                ))
            },
        ),
        #[cfg(feature = "issues")]
        Some(("issues", group)) => group.subcommand().map_or_else(
            || Err(missing_verb()),
            |(verb, verb_matches)| {
                Ok(Invocation::Issues(
                    crate::issues::cli::Arguments::from_matches(verb, verb_matches),
                ))
            },
        ),
        #[cfg(feature = "repo")]
        Some(("repo", group)) => crate::repo::cli::parse(group).map(Invocation::Repo),
        #[cfg(feature = "project")]
        Some(("project", group)) => crate::project::cli::parse(group).map(Invocation::Project),
        #[cfg(feature = "release")]
        Some(("release", group)) => group.subcommand().map_or_else(
            || Err(missing_verb()),
            |(verb, verb_matches)| {
                Ok(Invocation::Release(
                    crate::release::cli::Arguments::from_matches(verb, verb_matches),
                ))
            },
        ),
        #[cfg(feature = "agents")]
        Some(("agents", group)) => crate::agents::cli::parse(group).map(Invocation::Agents),
        #[cfg(feature = "review")]
        Some(("review", group)) => crate::review::cli::parse(group).map(Invocation::Review),
        _ => Err(missing_verb()),
    }
}

fn missing_verb() -> UsageError {
    UsageError(command().error(
        clap::error::ErrorKind::MissingSubcommand,
        "a group and a verb are required",
    ))
}

/// `57` matches that number in every repository, `repo#57` only in `repo`.
pub fn selects(selector: &str, number: &tools_core::domain::IssueNumber) -> bool {
    let wanted = selector.trim();
    match wanted.rsplit_once('#') {
        Some((repo, raw)) => {
            raw.parse() == Ok(number.value()) && (repo.is_empty() || repo == number.repo().name())
        }
        None => wanted.parse() == Ok(number.value()),
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::config_root;

    #[test]
    fn the_root_is_the_directory_of_the_given_config() {
        assert_eq!(
            config_root(Some(Path::new("/x/tools.toml"))),
            PathBuf::from("/x")
        );
    }

    #[test]
    fn a_bare_config_file_name_roots_at_the_working_directory() {
        assert_eq!(
            config_root(Some(Path::new("tools.toml"))),
            PathBuf::from(".")
        );
    }
}
