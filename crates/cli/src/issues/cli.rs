//! The command line of `tools issues check|migrate`.

use clap::{Arg, ArgGroup, ArgMatches, Command};
use std::collections::BTreeMap;
use std::path::PathBuf;

use tools_core::adapters::github::Target;
use tools_core::config::{ConfigError, load_or_find};
use tools_core::workflow::{LoadError, Workflow};

use crate::cli::{CONFIG, OWNER, PROJECT, project_flag, repos_of};

/// The verb that audits issues and previews the label migrations without writing.
pub const CHECK: &str = "check";
/// The verb that rewrites issue labels to the configured taxonomy.
pub const MIGRATE: &str = "migrate";
/// The verb that lists the issues that may start now, or says why one may not.
pub const READY: &str = "ready";
/// `--milestone <TITLE>`: the release whose startable issues `ready` lists.
pub const MILESTONE: &str = "milestone";
/// The `<ISSUE>` `ready` explains.
pub const ISSUE: &str = "issue";
/// `--explain <ISSUE>`: print the audit trace of one issue instead of the report.
pub const EXPLAIN: &str = "explain";

/// An error resolving issue audit configuration.
#[derive(Debug, thiserror::Error)]
pub enum ResolveError {
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error("invalid [workflow] block: {0}")]
    Workflow(#[from] LoadError),
    #[error(
        "no [workflow] block in tools.toml: the audit runs its [[workflow.audit]] rules; add `[workflow]` with `extends = \"builtin:cosmo\"` or `\"builtin:tools\"`, or declare your own statuses and rules"
    )]
    MissingWorkflow,
    #[error("owner is required (specify via --owner or in tools.toml)")]
    MissingOwner,
    #[error("repository is required (specify via --repo or in tools.toml)")]
    MissingRepository,
}

/// The parsed arguments of `tools issues check|migrate`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arguments {
    config_path: Option<PathBuf>,
    owner: Option<String>,
    repos: Vec<String>,
    project: Option<u32>,
    explain: Option<String>,
    migrate: bool,
    ready: bool,
    milestone: Option<String>,
    issue: Option<String>,
}

/// Resolved target and design label for `tools issues ready`.
#[derive(Debug)]
pub struct ResolvedReady {
    /// Target repository coordinates.
    pub target: Target,
    /// The label that marks a design task.
    pub design_label: String,
}

/// Resolved target, workflow, and label migrations from configuration and CLI overrides.
#[derive(Debug)]
pub struct ResolvedCheck {
    /// Target repository coordinates.
    pub target: Target,
    /// The workflow whose `[[workflow.audit]]` rules the audit runs.
    pub workflow: Workflow,
    /// Resolved legacy-to-canonical label migrations.
    pub migrations: BTreeMap<String, String>,
}

impl Arguments {
    /// Reads the arguments of the `check` or `migrate` verb; the global flags travel with `matches`.
    #[must_use]
    pub fn from_matches(verb: &str, matches: &ArgMatches) -> Self {
        let repos = repos_of(matches);
        Self {
            config_path: matches.get_one::<String>(CONFIG).map(PathBuf::from),
            owner: matches.get_one::<String>(OWNER).cloned(),
            repos,
            project: matches
                .get_one::<String>(PROJECT)
                .and_then(|p| p.parse().ok()),
            explain: matches
                .try_get_one::<String>(EXPLAIN)
                .ok()
                .flatten()
                .cloned(),
            migrate: verb == MIGRATE,
            ready: verb == READY,
            milestone: matches
                .try_get_one::<String>(MILESTONE)
                .ok()
                .flatten()
                .cloned(),
            issue: matches.try_get_one::<String>(ISSUE).ok().flatten().cloned(),
        }
    }

    /// Whether the verb is `migrate`, which writes, rather than `check`.
    #[must_use]
    pub const fn is_migrate(&self) -> bool {
        self.migrate
    }

    /// Whether the verb is `ready`.
    #[must_use]
    pub const fn is_ready(&self) -> bool {
        self.ready
    }

    /// The milestone `ready --milestone` lists.
    #[must_use]
    pub fn milestone(&self) -> Option<&str> {
        self.milestone.as_deref()
    }

    /// The issue `ready <ISSUE>` explains, as typed: `57` or `repo#57`.
    #[must_use]
    pub fn issue(&self) -> Option<&str> {
        self.issue.as_deref()
    }

    /// The issue `--explain` names, as typed: `57` or `repo#57`.
    #[must_use]
    pub fn explain(&self) -> Option<&str> {
        self.explain.as_deref()
    }

