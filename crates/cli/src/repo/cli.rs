//! The command line for `tools repo [settings|labels|milestones|rulesets] check|sync`, parsed
//! with clap.

use clap::{Arg, ArgAction, ArgMatches, Command};
use std::path::PathBuf;

use tools_core::adapters::github::Target;
use tools_core::application::RepoSyncMode;
use tools_core::config::{Config, ConfigError, load_or_find};
use tools_core::domain::repo::{PendingClose, Repo, RepoPlanError, RepoSpec};

use super::consistency::LocalFiles;
use super::pending_close;
use crate::cli::{CONFIG, OWNER, UsageError, config_root, repos_of};

/// The verb that audits drift without writing.
pub const CHECK: &str = "check";
/// The verb that reconciles GitHub to `tools.toml`.
pub const SYNC: &str = "sync";
const NO_DELETE: &str = "no-delete";
const SKIP: &str = "skip";

const NO_DELETE_HELP: &str = "Create and update only: skip every deletion (deprecated and pruned labels, milestones and rulesets) and report what was skipped. Use it to create the new labels before `tools issues migrate` rewrites the issues that still carry the deprecated ones";

const SYNC_HELP: &str = "\
Deleting a label (deprecated, or undeclared under unmanaged = \"prune\") is refused while issues or pull
requests still carry it: the label is listed with its count, everything else is applied, and the run exits 1.
Migrating a label taxonomy therefore goes in this order: `tools repo labels sync --no-delete` creates the new
labels, `tools issues migrate` rewrites the labels of every issue and pull request (open and closed), and a plain `tools repo labels sync` deletes the deprecated
ones.";

const SKIP_HELP: &str = "Leave this part of the configuration out of the audit (repeatable), for a token that cannot read it; the output names what was skipped";

fn skip_arg() -> Arg {
    Arg::new(SKIP)
        .long(SKIP)
        .value_name("ENTITY")
        .action(ArgAction::Append)
        .value_parser(Entity::ALL.map(Entity::noun))
        .help(SKIP_HELP)
}

fn no_delete_arg() -> Arg {
    Arg::new(NO_DELETE)
        .long(NO_DELETE)
        .action(ArgAction::SetTrue)
        .help(NO_DELETE_HELP)
}

/// One resource of the repository configuration, the sub-noun that narrows a run to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entity {
    /// `[github.repository.settings]`.
    Settings,
    /// `[github.labels]`.
    Labels,
    /// `[github.milestones]`.
    Milestones,
    /// `[github.rulesets]`.
    Rulesets,
}

impl Entity {
    /// Every entity, in the order a bare `sync` applies them.
    pub const ALL: [Self; 4] = [
        Self::Settings,
        Self::Labels,
        Self::Milestones,
        Self::Rulesets,
    ];

    /// The sub-noun on the command line, which was also the name of its removed scope flag.
    #[must_use]
    pub const fn noun(self) -> &'static str {
        match self {
            Self::Settings => "settings",
            Self::Labels => "labels",
            Self::Milestones => "milestones",
            Self::Rulesets => "rulesets",
        }
    }

    /// The `tools.toml` section that declares it.
    #[must_use]
    pub const fn section(self) -> &'static str {
        match self {
            Self::Settings => "[github.repository.settings]",
            Self::Labels => "[github.labels]",
            Self::Milestones => "[github.milestones]",
            Self::Rulesets => "[github.rulesets]",
        }
    }

    fn about(self) -> &'static str {
        match self {
            Self::Settings => {
                "Checks or reconciles the repository settings with [github.repository.settings]"
            }
            Self::Labels => "Checks or reconciles the repository labels with [github.labels]",
            Self::Milestones => {
                "Checks or reconciles the repository milestones with [github.milestones]"
            }
            Self::Rulesets => "Checks or reconciles the repository rulesets with [github.rulesets]",
        }
    }

    fn of_noun(noun: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|entity| entity.noun() == noun)
    }

    /// Drops this entity from `spec`.
    fn remove(self, spec: &mut RepoSpec) {
        match self {
            Self::Settings => spec.settings = None,
            Self::Labels => spec.labels = None,
            Self::Milestones => spec.milestones = None,
            Self::Rulesets => spec.rulesets = None,
        }
    }

    /// Keeps only this entity of `spec`, failing when `tools.toml` does not declare it.
    fn select(self, spec: RepoSpec) -> Result<RepoSpec, RepoResolveError> {
        let missing = RepoResolveError::MissingEntity {
            entity: self.noun(),
            section: self.section(),
        };
        let selected = match self {
            Self::Settings => RepoSpec {
                settings: Some(spec.settings.ok_or(missing)?),
                ..RepoSpec::default()
            },
            Self::Labels => RepoSpec {
                labels: Some(spec.labels.ok_or(missing)?),
                ..RepoSpec::default()
            },
            Self::Milestones => RepoSpec {
                milestones: Some(spec.milestones.ok_or(missing)?),
                ..RepoSpec::default()
            },
            Self::Rulesets => RepoSpec {
                rulesets: Some(spec.rulesets.ok_or(missing)?),
                ..RepoSpec::default()
            },
        };
        Ok(selected)
    }
}

