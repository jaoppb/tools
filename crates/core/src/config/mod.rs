//! Configuration for repository target, repository settings, and the workflow, read from `tools.toml`.

use crate::adapters::github::target::Target;
use crate::domain::architecture::{Architecture, ArchitectureError};
use crate::domain::design::{Design, DesignError};
use crate::domain::project::{FieldKind, ProjectPlanError, ProjectSpec, STATUS_FIELD};
use crate::domain::release::{Release, ReleaseError};
pub use crate::domain::repo::{
    MergeCommitMessage, MergeCommitTitle, MilestoneState, RepoLabel, RepoLabelsOverlay,
    RepoLabelsSpec, RepoMilestone, RepoMilestoneSpec, RepoMilestonesOverlay, RepoMilestonesSpec,
    RepoPlanError, RepoSettings, RepoSpec, Unmanaged,
};
use crate::domain::repo::{RepoRulesetsOverlay, RepoRulesetsSpec};
#[cfg(feature = "review")]
use crate::domain::review::diff::Overrides;
use crate::workflow::{LoadError, Workflow, WorkflowConfig};
pub mod migrate;
mod schema;
#[cfg(feature = "review")]
use schema::ReviewConfig;
use schema::{
    ActionsConfig, ArchitectureConfig, DesignConfig, LabelsConfig, LabelsOverlayConfig,
    MilestonesConfig, MilestonesOverlayConfig, ProjectConfig, ReleaseConfig,
    RepositorySettingsConfig,
};
use schema::{RulesetsConfig, RulesetsOverlayConfig};

use serde::Deserialize;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Repository configuration from `tools.toml`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Config {
    /// GitHub configuration namespace.
    github: GithubConfig,
    /// The `[workflow]` block, when the file has one.
    #[serde(default)]
    workflow: Option<WorkflowConfig>,
    /// The `[actions]` block, when the file has one.
    #[serde(default)]
    actions: Option<ActionsConfig>,
    /// The `[release]` block, when the file has one.
    #[serde(default)]
    release: Option<ReleaseConfig>,
    /// The `[design]` block, when the file has one.
    #[serde(default)]
    design: Option<DesignConfig>,
    /// The `[architecture]` block, when the file has one.
    #[serde(default)]
    architecture: Option<ArchitectureConfig>,
    /// The `[review]` block, when the file has one.
    #[cfg(feature = "review")]
    #[serde(default)]
    review: Option<ReviewConfig>,
}

impl Config {
    /// Creates a Target from this configuration.
    #[must_use]
    pub fn target(&self) -> Target {
        let project = self.github.project.as_ref().and_then(ProjectConfig::number);
        if self.github.repositories.is_empty() {
            Target::single(
                &self.github.repository.owner,
                &self.github.repository.name,
                project,
            )
        } else {
            Target::multi(
                &self.github.repository.owner,
                self.github.repositories.clone(),
                project,
            )
        }
    }

    /// The compiled `[workflow]` block, `None` when the file has none.
    ///
    /// Compiles on every call (milliseconds); call it once and keep the result.
    ///
    /// # Errors
    ///
    /// A [`LoadError`]; a file read by the `load_*` functions has been
    /// validated already, so this only fails for a `Config` built another way.
    pub fn workflow(&self) -> Result<Option<Workflow>, LoadError> {
        self.workflow
            .as_ref()
            .map(|block| block.compile_with_labels(None, Some(&self.declared_labels())))
            .transpose()
    }

    /// The label `tools issues ready` treats as a design task: `[workflow.ready].design_label`,
    /// else `type:design`. It needs no `[workflow]` block.
    #[must_use]
    pub fn design_label(&self) -> String {
        self.workflow.as_ref().map_or_else(
            || crate::workflow::DEFAULT_DESIGN_LABEL.to_owned(),
            |block| block.design_label().to_owned(),
        )
    }

    /// Refuses a `[release.issue]` label that a declared `[github.labels]` does not declare.
    fn check_release_issue_labels(&self) -> Result<(), ReleaseError> {
        let Some(declared) = self.github.labels.as_ref().map(|_| self.declared_labels()) else {
            return Ok(());
        };
        let Some(issue) = self.release.as_ref().and_then(ReleaseConfig::issue) else {
            return Ok(());
        };
        match issue
            .labels()
            .iter()
            .find(|label| !declared.contains(*label))
        {
            Some(label) => Err(ReleaseError::Issue(format!(
                "the label `{label}` is not declared in [github.labels]"
            ))),
            None => Ok(()),
        }
    }

    /// The names of `[github.labels].items`.
    fn declared_labels(&self) -> BTreeSet<String> {
        self.github
            .labels
            .iter()
            .flat_map(|labels| labels.names())
            .map(str::to_owned)
            .collect()
    }

    /// The `[actions]` rules, `None` when the file has no such block.
    #[must_use]
    pub fn actions(&self) -> Option<crate::domain::actions::Rules> {
        self.actions.clone().map(Into::into)
    }

    /// The `[release]` settings, `None` when the file has no such block.
    ///
    /// # Errors
    ///
    /// A [`ReleaseError`]; a file read by the `load_*` functions has been validated already, so
    /// this only fails for a `Config` built another way.
    pub fn release(&self) -> Result<Option<Release>, ReleaseError> {
        self.release.clone().map(Release::try_from).transpose()
    }

