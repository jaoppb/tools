//! The command line of `tools project create` and `tools project cards|settings check|sync`,
//! parsed with clap.

use clap::{Arg, ArgAction, ArgMatches, Command};
use std::path::PathBuf;

use tools_core::adapters::github::Target;
use tools_core::application::{CreateError, Mode, SettingsMode};
use tools_core::config::{ConfigError, load_or_find, resolve_path};
use tools_core::domain::Repo;
use tools_core::domain::project::{ProjectPlanError, ProjectSpec};
use tools_core::workflow::{LoadError, Workflow};

use crate::cli::{CONFIG, OWNER, PROJECT, UsageError, project_flag, repos_of};

/// The noun of the card Status moves.
pub const CARDS: &str = "cards";
/// The noun of the Project settings.
pub const SETTINGS: &str = "settings";
/// The verb that prints what would change and writes nothing.
pub const CHECK: &str = "check";
/// The verb, right under the `project` group, that creates the Project.
pub const CREATE: &str = "create";
/// `--dry-run`: print what `create` would do and write nothing.
pub const DRY_RUN: &str = "dry-run";
/// The verb that writes.
pub const SYNC: &str = "sync";
/// `--explain <ISSUE>`: print the trace of one issue instead of the run report.
pub const EXPLAIN: &str = "explain";
/// The words of the removed `tools project check|sync`.
const REMOVED: &str = "removed";

/// An error resolving the configuration of a project run.
#[derive(Debug, thiserror::Error)]
pub enum ResolveError {
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error("invalid [workflow] block: {0}")]
    Workflow(#[from] LoadError),
    #[error(transparent)]
    Project(#[from] ProjectPlanError),
    #[error(
        "no [workflow] block in tools.toml: add `[workflow]` with `extends = \"builtin:cosmo\"` or `\"builtin:tools\"`, or declare your own statuses and rules"
    )]
    MissingWorkflow,
    #[error("owner is required (specify via --owner or in tools.toml)")]
    MissingOwner,
    #[error("repository is required (specify via --repo or in tools.toml)")]
    MissingRepository,
    #[error(
        "project number is required (specify via --project or in tools.toml); `tools project create` creates the Project and writes its number"
    )]
    MissingProject,
    #[error(transparent)]
    Create(#[from] CreateError),
    #[error("{0}")]
    Write(String),
    #[error(
        "no [github.project] in tools.toml: declare `title` and the settings to create the Project from, or `number` for an existing one (see docs/multi-repo-onboarding.md)"
    )]
    MissingSettings,
}

/// Which part of the Project a run works on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// The Status of the cards, moved by the workflow rules.
    Cards,
    /// The Project settings declared in `[github.project]`.
    Settings,
}

/// The parsed command line of `tools project cards|settings check|sync`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arguments {
    part: Part,
    mode: Mode,
    config_path: Option<PathBuf>,
    owner: Option<String>,
    repos: Vec<String>,
    project: Option<u32>,
    explain: Option<String>,
    create: bool,
    dry_run: bool,
}

/// Reads `tools project create` or `tools project <noun> <verb>` from the matches of the
/// `project` group.
///
/// # Errors
///
/// A [`UsageError`] for a missing noun or verb, and for the removed `tools project check|sync`.
pub fn parse(group: &ArgMatches) -> Result<Arguments, UsageError> {
    let Some((noun, noun_matches)) = group.subcommand() else {
        return Err(usage(
            clap::error::ErrorKind::MissingSubcommand,
            "a noun or verb is required: `tools project create`, `tools project cards check|sync` or `tools project settings check|sync`",
        ));
    };
    if noun == CREATE {
        return Ok(Arguments::of(Part::Settings, CREATE, noun_matches));
    }
    let part = match noun {
        CARDS => Part::Cards,
        SETTINGS => Part::Settings,
        verb => {
            return Err(usage(
                clap::error::ErrorKind::InvalidSubcommand,
                &format!(
                    "`tools project {verb}` was removed: use `tools project cards {verb}` for the card Status moves or `tools project settings {verb}` for the Project settings"
                ),
            ));
        }
    };
    let Some((verb, matches)) = noun_matches.subcommand() else {
        return Err(usage(
            clap::error::ErrorKind::MissingSubcommand,
            "a verb is required: check or sync",
        ));
    };
    Ok(Arguments::of(part, verb, matches))
}