/// An error resolving repository configuration from tools.toml and CLI arguments.
#[derive(Debug, thiserror::Error)]
pub enum RepoResolveError {
    /// Failed to find or read configuration.
    #[error(transparent)]
    Config(#[from] ConfigError),
    /// Configuration or reconciliation planning validation error.
    #[error(transparent)]
    Plan(#[from] RepoPlanError),
    /// No repository settings, labels, milestones, or rulesets configured in tools.toml.
    #[error("no repository settings, labels, milestones, or rulesets configured in tools.toml")]
    EmptyConfig,
    /// The entity a sub-noun names is not configured in tools.toml.
    #[error("`tools repo {entity}` needs {section} in tools.toml, which declares none")]
    MissingEntity {
        /// The entity name (e.g. `settings`, `labels`, `milestones`, `rulesets`).
        entity: &'static str,
        /// The tools.toml section (e.g. `[github.labels]`).
        section: &'static str,
    },
    /// The release version that says which milestone close is pending cannot be read.
    #[error("cannot tell which milestone close is pending: {0}")]
    PendingClose(String),
    /// `--skip` left nothing of the configuration to audit.
    #[error("`--skip` leaves nothing to check")]
    AllSkipped,
    /// Organization override provided without target repositories.
    #[error(
        "organization override provided via --org/--owner, but no target repositories specified (pass --repo or define repositories in tools.toml)"
    )]
    NoRepositoriesForOrg,
}

/// The parsed command line of `tools repo [<entity>] check|sync`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arguments {
    mode: RepoSyncMode,
    entity: Option<Entity>,
    no_delete: bool,
    skip: Vec<Entity>,
    config_path: Option<PathBuf>,
    owner: Option<String>,
    repos: Vec<String>,
}

/// Resolved repository target and the desired specification of each target repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedRepo {
    /// Repository target.
    pub target: Target,
    /// Each target repository with its desired specification, overlay applied.
    pub repos: Vec<(Repo, RepoSpec)>,
    /// What the offline step compares with the local files; `None` when this run skips the step,
    /// as `tools repo check --help` states.
    pub local_files: Option<LocalFiles>,
    /// The release milestone `check` accepts as closed in `tools.toml` and still open on
    /// GitHub; only a `check` of the configured repository alone has one.
    pub pending_close: Option<PendingClose>,
}

/// When the offline step runs, as `tools repo check --help` states it.
const LOCAL_FILES_HELP: &str = "\
Before any GitHub call, `check` compares local files next to tools.toml with it: the issue
templates when [github.issue_templates] is declared, and the label block of each doc listed in
[github.labels].docs. With neither declared, no file is read. The step runs only when the check
targets the configured repository alone (no --repo, no --org/--owner, no [github].repositories
list) and covers labels (`tools repo check` or `tools repo labels check`); otherwise it is
skipped. A problem exits 1.";

/// Reads `tools repo [<entity>] <verb>` from the matches of the `repo` group.
///
/// # Errors
///
/// A [`UsageError`] for a missing entity or verb, and for the removed scope flags
/// (`--settings`, `--labels`, `--milestones`, `--rulesets`), naming their replacement.
pub fn parse(group: &ArgMatches) -> Result<Arguments, UsageError> {
    let Some((word, matches)) = group.subcommand() else {
        return Err(usage(
            clap::error::ErrorKind::MissingSubcommand,
            "a verb is required: `tools repo check|sync`, or `tools repo <settings|labels|milestones|rulesets> check|sync`",
        ));
    };
    let (entity, verb, matches) = match Entity::of_noun(word) {
        Some(entity) => {
            let Some((verb, matches)) = matches.subcommand() else {
                return Err(usage(
                    clap::error::ErrorKind::MissingSubcommand,
                    &format!(
                        "a verb is required: `tools repo {} check|sync`",
                        entity.noun()
                    ),
                ));
            };
            (Some(entity), verb, matches)
        }
        None => (None, word, matches),
    };
    if entity.is_none() {
        let removed: Vec<String> = Entity::ALL
            .into_iter()
            .filter(|entity| {
                matches
                    .try_get_one::<bool>(entity.noun())
                    .ok()
                    .flatten()
                    .copied()
                    == Some(true)
            })
            .map(|entity| {
                format!(
                    "`--{noun}` was removed: use `tools repo {noun} {verb}`",
                    noun = entity.noun()
                )
            })
            .collect();
        if !removed.is_empty() {
            return Err(usage(
                clap::error::ErrorKind::UnknownArgument,
                &removed.join("; "),
            ));
        }
    }
    Ok(Arguments::from_matches(verb, entity, matches))
}