    /// The `[architecture]` settings, `None` when the file has no such block.
    ///
    /// # Errors
    ///
    /// An [`ArchitectureError`]; a file read by the `load_*` functions has been validated already,
    /// so this only fails for a `Config` built another way.
    pub fn architecture(&self) -> Result<Option<Architecture>, ArchitectureError> {
        self.architecture
            .clone()
            .map(Architecture::try_from)
            .transpose()
    }

    /// The `[review]` overrides of the built-in file kinds and lens rules, `None` when the file
    /// has no such block.
    #[cfg(feature = "review")]
    #[must_use]
    pub fn review(&self) -> Option<Overrides> {
        self.review.as_ref().map(Overrides::from)
    }

    /// The `[design]` settings, `None` when the file has no such block.
    ///
    /// # Errors
    ///
    /// A [`DesignError`]; a file read by the `load_*` functions has been validated already, so
    /// this only fails for a `Config` built another way.
    pub fn design(&self) -> Result<Option<Design>, DesignError> {
        self.design.clone().map(Design::try_from).transpose()
    }

    /// The legacy-to-canonical label mappings of `[github.labels].migrations`, empty when unset.
    #[must_use]
    pub fn label_migrations(&self) -> std::collections::BTreeMap<String, String> {
        self.github
            .labels
            .as_ref()
            .map(|labels| labels.migrations().clone())
            .unwrap_or_default()
    }

    /// The docs of `[github.labels].docs` whose label block `tools repo check` compares with the
    /// declared labels; empty when unset.
    #[must_use]
    pub fn label_docs(&self) -> &[String] {
        self.github
            .labels
            .as_ref()
            .map_or(&[], |labels| labels.docs())
    }

    /// The repository owner (user or organization).
    #[must_use]
    pub fn owner(&self) -> &str {
        &self.github.repository.owner
    }

    /// The repository name of `[github.repository]`.
    #[must_use]
    pub fn repository_name(&self) -> &str {
        &self.github.repository.name
    }

    /// The multi-repository targets of `[github].repositories`, empty when unset.
    #[must_use]
    pub fn repositories(&self) -> &[String] {
        &self.github.repositories
    }

    /// The project number of `[github.project]`, if set.
    #[must_use]
    pub fn project_number(&self) -> Option<u32> {
        self.github.project.as_ref().and_then(ProjectConfig::number)
    }

    /// The Project settings of `[github.project]`, `None` when it declares no number.
    ///
    /// # Errors
    ///
    /// [`ProjectPlanError`] when settings are declared without a number or are inconsistent; a
    /// file read by the `load_*` functions has been validated already.
    pub fn project(&self) -> Result<Option<ProjectSpec>, ProjectPlanError> {
        let spec = match &self.github.project {
            Some(project) => project.spec()?,
            None => None,
        };
        if let Some(spec) = &spec {
            spec.validate()?;
        }
        Ok(spec)
    }

    /// The `[github.issue_templates]` table, if declared.
    #[must_use]
    pub const fn issue_templates(&self) -> Option<&IssueTemplatesConfig> {
        self.github.issue_templates.as_ref()
    }

    /// Resolves the desired specification for `repo_name`: the shared labels and milestones with
    /// that repository's `[github.overrides.<repo>]` overlay applied on top, if any.
    ///
    /// # Errors
    ///
    /// Returns [`RepoPlanError::Validation`] when an overlay or the rulesets are invalid.
    pub fn spec_for(&self, repo_name: &str) -> Result<RepoSpec, RepoPlanError> {
        let overlay = self.github.overrides.get(repo_name);
        let labels = match overlay.and_then(|o| o.labels.as_ref()) {
            Some(over) => {
                let base = self.github.labels.clone().map(RepoLabelsSpec::from);
                Some(RepoLabelsOverlay::from(over.clone()).apply_to(base.as_ref())?)
            }
            None => self.github.labels.clone().map(RepoLabelsSpec::from),
        };
        let milestones = match overlay.and_then(|o| o.milestones.as_ref()) {
            Some(over) => {
                let base = self.github.milestones.clone().map(RepoMilestonesSpec::from);
                Some(RepoMilestonesOverlay::from(over.clone()).apply_to(base.as_ref())?)
            }
            None => self.github.milestones.clone().map(RepoMilestonesSpec::from),
        };
        let rulesets = match overlay.and_then(|o| o.rulesets.as_ref()) {
            Some(over) => {
                let base = self.github.rulesets.clone().map(RepoRulesetsSpec::from);
                Some(RepoRulesetsOverlay::from(over.clone()).apply_to(base.as_ref())?)
            }
            None => self.github.rulesets.clone().map(RepoRulesetsSpec::from),
        };
        let spec = RepoSpec::new(
            self.github
                .repository
                .settings
                .clone()
                .map(RepoSettings::from),
            labels,
            milestones,
        )
        .with_rulesets(rulesets);
        // Rulesets are validated on the whole spec, before a scope flag can drop the settings.
        if let Some(rulesets) = spec.rulesets.as_ref() {
            rulesets.validate(spec.settings.as_ref())?;
        }
        Ok(spec)
    }
}