fn usage(kind: clap::error::ErrorKind, message: &str) -> UsageError {
    UsageError::from(crate::cli::command().error(kind, message))
}

impl Arguments {
    /// The arguments of `verb` on `part`, read from the verb's matches.
    fn of(part: Part, verb: &str, matches: &ArgMatches) -> Self {
        Self {
            part,
            create: verb == CREATE,
            dry_run: matches.try_get_one::<bool>(DRY_RUN).ok().flatten().copied() == Some(true),
            mode: if verb == CHECK {
                Mode::Preview
            } else {
                Mode::Apply
            },
            config_path: matches.get_one::<String>(CONFIG).map(PathBuf::from),
            owner: matches.get_one::<String>(OWNER).cloned(),
            repos: repos_of(matches),
            project: matches
                .try_get_one::<String>(PROJECT)
                .ok()
                .flatten()
                .and_then(|p| p.parse().ok()),
            explain: matches
                .try_get_one::<String>(EXPLAIN)
                .ok()
                .flatten()
                .cloned(),
        }
    }

    /// Which part of the Project the run works on.
    #[must_use]
    pub const fn part(&self) -> Part {
        self.part
    }

    /// Whether the run is `tools project create`.
    #[must_use]
    pub const fn creates(&self) -> bool {
        self.create
    }

    /// Whether `create` only prints what it would do.
    #[must_use]
    pub const fn dry_run(&self) -> bool {
        self.dry_run
    }

    /// Whether the run writes.
    #[must_use]
    pub const fn mode(&self) -> Mode {
        self.mode
    }

    /// The mode of a settings run.
    #[must_use]
    pub const fn settings_mode(&self) -> SettingsMode {
        match self.mode {
            Mode::Preview => SettingsMode::Check,
            Mode::Apply => SettingsMode::Apply,
        }
    }

    /// The issue `--explain` names, as typed: `57` or `repo#57`.
    #[must_use]
    pub fn explain(&self) -> Option<&str> {
        self.explain.as_deref()
    }

    /// The target of the run: `tools.toml` with the `--owner`, `--repo` and `--project`
    /// overrides; `None` from the configuration when there is no `tools.toml`. The Project
    /// number is whatever is declared, which may be none yet.
    fn target_without_project(&self, configured: Option<Target>) -> Result<Target, ResolveError> {
        if !self.repos.is_empty() {
            let owner = self
                .owner
                .clone()
                .or_else(|| configured.as_ref().map(|t| t.owner().to_owned()))
                .ok_or(ResolveError::MissingOwner)?;
            let project = self
                .project
                .or_else(|| configured.as_ref().and_then(Target::project));
            return Ok(Target::multi(owner, self.repos.clone(), project));
        }
        let Some(mut target) = configured else {
            self.owner.as_ref().ok_or(ResolveError::MissingOwner)?;
            return Err(ResolveError::MissingRepository);
        };
        if let Some(owner) = self.owner.clone() {
            target = target.with_owner(owner);
        }
        if let Some(project) = self.project {
            target = target.with_project(Some(project));
        }
        Ok(target)
    }

    /// The target of a run that works on an existing Project.
    fn target(&self, configured: Option<Target>) -> Result<Target, ResolveError> {
        let target = self.target_without_project(configured)?;
        if target.project().is_none() {
            return Err(ResolveError::MissingProject);
        }
        Ok(target)
    }

    /// Resolves target and workflow of a cards run from tools.toml and CLI overrides.
    ///
    /// # Errors
    ///
    /// Fails when configuration cannot be found or read, when the target lacks
    /// owner/repo/project, or when there is no valid `[workflow]` block.
    pub fn resolve(&self) -> Result<(Target, Workflow), ResolveError> {
        let loaded = load_or_find(self.config_path.as_deref());
        let (configured, workflow) = match loaded {
            Ok(cfg) => (Some(cfg.target()), cfg.workflow()?),
            Err(ConfigError::NotFound) => (None, None),
            Err(err) => return Err(ResolveError::Config(err)),
        };
        let target = self.target(configured)?;
        let workflow = workflow.ok_or(ResolveError::MissingWorkflow)?;
        Ok((target, workflow))
    }