fn usage(kind: clap::error::ErrorKind, message: &str) -> UsageError {
    UsageError::from(crate::cli::command().error(kind, message))
}

impl Arguments {
    /// Reads the arguments of the `check` or `sync` verb, narrowed to `entity` when one is named;
    /// the global flags travel with `matches`.
    fn from_matches(verb: &str, entity: Option<Entity>, matches: &ArgMatches) -> Self {
        let mode = if verb == CHECK {
            RepoSyncMode::Check
        } else {
            RepoSyncMode::Apply
        };
        let repos = repos_of(matches);
        Self {
            mode,
            entity,
            no_delete: matches
                .try_get_one::<bool>(NO_DELETE)
                .ok()
                .flatten()
                .copied()
                .unwrap_or(false),
            skip: matches
                .try_get_many::<String>(SKIP)
                .ok()
                .flatten()
                .into_iter()
                .flatten()
                .filter_map(|noun| Entity::of_noun(noun))
                .collect(),
            config_path: matches.get_one::<String>(CONFIG).map(PathBuf::from),
            owner: matches.get_one::<String>(OWNER).cloned(),
            repos,
        }
    }

    /// Execution mode.
    #[must_use]
    pub const fn mode(&self) -> RepoSyncMode {
        self.mode
    }

    /// Whether `sync` skips every deletion (`--no-delete`).
    #[must_use]
    pub const fn no_delete(&self) -> bool {
        self.no_delete
    }

    /// The entities `check --skip` leaves out, in the order of [`Entity::ALL`].
    #[must_use]
    pub fn skipped(&self) -> Vec<Entity> {
        Entity::ALL
            .into_iter()
            .filter(|entity| self.skip.contains(entity))
            .collect()
    }

    /// The entity the run is narrowed to; `None` covers all four.
    #[must_use]
    pub const fn entity(&self) -> Option<Entity> {
        self.entity
    }

    /// Whether this run includes the offline step on the local files: a `check` of the configured
    /// repository alone (no `--repo`, no `--org`/`--owner`, no `[github].repositories` list) that
    /// covers labels (no entity, or `labels`). The files belong to the checkout holding
    /// `tools.toml`, which is that repository and no other.
    fn checks_local_files(&self, cfg: &Config) -> bool {
        self.checks_the_checkout(cfg)
            && self.entity.is_none_or(|entity| entity == Entity::Labels)
            && !self.skip.contains(&Entity::Labels)
    }

    /// Whether this is a `check` of the configured repository alone, the one the files next to
    /// `tools.toml` belong to.
    fn checks_the_checkout(&self, cfg: &Config) -> bool {
        self.mode == RepoSyncMode::Check
            && self.owner.is_none()
            && self.repos.is_empty()
            && cfg.repositories().is_empty()
    }

    /// The directory holding `tools.toml` (see [`config_root`]), where the templates and docs live.
    #[must_use]
    pub fn root(&self) -> PathBuf {
        config_root(self.config_path.as_deref())
    }

    /// Repositories specified on the command line.
    #[must_use]
    pub fn repos(&self) -> &[String] {
        &self.repos
    }

    /// Organization or owner override specified on the command line.
    #[must_use]
    pub fn owner(&self) -> Option<&str> {
        self.owner.as_deref()
    }

    /// Resolves target and all configured resources from `tools.toml` and CLI flags.
    ///
    /// # Errors
    ///
    /// Fails when configuration cannot be found or read, or when a requested entity is not configured.
    pub fn resolve(&self) -> Result<ResolvedRepo, RepoResolveError> {
        let cfg = load_or_find(self.config_path.as_deref())?;
        self.resolve_with_config(cfg)
    }