/// Per-repository overlay of the shared labels and milestones, from `[github.overrides.<repo>]`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RepoOverrideConfig {
    /// Labels overlay.
    #[serde(default)]
    labels: Option<LabelsOverlayConfig>,
    /// Milestones overlay.
    #[serde(default)]
    milestones: Option<MilestonesOverlayConfig>,
    /// Rulesets overlay.
    #[serde(default)]
    rulesets: Option<RulesetsOverlayConfig>,
}

/// GitHub configuration namespace.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct GithubConfig {
    /// Repository coordinates and settings.
    repository: RepositoryConfig,
    /// Multi-repository targets, if configured.
    #[serde(default)]
    repositories: Vec<String>,
    /// Project coordinates, if used.
    #[serde(default)]
    project: Option<ProjectConfig>,
    /// Repository labels configuration.
    #[serde(default)]
    labels: Option<LabelsConfig>,
    /// Repository milestones configuration.
    #[serde(default)]
    milestones: Option<MilestonesConfig>,
    /// Repository rulesets configuration.
    #[serde(default)]
    rulesets: Option<RulesetsConfig>,
    /// Per-repository label and milestone overlays, keyed by repository name.
    #[serde(default)]
    overrides: std::collections::BTreeMap<String, RepoOverrideConfig>,
    /// The issue templates and the labels they apply, if declared.
    #[serde(default)]
    issue_templates: Option<IssueTemplatesConfig>,
}

/// The `[github.issue_templates]` table: which template applies which label.
///
/// `tools repo check` compares it with `.github/ISSUE_TEMPLATE/` offline.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IssueTemplatesConfig {
    /// Whether every template file must have an entry (and so a linked label).
    #[serde(default = "default_require_label")]
    pub require_label: bool,
    /// The declared templates.
    #[serde(default)]
    pub items: Vec<IssueTemplate>,
}

const fn default_require_label() -> bool {
    true
}

/// One issue template: its file, the single label it applies, and its title prefix.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IssueTemplate {
    /// File name inside `.github/ISSUE_TEMPLATE/`.
    pub file: String,
    /// The label the template applies; it must be declared in `[github.labels]`.
    pub label: String,
    /// What the template `title:` must start with.
    pub title: String,
}

/// Repository coordinates and optional settings.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RepositoryConfig {
    /// Repository owner (user or organization).
    owner: String,
    /// Repository name.
    #[serde(alias = "repository")]
    name: String,
    /// Target repository settings.
    #[serde(default)]
    settings: Option<RepositorySettingsConfig>,
}

/// How loading the configuration can fail.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    /// Reading the configuration file failed.
    #[error("failed to read config file at {path}: {source}")]
    Io {
        /// File path.
        path: PathBuf,
        /// Underlying IO error.
        #[source]
        source: std::io::Error,
    },
    /// Parsing the configuration failed.
    #[error("failed to parse config file at {path}: {source}")]
    Parse {
        /// File path.
        path: PathBuf,
        /// Underlying TOML parse error.
        #[source]
        source: toml::de::Error,
    },
    /// The `[workflow]` block is invalid.
    #[error("invalid [workflow] block in {path}: {source}")]
    Workflow {
        /// File path.
        path: PathBuf,
        /// What is wrong, with its line and column.
        #[source]
        source: Box<LoadError>,
    },
    /// The `[release]` block is invalid.
    #[error("invalid [release] block in {path}: {source}")]
    Release {
        /// File path.
        path: PathBuf,
        /// What is wrong.
        #[source]
        source: ReleaseError,
    },
    /// The `[design]` block is invalid.
    #[error("invalid [design] block in {path}: {source}")]
    Design {
        /// File path.
        path: PathBuf,
        /// What is wrong.
        #[source]
        source: DesignError,
    },
    /// The `[architecture]` block is invalid.
    #[error("invalid [architecture] block in {path}: {source}")]
    Architecture {
        /// File path.
        path: PathBuf,
        /// What is wrong.
        #[source]
        source: ArchitectureError,
    },
    /// The `[github.project]` block is invalid, or disagrees with `[workflow]`.
    #[error("invalid [github.project] block in {path}: {message}")]
    Project {
        /// File path.
        path: PathBuf,
        /// What is wrong.
        message: String,
    },
    /// A key that no longer exists is still set.
    #[error(
        "{path}: `prune_unmanaged` in [{table}] was removed; set `unmanaged = \"prune\"` (was true) or `unmanaged = \"warn\"` (was false)"
    )]
    RemovedPruneUnmanaged {
        /// File path.
        path: PathBuf,
        /// The table that still sets it, for example `github.labels`.
        table: String,
    },
    /// The removed `[github.project.status_mapping]` is still set.
    #[error(
        "{path}: [github.project.status_mapping] was removed; a renamed board column is a `column` alias in [workflow].statuses. Run `tools config migrate` to rewrite the file"
    )]
    RemovedStatusMapping {
        /// File path.
        path: PathBuf,
    },
    /// The removed `[github.issues.rules]` is still set.
    #[error(
        "{path}: [github.issues.rules] was removed; the audit runs the [[workflow.audit]] rules of [workflow]. Run `tools config migrate` to rewrite the file"
    )]
    RemovedIssuesRules {
        /// File path.
        path: PathBuf,
    },
    /// `tools.toml` was not found.
    #[error("tools.toml not found in current directory or any parent")]
    NotFound,
}