    /// Resolves target, declared settings and the repositories to link for a settings run;
    /// `--project` renumbers the declaration.
    ///
    /// # Errors
    ///
    /// Fails when configuration cannot be found or read, when it declares no `[github.project]`,
    /// or when the target lacks owner/repo/project.
    pub fn resolve_settings(&self) -> Result<(Target, ProjectSpec, Vec<Repo>), ResolveError> {
        let cfg = load_or_find(self.config_path.as_deref())?;
        let mut spec = cfg.project()?.ok_or(ResolveError::MissingSettings)?;
        let target = self.target(Some(cfg.target()))?;
        if let Some(number) = target.project() {
            spec.number = Some(number);
        }
        let repos = target.repo_coords();
        Ok((target, spec, repos))
    }

    /// Resolves what `tools project create` works on: the target without a Project, the declared
    /// settings, the repositories to link and the `tools.toml` that gets the new number.
    ///
    /// # Errors
    ///
    /// Fails when configuration cannot be found or read, when it declares no `[github.project]`,
    /// when it already names a Project (or `--project` does), or when the target lacks
    /// owner/repo.
    pub fn resolve_create(
        &self,
    ) -> Result<(Target, ProjectSpec, Vec<Repo>, PathBuf), ResolveError> {
        let path = resolve_path(self.config_path.as_deref())?;
        let cfg = load_or_find(Some(&path))?;
        let spec = cfg.project()?.ok_or(ResolveError::MissingSettings)?;
        let target = self.target_without_project(Some(cfg.target()))?;
        let repos = target.repo_coords();
        Ok((target, spec, repos, path))
    }
}

fn create_verb() -> Command {
    Command::new(CREATE)
        .about(
            "Create the Project [github.project] declares, write its number into tools.toml, then reconcile it like `sync`",
        )
        .arg(
            Arg::new(DRY_RUN)
                .long(DRY_RUN)
                .action(ArgAction::SetTrue)
                .help("Print what would be created and planned, and write nothing"),
        )
}

fn verbs(noun: Command, explain: bool) -> Command {
    let check = Command::new(CHECK).arg(project_flag());
    let check = if explain {
        check
            .about(
                "Print the planned moves and frozen cards and write nothing; exits 1 when there are any",
            )
            .arg(
                Arg::new(EXPLAIN)
                    .long(EXPLAIN)
                    .value_name("ISSUE")
                    .help("Print the facts and rules of one issue (`57` or `repo#57`) and exit"),
            )
    } else {
        check.about(
            "Print the drift of the Project settings and write nothing; exits 1 on drift, a manual step or an undeclared item at `error`",
        )
    };
    let sync = Command::new(SYNC).arg(project_flag()).about(if explain {
        "Write the planned moves to the Project"
    } else {
        "Write the title, links, fields, options and missing views; exits 1 while a manual step or an undeclared item at `error` remains"
    });
    noun.subcommand_required(true)
        .arg_required_else_help(true)
        .subcommand(check)
        .subcommand(sync)
}

/// A hidden verb that only exists to name its replacement.
fn removed(verb: &'static str) -> Command {
    Command::new(verb).hide(true).arg(
        Arg::new(REMOVED)
            .num_args(0..)
            .action(ArgAction::Append)
            .trailing_var_arg(true)
            .allow_hyphen_values(true),
    )
}

/// The `project` group with its `create` verb and its `cards` and `settings` nouns.
pub fn command() -> Command {
    Command::new("project")
        .about("Creates the Project, moves the Status of its cards by the workflow rules, and reconciles its settings")
        .subcommand_required(true)
        .arg_required_else_help(true)
        .subcommand(create_verb())
        .subcommand(verbs(
            Command::new(CARDS)
                .about("Checks or moves the Status of Project cards according to workflow rules"),
            true,
        ))
        .subcommand(verbs(
            Command::new(SETTINGS).about(
                "Checks or reconciles the Project title, linked repositories, fields, options, views and workflows with [github.project]",
            ),
            false,
        ))
        .subcommand(removed(CHECK))
        .subcommand(removed(SYNC))
}