    /// Resolves target and configuration specification from an already loaded [`Config`] and CLI flags.
    ///
    /// # Errors
    ///
    /// Fails when a requested entity is not configured or when tools.toml has no repository configuration.
    pub fn resolve_with_config(&self, cfg: Config) -> Result<ResolvedRepo, RepoResolveError> {
        if self.owner.is_some() && self.repos.is_empty() && cfg.repositories().is_empty() {
            return Err(RepoResolveError::NoRepositoriesForOrg);
        }

        let owner = self.owner.clone().unwrap_or_else(|| cfg.owner().to_owned());
        let project_number = cfg.project_number();
        let target = if !self.repos.is_empty() {
            Target::multi(owner, self.repos.clone(), project_number)
        } else if !cfg.repositories().is_empty() {
            Target::multi(owner, cfg.repositories().to_vec(), project_number)
        } else {
            Target::single(owner, cfg.repository_name().to_owned(), project_number)
        };

        let repos = target
            .repo_coords()
            .into_iter()
            .map(|repo| {
                let spec = self.finalize(cfg.spec_for(repo.name())?)?;
                Ok((repo, spec))
            })
            .collect::<Result<Vec<_>, RepoResolveError>>()?;

        // The gate leaves exactly one target, the configured repository, whose spec it compares.
        let local_files = match repos.as_slice() {
            [(_, spec)] if self.checks_local_files(&cfg) => Some(LocalFiles {
                labels: spec.labels.as_ref().map_or_else(Vec::new, |labels| {
                    labels
                        .items
                        .iter()
                        .map(|label| label.name.clone())
                        .collect()
                }),
                templates: cfg.issue_templates().cloned(),
                docs: cfg.label_docs().to_vec(),
            }),
            _ => None,
        };
        let pending_close = match repos.as_slice() {
            [(_, spec)] if self.checks_the_checkout(&cfg) => {
                pending_close::resolve(&cfg, spec, &self.root())
                    .map_err(RepoResolveError::PendingClose)?
            }
            _ => None,
        };
        Ok(ResolvedRepo {
            target,
            repos,
            local_files,
            pending_close,
        })
    }

    /// Narrows a resolved specification to the entity and validates it.
    fn finalize(&self, spec: RepoSpec) -> Result<RepoSpec, RepoResolveError> {
        let spec = match self.entity {
            Some(entity) => entity.select(spec)?,
            None if spec.is_empty() => return Err(RepoResolveError::EmptyConfig),
            None => spec,
        };
        // Validated whole, before `--skip` drops what the other parts are validated against.
        spec.validate()?;
        let mut spec = spec;
        for entity in &self.skip {
            entity.remove(&mut spec);
        }
        if spec.is_empty() {
            return Err(RepoResolveError::AllSkipped);
        }
        Ok(spec)
    }
}

/// The `repo` group: `check` and `sync` over every entity, and one sub-noun per entity.
pub fn command() -> Command {
    let group = Command::new("repo")
        .about(
            "Audits or synchronizes repository settings, labels, milestones, and rulesets with tools.toml",
        )
        .subcommand_required(true)
        .arg_required_else_help(true)
        .subcommand(removed_flags(
            Command::new(CHECK)
                .about("Audit the drift of the settings, labels, milestones and rulesets without modifying state")
                .arg(skip_arg())
                .after_help(LOCAL_FILES_HELP),
        ))
        .subcommand(
            removed_flags(Command::new(SYNC).about(
                "Reconcile the settings, labels, milestones and rulesets with tools.toml (settings before rulesets)",
            ))
            .arg(no_delete_arg())
            .after_help(SYNC_HELP),
        );
    Entity::ALL.into_iter().fold(group, |group, entity| {
        let check = Command::new(CHECK).about("Audit the drift without modifying state");
        let check = if entity == Entity::Labels {
            check.after_help(LOCAL_FILES_HELP)
        } else {
            check
        };
        group.subcommand(
            Command::new(entity.noun())
                .about(entity.about())
                .subcommand_required(true)
                .arg_required_else_help(true)
                .subcommand(check)
                .subcommand(
                    Command::new(SYNC)
                        .about("Reconcile GitHub with tools.toml")
                        .arg(no_delete_arg())
                        .after_help(SYNC_HELP),
                ),
        )
    })
}