    /// Resolves the target, workflow, and migrations from configuration and CLI overrides.
    ///
    /// # Errors
    ///
    /// Fails when configuration cannot be read, the target lacks owner/repo, or there is no
    /// valid `[workflow]` block.
    pub fn resolve(&self) -> Result<ResolvedCheck, ResolveError> {
        let loaded = load_or_find(self.config_path.as_deref());
        let (cfg_target, workflow, migrations) = match loaded {
            Ok(cfg) => (Some(cfg.target()), cfg.workflow()?, cfg.label_migrations()),
            Err(ConfigError::NotFound) => (None, None, BTreeMap::new()),
            Err(err) => return Err(ResolveError::Config(err)),
        };
        let target = self.target_from(cfg_target)?;
        let workflow = workflow.ok_or(ResolveError::MissingWorkflow)?;
        Ok(ResolvedCheck {
            target,
            workflow,
            migrations,
        })
    }

    /// Resolves the target and the design label for `ready`, which needs no `[workflow]` block.
    ///
    /// # Errors
    ///
    /// Fails when configuration cannot be read or the target lacks owner/repo.
    pub fn resolve_ready(&self) -> Result<ResolvedReady, ResolveError> {
        let (cfg_target, design_label) = match load_or_find(self.config_path.as_deref()) {
            Ok(cfg) => (Some(cfg.target()), cfg.design_label()),
            Err(ConfigError::NotFound) => {
                (None, tools_core::workflow::DEFAULT_DESIGN_LABEL.to_owned())
            }
            Err(err) => return Err(ResolveError::Config(err)),
        };
        Ok(ResolvedReady {
            target: self.target_from(cfg_target)?,
            design_label,
        })
    }

    fn target_from(&self, cfg_target: Option<Target>) -> Result<Target, ResolveError> {
        let target = if !self.repos.is_empty() {
            let owner = self
                .owner
                .clone()
                .or_else(|| cfg_target.as_ref().map(|t| t.owner().to_owned()))
                .ok_or(ResolveError::MissingOwner)?;
            let project = self
                .project
                .or_else(|| cfg_target.as_ref().and_then(Target::project));
            Target::multi(owner, self.repos.clone(), project)
        } else if let Some(mut target) = cfg_target {
            if let Some(owner) = self.owner.clone() {
                target = target.with_owner(owner);
            }
            if let Some(proj) = self.project {
                target = target.with_project(Some(proj));
            }
            target
        } else {
            self.owner.as_ref().ok_or(ResolveError::MissingOwner)?;
            return Err(ResolveError::MissingRepository);
        };
        Ok(target)
    }
}

/// The `issues` noun with its `check`, `ready` and `migrate` verbs.
pub fn command() -> Command {
    Command::new("issues")
        .about("Audits and migrates the structure and labels of repository issues")
        .subcommand_required(true)
        .arg_required_else_help(true)
        .subcommand(
            Command::new(CHECK)
                .about(
                    "Audit issues against the [[workflow.audit]] rules and preview label migrations",
                )
                .arg(project_flag())
                .arg(
                    Arg::new(EXPLAIN)
                        .long(EXPLAIN)
                        .value_name("ISSUE")
                        .help(
                            "Print the facts and audit rules of one issue (`57` or `repo#57`) and exit",
                        ),
                ),
        )
        .subcommand(
            Command::new(READY)
                .about("List the issues that may start now, or say why one may not")
                .long_about(
                    "`ready --milestone <TITLE>` lists the open issues of the milestone that have no \
                     open sub-issue, no open blocker and no ancestor with an open blocker. \
                     `ready <ISSUE>` (`57` or `repo#57`) says why an issue may not start; exit 1 \
                     when it may not. A design task (`[workflow.ready].design_label`, default \
                     `type:design`) ignores its ancestors' blockers. A blocker in another \
                     repository counts while it is open, and so does one the token cannot read",
                )
                .arg(project_flag())
                .arg(
                    Arg::new(MILESTONE)
                        .long(MILESTONE)
                        .value_name("TITLE")
                        .help("List the issues of this milestone that may start now"),
                )
                .arg(
                    Arg::new(ISSUE)
                        .value_name("ISSUE")
                        .help("Explain why this issue (`57` or `repo#57`) may not start"),
                )
                .group(
                    ArgGroup::new("what")
                        .args([MILESTONE, ISSUE])
                        .required(true),
                ),
        )
        .subcommand(
            Command::new(MIGRATE)
                .about("Rewrite issue and pull request labels to match the configured taxonomy")
                .long_about(
                    "Rewrite the labels of every issue and pull request of the repository, open, \
                     closed and merged, to match the configured taxonomy. A write that fails (for \
                     example a rate limit) stops the run and reports how many items were rewritten; \
                     run it again to resume. Run it after `tools repo labels sync --no-delete` and \
                     before a plain `tools repo labels sync` deletes the deprecated labels",
                )
                .arg(project_flag()),
        )
}