/// Searches for `tools.toml` in `start_dir` and its parent directories.
#[must_use]
pub fn find_config(start_dir: &Path) -> Option<PathBuf> {
    let mut current = Some(start_dir);
    while let Some(dir) = current {
        let candidate = dir.join("tools.toml");
        if candidate.is_file() {
            return Some(candidate);
        }
        current = dir.parent();
    }
    None
}

/// Loads and parses configuration from a string.
///
/// # Errors
///
/// Returns [`ConfigError`] if parsing fails.
pub fn load_from_str(contents: &str) -> Result<Config, ConfigError> {
    parse(contents, Path::new("<memory>"))
}

/// Parses `contents` and validates its `[workflow]` and `[release]` blocks.
fn parse(contents: &str, path: &Path) -> Result<Config, ConfigError> {
    reject_prune_unmanaged(contents, path)?;
    reject_status_mapping(contents, path)?;
    reject_issues_rules(contents, path)?;
    let config: Config = toml::from_str(contents).map_err(|source| ConfigError::Parse {
        path: path.to_path_buf(),
        source,
    })?;
    let workflow = match &config.workflow {
        Some(block) => Some(
            block
                .compile_with_labels(Some(contents), Some(&config.declared_labels()))
                .map_err(|source| ConfigError::Workflow {
                    path: path.to_path_buf(),
                    source: Box::new(source),
                })?,
        ),
        None => None,
    };
    let project = |message: String| ConfigError::Project {
        path: path.to_path_buf(),
        message,
    };
    if let Some(spec) = config
        .project()
        .map_err(|error| project(error.to_string()))?
    {
        check_project(&spec, workflow.as_ref()).map_err(project)?;
    }
    config
        .release()
        .and_then(|_| config.check_release_issue_labels())
        .map_err(|source| ConfigError::Release {
            path: path.to_path_buf(),
            source,
        })?;
    config.design().map_err(|source| ConfigError::Design {
        path: path.to_path_buf(),
        source,
    })?;
    config
        .architecture()
        .map_err(|source| ConfigError::Architecture {
            path: path.to_path_buf(),
            source,
        })?;
    Ok(config)
}

/// The fields the workflow engine reads, with the kind the GitHub adapter reads them as.
const ENGINE_FIELDS: [(&str, FieldKind); 2] = [
    ("Priority", FieldKind::SingleSelect),
    ("Effort", FieldKind::Number),
];

/// Ties the declared Project fields to the workflow: the Status options hold every board column
/// of `[workflow].statuses`, and once fields are declared, every field the workflow reads is.
fn check_project(spec: &ProjectSpec, workflow: Option<&Workflow>) -> Result<(), String> {
    for (name, kind) in ENGINE_FIELDS {
        if let Some(field) = spec.field(name)
            && field.kind != kind
        {
            return Err(format!(
                "field '{name}' is read as {kind} by the workflow engine but declared {}",
                field.kind
            ));
        }
    }
    let Some(workflow) = workflow else {
        return Ok(());
    };
    if let Some(status) = spec.field(STATUS_FIELD) {
        let missing: Vec<&str> = workflow
            .statuses()
            .columns()
            .filter(|column| !status.options.iter().any(|option| option.name == *column))
            .collect();
        if !missing.is_empty() {
            return Err(format!(
                "field '{STATUS_FIELD}' lacks the option(s) {} that [workflow].statuses moves cards to",
                quoted(&missing)
            ));
        }
    }
    if spec.fields.is_empty() {
        return Ok(());
    }
    if spec.field(STATUS_FIELD).is_none() {
        return Err(format!(
            "[[github.project.fields]] must declare '{STATUS_FIELD}', the field [workflow] reads and writes"
        ));
    }
    let reads = workflow.field_reads();
    let undeclared: Vec<&str> = reads
        .iter()
        .map(String::as_str)
        .filter(|name| spec.field(name).is_none())
        .collect();
    if undeclared.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "[[github.project.fields]] must declare {}, read by [workflow] as issue.fields",
            quoted(&undeclared)
        ))
    }
}