/// The scope flags v0.3 had, hidden and kept only to name their replacement sub-noun.
fn removed_flags(verb: Command) -> Command {
    Entity::ALL.into_iter().fold(verb, |verb, entity| {
        verb.arg(
            Arg::new(entity.noun())
                .long(entity.noun())
                .action(ArgAction::SetTrue)
                .hide(true),
        )
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn no_delete_is_a_sync_flag_on_every_scope_and_not_a_check_flag() {
        for words in [&["sync"][..], &["labels", "sync"], &["rulesets", "sync"]] {
            let plain = parse(words.iter().map(ToString::to_string)).unwrap();
            assert!(!plain.no_delete());
            let flagged = parse(
                words
                    .iter()
                    .map(ToString::to_string)
                    .chain(["--no-delete".to_owned()]),
            )
            .unwrap();
            assert!(flagged.no_delete());
        }
        for words in [&["check"][..], &["labels", "check"]] {
            let failure = parse(
                words
                    .iter()
                    .map(ToString::to_string)
                    .chain(["--no-delete".to_owned()]),
            )
            .expect_err("check has no --no-delete");
            assert_eq!(failure.exit_code(), 2);
        }
    }

    fn spec_of<'a>(resolved: &'a ResolvedRepo, name: &str) -> &'a RepoSpec {
        &resolved
            .repos
            .iter()
            .find(|(repo, _)| repo.name() == name)
            .expect("target repository")
            .1
    }

    use super::*;
    use crate::cli::{Invocation, UsageError};

    fn parse(words: impl IntoIterator<Item = String>) -> Result<Arguments, UsageError> {
        let command_line = ["tools".to_owned(), "repo".to_owned()]
            .into_iter()
            .chain(words);
        match crate::cli::parse(command_line)? {
            Invocation::Repo(arguments) => Ok(arguments),
            _ => unreachable!("a repo command line parses to the repo group"),
        }
    }

    #[test]
    fn parses_flags_correctly() {
        let args = parse(["check".into()]).unwrap();
        assert_eq!(args.mode(), RepoSyncMode::Check);

        let args = parse(["sync".into()]).unwrap();
        assert_eq!(args.mode(), RepoSyncMode::Apply);

        let args = parse(["sync".into(), "--org".into(), "gatuno-manga".into()]).unwrap();
        assert_eq!(args.owner(), Some("gatuno-manga"));

        let args_repos = parse([
            "sync".into(),
            "--repo".into(),
            "web".into(),
            "--repo".into(),
            "api".into(),
        ])
        .unwrap();
        assert_eq!(args_repos.repos(), &["web", "api"]);
    }

    const LOCAL_FILES_CONFIG: &str = r#"
        [github.repository]
        owner = "jaoppb"
        name = "tools"

        [github.repository.settings]
        allow_merge_commit = true

        [github.labels]
        docs = ["AGENTS.md"]
        items = [{ name = "type:feat", color = "1d76db" }]

        [github.milestones]
        items = [{ title = "v1" }]

        [github.project]
        number = 4
        title = "Roadmap"

        [github.issue_templates]
        items = [{ file = "feat.yml", label = "type:feat", title = "feat: " }]
    "#;

    fn local_files_of(words: &[&str], toml_str: &str) -> Option<LocalFiles> {
        let config = tools_core::config::load_from_str(toml_str).unwrap();
        parse(words.iter().map(|word| (*word).to_owned()))
            .unwrap()
            .resolve_with_config(config)
            .unwrap()
            .local_files
    }

    #[test]
    fn local_files_carry_the_declared_templates_and_docs() {
        let files = local_files_of(&["check"], LOCAL_FILES_CONFIG).expect("plain check runs it");
        assert_eq!(files.labels, ["type:feat"]);
        assert_eq!(files.docs, ["AGENTS.md"]);
        assert_eq!(files.templates.expect("declared").items[0].file, "feat.yml");

        let minimal = r#"
            [github.repository]
            owner = "jaoppb"
            name = "tools"

            [github.labels]
            items = [{ name = "type:feat", color = "1d76db" }]
        "#;
        let files = local_files_of(&["check"], minimal).expect("plain check runs it");
        assert!(files.templates.is_none());
        assert!(files.docs.is_empty());
    }

    #[test]
    fn local_files_are_checked_only_for_a_labels_check_of_the_configured_repository() {
        for (words, runs) in [
            (&["check"][..], true),
            (&["labels", "check"][..], true),
            (&["settings", "check"][..], false),
            (&["milestones", "check"][..], false),
            (&["check", "--repo", "tools"][..], false),
            (&["check", "--repo", "web"][..], false),
            (&["check", "--org", "other", "--repo", "tools"][..], false),
            (&["sync"][..], false),
            (&["labels", "sync"][..], false),
        ] {
            assert_eq!(
                local_files_of(words, LOCAL_FILES_CONFIG).is_some(),
                runs,
                "{words:?}"
            );
        }
        let listed = format!("{LOCAL_FILES_CONFIG}\n[github]\nrepositories = [\"tools\"]\n");
        assert!(local_files_of(&["check"], &listed).is_none());
    }

    #[test]
    fn resolve_fails_loud_when_config_is_missing() {
        let args = parse([
            "sync".into(),
            "--config".into(),
            "non-existent-tools.toml".into(),
        ])
        .unwrap();
        let err = args.resolve().unwrap_err();
        assert!(matches!(
            err,
            RepoResolveError::Config(ConfigError::Io { .. })
        ));
    }

    #[test]
    fn resolve_fails_loud_when_requested_entity_is_missing() {
        let toml_str = r#"
            [github.repository]
            owner = "jaoppb"
            name = "tools"
        "#;
        let config: Config = toml::from_str(toml_str).unwrap();

        let args = parse(["labels".into(), "sync".into()]).unwrap();
        let err = args.resolve_with_config(config.clone()).unwrap_err();
        assert!(matches!(
            err,
            RepoResolveError::MissingEntity {
                entity: "labels",
                section: "[github.labels]"
            }
        ));
        assert_eq!(
            err.to_string(),
            "`tools repo labels` needs [github.labels] in tools.toml, which declares none"
        );

        let settings = parse(["settings".into(), "check".into()]).unwrap();
        assert!(matches!(
            settings.resolve_with_config(config.clone()).unwrap_err(),
            RepoResolveError::MissingEntity {
                entity: "settings",
                section: "[github.repository.settings]"
            }
        ));

        let args_all = parse(["sync".into()]).unwrap();
        let err_all = args_all.resolve_with_config(config).unwrap_err();
        assert!(matches!(err_all, RepoResolveError::EmptyConfig));
    }

    #[test]
    fn resolve_filters_selected_entities() {
        let toml_str = r#"
            [github.repository]
            owner = "jaoppb"
            name = "tools"

            [github.repository.settings]
            allow_merge_commit = true
            allow_squash_merge = false
            allow_rebase_merge = false
            delete_branch_on_merge = true
            merge_commit_title = "PR_TITLE"
            merge_commit_message = "PR_BODY"

            [github.labels]
            items = [
                { name = "type:feat", color = "1d76db", description = "Feature" }
            ]
        "#;
        let config: Config = toml::from_str(toml_str).unwrap();

        // `labels sync` leaves the settings out
        let args = parse(["labels".into(), "sync".into()]).unwrap();
        let resolved = args.resolve_with_config(config.clone()).unwrap();
        assert!(spec_of(&resolved, "tools").settings.is_none());
        assert!(spec_of(&resolved, "tools").labels.is_some());
        assert!(spec_of(&resolved, "tools").milestones.is_none());

        // When no filter is passed, configured entities should be Some
        let args_all = parse(["sync".into()]).unwrap();
        let resolved_all = args_all.resolve_with_config(config).unwrap();
        assert!(spec_of(&resolved_all, "tools").settings.is_some());
        assert!(spec_of(&resolved_all, "tools").labels.is_some());
        assert!(spec_of(&resolved_all, "tools").milestones.is_none());
    }

    #[test]
    fn the_project_is_no_longer_a_repo_entity() {
        let failure = parse(["sync".into(), "--project".into()]).expect_err("--project is gone");
        assert!(failure.to_string().contains("--project"));

        let toml_str = r#"
            [github.repository]
            owner = "jaoppb"
            name = "tools"

            [github.project]
            number = 4
            title = "Tools Roadmap"
        "#;
        let config: Config = toml::from_str(toml_str).unwrap();
        let err = parse(["check".into()])
            .unwrap()
            .resolve_with_config(config)
            .unwrap_err();
        assert!(matches!(err, RepoResolveError::EmptyConfig), "{err}");
    }

    #[test]
    fn resolve_filters_rulesets_and_validates_them_against_unselected_settings() {
        let toml_str = r#"
            [github.repository]
            owner = "jaoppb"
            name = "tools"

            [github.repository.settings]
            allow_squash_merge = false

            [[github.rulesets.items]]
            name = "main"
            include = ["~DEFAULT_BRANCH"]
            rules = { pull_request = { allowed_merge_methods = ["merge"] } }
        "#;
        let config: Config = toml::from_str(toml_str).unwrap();
        let args = parse(["rulesets".into(), "check".into()]).unwrap();
        let resolved = args.resolve_with_config(config).unwrap();
        assert!(spec_of(&resolved, "tools").settings.is_none());
        assert_eq!(
            spec_of(&resolved, "tools")
                .rulesets
                .as_ref()
                .map(|rulesets| rulesets.items.len()),
            Some(1)
        );

        let squash: Config =
            toml::from_str(&toml_str.replace(r#"["merge"]"#, r#"["squash"]"#)).unwrap();
        let err = args.resolve_with_config(squash).unwrap_err();
        assert!(
            err.to_string().contains("allow_squash_merge = false"),
            "{err}"
        );

        let bare: Config =
            toml::from_str("[github.repository]\nowner = \"o\"\nname = \"tools\"\n").unwrap();
        assert!(matches!(
            args.resolve_with_config(bare).unwrap_err(),
            RepoResolveError::MissingEntity {
                entity: "rulesets",
                section: "[github.rulesets]"
            }
        ));
    }

    #[test]
    fn resolve_applies_repository_overlay_per_target() {
        let toml_str = r#"
            [github.repository]
            owner = "gatuno-manga"
            name = "web"

            [github.labels]
            items = [{ name = "type:feat", color = "1d76db", description = "Feature" }]

            [github.overrides.web.labels]
            items = [{ name = "area:ssr", color = "2ea44f", description = "SSR" }]
        "#;
        let config: Config = toml::from_str(toml_str).unwrap();

        let args = parse([
            "sync".into(),
            "--repo".into(),
            "web".into(),
            "--repo".into(),
            "api".into(),
        ])
        .unwrap();
        let resolved = args.resolve_with_config(config).unwrap();
        assert_eq!(
            spec_of(&resolved, "web")
                .labels
                .as_ref()
                .unwrap()
                .items
                .len(),
            2
        );
        assert_eq!(
            spec_of(&resolved, "api")
                .labels
                .as_ref()
                .unwrap()
                .items
                .len(),
            1
        );
    }

    #[test]
    fn resolve_accepts_config_defined_only_by_overlays() {
        let toml_str = r#"
            [github.repository]
            owner = "gatuno-manga"
            name = "web"

            [github.overrides.web.labels]
            items = [{ name = "area:ssr", color = "2ea44f", description = "SSR" }]
        "#;
        let config: Config = toml::from_str(toml_str).unwrap();
        let args = parse(["labels".into(), "sync".into()]).unwrap();
        let resolved = args.resolve_with_config(config).unwrap();
        assert_eq!(
            spec_of(&resolved, "web")
                .labels
                .as_ref()
                .unwrap()
                .items
                .len(),
            1
        );
    }

    #[test]
    fn resolve_rejects_duplicate_items_introduced_by_overlay() {
        let toml_str = r#"
            [github.repository]
            owner = "gatuno-manga"
            name = "web"

            [github.overrides.web.labels]
            items = [
                { name = "a", color = "111111", description = "" },
                { name = "a", color = "222222", description = "" },
            ]
        "#;
        let config: Config = toml::from_str(toml_str).unwrap();
        let args = parse(["sync".into()]).unwrap();
        let err = args.resolve_with_config(config).unwrap_err();
        assert!(err.to_string().contains("duplicate item"));
    }

    #[test]
    fn resolve_ignores_overlay_of_untargeted_repo() {
        let toml_str = r#"
            [github.repository]
            owner = "gatuno-manga"
            name = "web"

            [github.labels]
            items = [{ name = "type:feat", color = "1d76db", description = "Feature" }]

            [github.overrides.infra.labels]
            items = [{ name = "area:ci", color = "2ea44f", description = "CI" }]
        "#;
        let config: Config = toml::from_str(toml_str).unwrap();
        let args = parse(["sync".into()]).unwrap();
        let resolved = args.resolve_with_config(config).unwrap();
        assert_eq!(
            spec_of(&resolved, "web")
                .labels
                .as_ref()
                .unwrap()
                .items
                .len(),
            1
        );
    }

    #[test]
    fn resolve_targets_multiple_repos_from_cli() {
        let toml_str = r#"
            [github.repository]
            owner = "jaoppb"
            name = "tools"

            [github.labels]
            items = [{ name = "type:feat", color = "1d76db", description = "Feature" }]
        "#;
        let config: Config = toml::from_str(toml_str).unwrap();

        let args = parse([
            "sync".into(),
            "--repo".into(),
            "web".into(),
            "--repo".into(),
            "api".into(),
        ])
        .unwrap();
        let resolved = args.resolve_with_config(config).unwrap();
        let coords: Vec<_> = resolved
            .target
            .repo_coords()
            .iter()
            .map(|r| (r.owner().to_string(), r.name().to_string()))
            .collect();
        assert_eq!(
            coords,
            vec![
                ("jaoppb".to_string(), "web".to_string()),
                ("jaoppb".to_string(), "api".to_string())
            ]
        );
    }

    #[test]
    fn resolve_targets_single_repo_from_cli() {
        let toml_str = r#"
            [github.repository]
            owner = "jaoppb"
            name = "tools"

            [github.labels]
            items = [{ name = "type:feat", color = "1d76db", description = "Feature" }]
        "#;
        let config: Config = toml::from_str(toml_str).unwrap();

        let args = parse(["sync".into(), "--repo".into(), "web".into()]).unwrap();
        let resolved = args.resolve_with_config(config).unwrap();
        let coords: Vec<_> = resolved
            .target
            .repo_coords()
            .iter()
            .map(|r| (r.owner().to_string(), r.name().to_string()))
            .collect();
        assert_eq!(coords, vec![("jaoppb".to_string(), "web".to_string())]);
    }

    #[test]
    fn resolve_targets_org_and_multiple_repos_from_cli() {
        let toml_str = r#"
            [github.repository]
            owner = "jaoppb"
            name = "tools"

            [github.labels]
            items = [{ name = "type:feat", color = "1d76db", description = "Feature" }]
        "#;
        let config: Config = toml::from_str(toml_str).unwrap();

        let args = parse([
            "sync".into(),
            "--org".into(),
            "gatuno-manga".into(),
            "--repo".into(),
            "web".into(),
            "--repo".into(),
            "api".into(),
        ])
        .unwrap();
        let resolved = args.resolve_with_config(config).unwrap();
        let coords: Vec<_> = resolved
            .target
            .repo_coords()
            .iter()
            .map(|r| (r.owner().to_string(), r.name().to_string()))
            .collect();
        assert_eq!(
            coords,
            vec![
                ("gatuno-manga".to_string(), "web".to_string()),
                ("gatuno-manga".to_string(), "api".to_string())
            ]
        );
    }

    #[test]
    fn resolve_targets_org_with_config_repositories() {
        let toml_str = r#"
            [github.repository]
            owner = "jaoppb"
            name = "tools"

            [github]
            repositories = ["web", "api"]

            [github.labels]
            items = [{ name = "type:feat", color = "1d76db", description = "Feature" }]
        "#;
        let config: Config = toml::from_str(toml_str).unwrap();

        let args = parse(["sync".into(), "--org".into(), "gatuno-manga".into()]).unwrap();
        let resolved = args.resolve_with_config(config).unwrap();
        let coords: Vec<_> = resolved
            .target
            .repo_coords()
            .iter()
            .map(|r| (r.owner().to_string(), r.name().to_string()))
            .collect();
        assert_eq!(
            coords,
            vec![
                ("gatuno-manga".to_string(), "web".to_string()),
                ("gatuno-manga".to_string(), "api".to_string())
            ]
        );
    }

    #[test]
    fn resolve_fails_loud_when_org_provided_without_target_repositories() {
        let toml_str = r#"
            [github.repository]
            owner = "jaoppb"
            name = "tools"

            [github.labels]
            items = [{ name = "type:feat", color = "1d76db", description = "Feature" }]
        "#;
        let config: Config = toml::from_str(toml_str).unwrap();

        let args = parse(["sync".into(), "--org".into(), "gatuno-manga".into()]).unwrap();
        let err = args.resolve_with_config(config).unwrap_err();
        assert!(matches!(err, RepoResolveError::NoRepositoriesForOrg));
        assert_eq!(
            err.to_string(),
            "organization override provided via --org/--owner, but no target repositories specified (pass --repo or define repositories in tools.toml)"
        );

        // Also test with explicit repositories = []
        let toml_empty_repos = r#"
            [github.repository]
            owner = "jaoppb"
            name = "tools"

            [github]
            repositories = []

            [github.labels]
            items = [{ name = "type:feat", color = "1d76db", description = "Feature" }]
        "#;
        let config_empty: Config = toml::from_str(toml_empty_repos).unwrap();
        let err_empty = args.resolve_with_config(config_empty).unwrap_err();
        assert!(matches!(err_empty, RepoResolveError::NoRepositoriesForOrg));
    }

    #[test]
    fn resolve_falls_back_to_config_repository_when_no_overrides() {
        let toml_str = r#"
            [github.repository]
            owner = "jaoppb"
            name = "tools"

            [github.labels]
            items = [{ name = "type:feat", color = "1d76db", description = "Feature" }]
        "#;
        let config: Config = toml::from_str(toml_str).unwrap();

        let args = parse(["sync".into()]).unwrap();
        let resolved = args.resolve_with_config(config).unwrap();
        let coords: Vec<_> = resolved
            .target
            .repo_coords()
            .iter()
            .map(|r| (r.owner().to_string(), r.name().to_string()))
            .collect();
        assert_eq!(coords, vec![("jaoppb".to_string(), "tools".to_string())]);
    }
}