fn quoted(names: &[&str]) -> String {
    names
        .iter()
        .map(|name| format!("'{name}'"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Fails, naming `tools config migrate`, when the removed `[github.project.status_mapping]` is
/// still set.
fn reject_status_mapping(contents: &str, path: &Path) -> Result<(), ConfigError> {
    let set = contents.parse::<toml::Table>().ok().is_some_and(|root| {
        root.get("github")
            .and_then(|github| github.get("project"))
            .is_some_and(|project| project.get("status_mapping").is_some())
    });
    if set {
        Err(ConfigError::RemovedStatusMapping {
            path: path.to_path_buf(),
        })
    } else {
        Ok(())
    }
}

/// Fails, naming `tools config migrate`, when the removed `[github.issues.rules]` is still set.
fn reject_issues_rules(contents: &str, path: &Path) -> Result<(), ConfigError> {
    let set = contents.parse::<toml::Table>().ok().is_some_and(|root| {
        root.get("github")
            .and_then(|github| github.get("issues"))
            .is_some_and(|issues| issues.get("rules").is_some())
    });
    if set {
        Err(ConfigError::RemovedIssuesRules {
            path: path.to_path_buf(),
        })
    } else {
        Ok(())
    }
}

/// Fails with a message naming the replacement when a table still sets the removed
/// `prune_unmanaged`, which the strict tables would otherwise report as an unknown field.
fn reject_prune_unmanaged(contents: &str, path: &Path) -> Result<(), ConfigError> {
    let Ok(root) = contents.parse::<toml::Table>() else {
        return Ok(()); // the typed parse reports the syntax error
    };
    let Some(github) = root.get("github").and_then(toml::Value::as_table) else {
        return Ok(());
    };
    let mut tables: Vec<(String, &toml::Table)> = Vec::new();
    for kind in ["labels", "milestones"] {
        if let Some(table) = github.get(kind).and_then(toml::Value::as_table) {
            tables.push((format!("github.{kind}"), table));
        }
        for (repo, over) in github
            .get("overrides")
            .and_then(toml::Value::as_table)
            .into_iter()
            .flatten()
        {
            if let Some(table) = over.get(kind).and_then(toml::Value::as_table) {
                tables.push((format!("github.overrides.{repo}.{kind}"), table));
            }
        }
    }
    match tables
        .into_iter()
        .find(|(_, table)| table.contains_key("prune_unmanaged"))
    {
        Some((table, _)) => Err(ConfigError::RemovedPruneUnmanaged {
            path: path.to_path_buf(),
            table,
        }),
        None => Ok(()),
    }
}

/// Loads and parses configuration from the given file path.
///
/// # Errors
///
/// Returns [`ConfigError`] if the file cannot be read or parsed.
pub fn load_from_path(path: &Path) -> Result<Config, ConfigError> {
    let contents = std::fs::read_to_string(path).map_err(|source| ConfigError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    parse(&contents, path)
}

/// Loads configuration from an explicit path or searches upwards from the current directory.
///
/// # Errors
///
/// Returns [`ConfigError`] if not found or if reading/parsing fails.
pub fn load_or_find(explicit_path: Option<&Path>) -> Result<Config, ConfigError> {
    if let Some(path) = explicit_path {
        load_from_path(path)
    } else {
        let cwd = std::env::current_dir().map_err(|source| ConfigError::Io {
            path: PathBuf::from("."),
            source,
        })?;
        if let Some(found) = find_config(&cwd) {
            load_from_path(&found)
        } else {
            Err(ConfigError::NotFound)
        }
    }
}

/// The path of the `tools.toml` [`load_or_find`] reads.
///
/// # Errors
///
/// [`ConfigError::NotFound`] when there is none, [`ConfigError::Io`] when the working directory
/// cannot be read.
pub fn resolve_path(explicit_path: Option<&Path>) -> Result<PathBuf, ConfigError> {
    if let Some(path) = explicit_path {
        return Ok(path.to_path_buf());
    }
    let cwd = std::env::current_dir().map_err(|source| ConfigError::Io {
        path: PathBuf::from("."),
        source,
    })?;
    find_config(&cwd).ok_or(ConfigError::NotFound)
}

/// Writes `number = <number>` as the first key of `[github.project]` in `contents`, leaving
/// everything else, comments included, as it was.
///
/// # Errors
///
/// A message when `contents` is not TOML or has no `[github.project]` table.
pub fn with_project_number(contents: &str, number: u32) -> Result<String, String> {
    let mut document: toml_edit::DocumentMut = contents
        .parse()
        .map_err(|error: toml_edit::TomlError| error.to_string())?;
    let project = document
        .get_mut("github")
        .and_then(|github| github.get_mut("project"))
        .ok_or("there is no [github.project] table")?;
    let table = project
        .as_table_like_mut()
        .ok_or("[github.project] is not a table")?;
    table.insert("number", toml_edit::value(i64::from(number)));
    if let Some(table) = project.as_table_mut() {
        table.sort_values_by(|left, _, right, _| (*right == "number").cmp(&(*left == "number")));
    }
    Ok(document.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_project_number_becomes_the_first_key_and_comments_survive() {
        let toml = "[github.repository]\nowner = \"o\"\nname = \"n\"\n\n# The Project.\n[github.project]\ntitle = \"Tools\" # name\nvisibility = \"public\"\n\n[[github.project.fields]]\nname = \"Status\"\nkind = \"single_select\"\n";
        let written = with_project_number(toml, 7).expect("written");
        assert_eq!(
            written,
            toml.replace("[github.project]\n", "[github.project]\nnumber = 7\n")
        );
        assert!(with_project_number("[github.repository]\n", 7).is_err());
    }

    #[test]
    fn the_release_block_is_optional_and_validated_at_load() {
        let base = "[github.repository]\nowner = \"o\"\nname = \"n\"\n";
        assert_eq!(load_from_str(base).unwrap().release(), Ok(None));
        let release = load_from_str(&format!(
            "{base}[release.version]\nsource = \"builtin:pnpm\"\n"
        ))
        .unwrap()
        .release()
        .unwrap()
        .expect("declared");
        assert_eq!(release.tag_prefix(), "v");
        assert_eq!(release.source().file(), "package.json");
        let invalid = load_from_str(&format!("{base}[release.version]\nformat = \"toml\"\n"));
        assert!(
            matches!(invalid, Err(ConfigError::Release { .. })),
            "{invalid:?}"
        );
    }

    #[test]
    fn a_release_issue_label_must_be_declared_when_labels_are() {
        let base = "[github.repository]\nowner = \"o\"\nname = \"n\"\n[release.version]\nsource = \"builtin:cargo\"\n";
        let issue = |label: &str| format!("[release.issue]\nlabels = [\"{label}\"]\n");
        let labels = "[github.labels]\nitems = [{ name = \"type:chore\", color = \"ffffff\", description = \"c\" }]\n";
        assert!(load_from_str(&format!("{base}{}", issue("anything"))).is_ok());
        assert!(load_from_str(&format!("{labels}{base}{}", issue("type:chore"))).is_ok());
        let refused = load_from_str(&format!("{labels}{base}{}", issue("area:tooling")));
        assert!(
            matches!(&refused, Err(ConfigError::Release { source, .. }) if source.to_string().contains("area:tooling")),
            "{refused:?}"
        );
    }

    #[test]
    fn issue_templates_default_to_requiring_a_label() {
        let config: Config = toml::from_str(
            r#"
            [github.repository]
            owner = "o"
            name = "n"

            [github.issue_templates]
            items = [{ file = "feat.yml", label = "type:feat", title = "feat: " }]
            "#,
        )
        .unwrap();
        let templates = config.github.issue_templates.unwrap();
        assert!(templates.require_label);
        assert_eq!(templates.items[0].file, "feat.yml");
    }

    #[test]
    fn parses_domain_based_config() {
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

            [github.project]
            number = 4
        "#;
        let config: Config = toml::from_str(toml_str).expect("should parse");
        let target = config.target();
        assert_eq!(target.owner(), "jaoppb");
        assert_eq!(target.repository(), "tools");
        assert_eq!(target.project(), Some(4));

        let settings = config
            .spec_for("tools")
            .unwrap()
            .settings
            .expect("settings should exist");
        assert!(settings.allow_merge_commit);
        assert!(!settings.allow_squash_merge);
        assert!(!settings.allow_rebase_merge);
        assert!(settings.delete_branch_on_merge);
        assert_eq!(settings.merge_commit_title, MergeCommitTitle::PrTitle);
        assert_eq!(settings.merge_commit_message, MergeCommitMessage::PrBody);
    }

    #[test]
    fn parses_labels_and_milestones_config() {
        let toml_str = r##"
            [github.repository]
            owner = "jaoppb"
            name = "tools"

            [github.labels]
            deprecated = ["bug", "epic"]
            unmanaged = "prune"
            items = [
                { name = "type:feat", color = "#1D76DB", description = "New feature" },
                { name = "type:fix", color = "d73a4a", description = "Bug fix" }
            ]

            [github.milestones]
            deprecated = ["v0.9"]
            items = [
                { title = "v0", description = "Bootstrap" },
                { title = "v1", description = "Stable", state = "closed" }
            ]
        "##;
        let config: Config = toml::from_str(toml_str).expect("should parse");
        let labels = config
            .spec_for("tools")
            .unwrap()
            .labels
            .expect("labels should exist");
        assert_eq!(labels.deprecated, vec!["bug", "epic"]);
        assert_eq!(labels.unmanaged, Unmanaged::Prune);
        assert_eq!(labels.items.len(), 2);
        assert_eq!(labels.items[0].name, "type:feat");
        assert_eq!(labels.items[0].color, "1d76db"); // normalized: no # and lowercase
        assert_eq!(labels.items[0].description, "New feature");

        let milestones = config
            .spec_for("tools")
            .unwrap()
            .milestones
            .expect("milestones should exist");
        assert_eq!(milestones.deprecated, vec!["v0.9"]);
        assert_eq!(milestones.items.len(), 2);
        assert_eq!(milestones.items[0].title, "v0");
        assert_eq!(milestones.items[0].description, "Bootstrap");
        assert_eq!(milestones.items[0].state, MilestoneState::Open); // default open
        assert_eq!(milestones.items[1].title, "v1");
        assert_eq!(milestones.items[1].description, "Stable");
        assert_eq!(milestones.items[1].state, MilestoneState::Closed);
    }

    #[test]
    fn parses_renames_and_project_title_config() {
        let toml_str = r#"
            [github.repository]
            owner = "jaoppb"
            name = "tools"

            [github.project]
            number = 4
            title = "Tools Roadmap"

            [github.labels]
            renames = { "enhancement" = "type:feat" }
            items = [
                { name = "type:feat", color = "1d76db", description = "Feature" }
            ]

            [github.milestones]
            renames = { "v0.9" = "v1" }
            items = [
                { title = "v1", description = "Release" }
            ]
        "#;
        let config: Config = toml::from_str(toml_str).expect("should parse");
        let project = config
            .project()
            .expect("valid")
            .expect("project should exist");
        assert_eq!(project.number, Some(4));
        assert_eq!(project.title.as_deref(), Some("Tools Roadmap"));

        let labels = config
            .spec_for("tools")
            .unwrap()
            .labels
            .expect("labels should exist");
        assert_eq!(
            labels.renames.get("enhancement"),
            Some(&"type:feat".to_string())
        );

        let milestones = config
            .spec_for("tools")
            .unwrap()
            .milestones
            .expect("milestones should exist");
        assert_eq!(milestones.renames.get("v0.9"), Some(&"v1".to_string()));
    }

    #[test]
    fn parses_multi_repo_target_config() {
        let toml_str = r#"
            [github.repository]
            owner = "jaoppb"
            name = "tools"

            [github]
            repositories = ["tools", "web", "api"]

            [github.project]
            number = 4
        "#;
        let config: Config = toml::from_str(toml_str).expect("should parse");
        let target = config.target();
        assert_eq!(target.repos().len(), 3);
        assert_eq!(target.owner(), "jaoppb");
        assert_eq!(target.project(), Some(4));
        assert!(target.contains_repo("tools"));
        assert!(target.contains_repo("web"));
        assert!(target.contains_repo("api"));
        assert!(!target.contains_repo("other"));
    }

    #[test]
    fn parses_label_migrations_config() {
        let toml_str = r#"
            [github.repository]
            owner = "gatuno-manga"
            name = "web"

            [github.labels]
            migrations = { "legacy-bug" = "type:fix", "ui" = "area:web" }
        "#;
        let config: Config = toml::from_str(toml_str).expect("should parse");
        let labels = config
            .spec_for("web")
            .unwrap()
            .labels
            .expect("labels config exists");
        assert_eq!(
            labels.migrations.get("legacy-bug"),
            Some(&"type:fix".to_string())
        );
        assert_eq!(labels.migrations.len(), 2);
        assert_eq!(labels.migrations.get("ui"), Some(&"area:web".to_string()));
        assert!(!labels.migrations.contains_key("bug"));
    }

    #[test]
    fn removed_issues_rules_fail_naming_the_migration() {
        for body in ["cycle = true", "", "area_prefixes = ['area:']"] {
            let toml = format!(
                "[github.repository]\nowner = 'o'\nname = 'n'\n[github.issues.rules]\n{body}\n"
            );
            let message = load_from_str(&toml).unwrap_err().to_string();
            assert!(
                message.contains("[github.issues.rules] was removed"),
                "{message}"
            );
            assert!(message.contains("tools config migrate"), "{message}");
        }
    }

    #[test]
    fn spec_for_applies_repository_overlay() {
        let toml_str = r##"
            [github.repository]
            owner = "gatuno-manga"
            name = "web"

            [github]
            repositories = ["web", "api"]

            [github.labels]
            unmanaged = "prune"
            items = [{ name = "type:feat", color = "1d76db", description = "Feature" }]

            [github.overrides.web.labels]
            unmanaged = "error"
            items = [{ name = "area:ssr", color = "2ea44f", description = "SSR" }]

            [github.overrides.infra.milestones]
            items = [{ title = "v1", description = "Infra" }]
        "##;
        let config: Config = toml::from_str(toml_str).expect("should parse");
        let web = config.spec_for("web").unwrap();
        let web_labels = web.labels.expect("labels");
        assert_eq!(web_labels.items.len(), 2);
        assert_eq!(web_labels.unmanaged, Unmanaged::Error);

        let api = config.spec_for("api").unwrap();
        let api_labels = api.labels.expect("labels");
        assert_eq!(api_labels.items.len(), 1);
        assert_eq!(api_labels.unmanaged, Unmanaged::Prune);
        assert!(api.milestones.is_none());

        let infra = config.spec_for("infra").unwrap();
        assert_eq!(infra.milestones.expect("milestones").items.len(), 1);
    }

    #[test]
    fn overlay_rejects_unknown_keys() {
        let toml_str = r#"
            [github.repository]
            owner = "o"
            name = "web"

            [github.overrides.web.labels]
            prune_unmanged = true
        "#;
        assert!(toml::from_str::<Config>(toml_str).is_err());
    }

    #[test]
    fn removed_prune_unmanaged_fails_naming_the_replacement() {
        for table in [
            "github.labels",
            "github.milestones",
            "github.overrides.web.labels",
            "github.overrides.web.milestones",
        ] {
            let toml = format!(
                "[github.repository]\nowner = \"o\"\nname = \"r\"\n\n[{table}]\nprune_unmanaged = true\n"
            );
            let message = load_from_str(&toml).unwrap_err().to_string();
            assert!(message.contains("prune_unmanaged"), "{message}");
            assert!(message.contains(&format!("[{table}]")), "{message}");
            assert!(message.contains("unmanaged = \"prune\""), "{message}");
        }
    }

    #[test]
    fn unmanaged_defaults_differ_per_kind() {
        let config = load_from_str(
            "[github.repository]\nowner = \"o\"\nname = \"r\"\n\n[github.labels]\nitems = []\n\n[github.milestones]\nitems = []\n",
        )
        .unwrap();
        assert_eq!(
            config.spec_for("r").unwrap().labels.unwrap().unmanaged,
            Unmanaged::Warn
        );
        assert_eq!(
            config.spec_for("r").unwrap().milestones.unwrap().unmanaged,
            Unmanaged::Error
        );
    }

    #[test]
    fn spec_for_resolves_rulesets_with_overlay_and_validates_merge_methods() {
        let base = r#"
            [github.repository]
            owner = "o"
            name = "web"

            [github.repository.settings]
            allow_merge_commit = true

            [[github.rulesets.items]]
            name = "main"
            include = ["~DEFAULT_BRANCH"]
            rules = { pull_request = { allowed_merge_methods = ["merge"] } }

            [github.overrides.api.rulesets]
            unmanaged = "error"
            items = [{ name = "release", include = ["refs/heads/release/*"] }]
        "#;
        let config = load_from_str(base).unwrap();
        let web = config.spec_for("web").unwrap().rulesets.expect("rulesets");
        assert_eq!(web.unmanaged, Unmanaged::Warn);
        assert_eq!(web.items.len(), 1);
        let api = config.spec_for("api").unwrap().rulesets.expect("rulesets");
        assert_eq!(api.unmanaged, Unmanaged::Error);
        assert_eq!(api.items.len(), 2);

        let squash = load_from_str(&base.replace(r#"["merge"]"#, r#"["squash"]"#)).unwrap();
        let message = squash.spec_for("web").unwrap_err().to_string();
        assert!(message.contains("allow_squash_merge = false"), "{message}");
    }

    const PROJECT_HEAD: &str = "[github.repository]\nowner = \"o\"\nname = \"n\"\n\n[workflow]\nextends = \"builtin:cosmo\"\n\n[github.project]\nnumber = 10\n";

    fn project_error(tail: &str) -> String {
        match load_from_str(&format!("{PROJECT_HEAD}{tail}")) {
            Err(ConfigError::Project { message, .. }) => message,
            other => panic!("expected a project error, got {other:?}"),
        }
    }

    const COSMO_FIELDS: &str = "[[github.project.fields]]\nname = \"Status\"\nkind = \"single_select\"\noptions = [\"Backlog\", \"Ready\", \"In progress\", \"In review\", \"Done\", \"Triage\"]\n\n[[github.project.fields]]\nname = \"Priority\"\nkind = \"single_select\"\noptions = [\"P0\"]\n\n[[github.project.fields]]\nname = \"Effort\"\nkind = \"number\"\n";

    #[test]
    fn project_fields_covering_the_workflow_load() {
        let config = load_from_str(&format!("{PROJECT_HEAD}{COSMO_FIELDS}")).expect("valid");
        assert_eq!(
            config.project().expect("valid").expect("set").fields.len(),
            3
        );
        load_from_str(PROJECT_HEAD).expect("a bare number checks nothing");
    }

    #[test]
    fn the_status_field_must_hold_every_board_column() {
        let message = project_error(
            "[[github.project.fields]]\nname = \"Status\"\nkind = \"single_select\"\noptions = [\"Backlog\", \"Done\"]\n",
        );
        assert!(
            message.contains("'Ready', 'In progress', 'In review'"),
            "{message}"
        );
    }

    #[test]
    fn a_status_alias_is_the_option_the_field_must_hold() {
        let config = format!(
            "[github.repository]\nowner = \"o\"\nname = \"n\"\n\n[workflow]\nextends = \"builtin:tools\"\nstatuses = [\"Backlog\", {{ name = \"Ready\", column = \"Todo\" }}, \"In progress\", \"In review\", \"Done\"]\n\n[github.project]\nnumber = 10\n\n[[github.project.fields]]\nname = \"Status\"\nkind = \"single_select\"\noptions = [\"Backlog\", \"Todo\", \"In progress\", \"In review\", \"Done\"]\n"
        );
        load_from_str(&config).expect("the alias column is the option");
        let wrong = config.replace(
            "options = [\"Backlog\", \"Todo\"",
            "options = [\"Backlog\", \"Ready\"",
        );
        let Err(ConfigError::Project { message, .. }) = load_from_str(&wrong) else {
            panic!("expected a project error");
        };
        assert!(message.contains("'Todo'"), "{message}");
    }

    #[test]
    fn declared_fields_must_include_status_and_what_the_workflow_reads() {
        let message =
            project_error("[[github.project.fields]]\nname = \"Effort\"\nkind = \"number\"\n");
        assert!(message.contains("must declare 'Status'"), "{message}");
        let without_priority = COSMO_FIELDS.replace("name = \"Priority\"", "name = \"Size\"");
        let message = project_error(&without_priority);
        assert!(message.contains("must declare 'Priority'"), "{message}");
    }

    #[test]
    fn engine_fields_must_have_the_kind_the_engine_reads() {
        let message = project_error(&COSMO_FIELDS.replace(
            "name = \"Effort\"\nkind = \"number\"",
            "name = \"Effort\"\nkind = \"text\"",
        ));
        assert!(
            message.contains("'Effort' is read as number by the workflow engine but declared text"),
            "{message}"
        );
    }

    #[test]
    fn project_settings_without_a_number_load_and_leave_the_target_without_a_project() {
        let config = load_from_str(
            "[github.repository]\nowner = \"o\"\nname = \"n\"\n\n[github.project]\ntitle = \"T\"\n",
        )
        .expect("a Project to create is a valid declaration");
        assert_eq!(config.target().project(), None);
        assert_eq!(
            config.project().expect("valid").expect("declared").number,
            None
        );
    }
}
