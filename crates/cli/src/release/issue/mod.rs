//! `tools release issue`: files the issue a version bump is made for.
//!
//! The version is read from the manifest at `origin/<base>` (`--base`, else `[release.bump]
//! base`, else `main`) after a fetch, so the command runs from any branch with any tree, and is
//! resolved like `tools release bump` resolves it. A release and its candidates share one issue
//! (the *issue version* is the release core `X.Y.Z`): an open issue holding the marker line, or
//! titled as the rendered title, is reused and only completed (labels, milestone, parent, board
//! card), never edited. A new issue gets the `[release.issue]` title, body (a marker is
//! appended) and labels, the `<tag prefix>X.Y.Z` milestone, the optional parent and a board card.
//!
//! Everything is read and checked before the first write; a failure afterwards names the issue
//! and a rerun completes the rest. `--dry-run` does every read and prints the plan. Outputs (see
//! [`super::report`]): `issue`, `url`, `version`, `tag`, `milestone` and `created`. Exits 0 on
//! success and 2 otherwise.

pub mod cli;

use std::io::Write;
use std::path::{Path, PathBuf};

use tools_core::adapters::git::worktree::Worktree;
use tools_core::adapters::github::parse::{OpenIssue, ParentIssue};
use tools_core::adapters::github::runner::GhRunner;
use tools_core::adapters::github::{GhReleaseIssue, GhRepo, Target};
use tools_core::adapters::manifest::milestone::{Closed, close_milestone};
use tools_core::adapters::manifest::read_version;
use tools_core::config::{load_or_find, resolve_path};
use tools_core::domain::release::bump::Target as Bump;
use tools_core::domain::release::issue::{
    Body, DEFAULT_BODY, Issue, MAINTENANCE_BODY, Template, Values, is_bump_issue, issue_version,
    maintenance_line, with_marker,
};
use tools_core::domain::release::{Release, Version};

use super::report::Reporter;
use super::{REMOTE, repository_of_checkout};
use crate::Exit;
use crate::cli::config_root;
use cli::Arguments;

pub fn run_with(arguments: &Arguments, reporter: &Reporter) -> Result<Exit, Exit> {
    let fail = |message: &dyn ToString| Exit::failed(reporter.error(&message.to_string()));
    let plan = Plan::new(arguments).map_err(|message| fail(&message))?;
    let live = plan.read(reporter).map_err(|message| fail(&message))?;
    let version = plan.values.version.as_str();
    let mut outputs = vec![
        ("version", version.to_owned()),
        ("tag", plan.values.tag.clone()),
        ("milestone", plan.values.milestone.clone()),
    ];
    if let Some(found) = &live.existing {
        outputs.push(("issue", found.number.to_string()));
        outputs.push(("url", found.url.clone()));
        outputs.push(("created", "false".to_owned()));
    }
    if arguments.dry_run() {
        let pairs: Vec<(&str, &str)> = outputs
            .iter()
            .map(|(key, value)| (*key, value.as_str()))
            .collect();
        reporter
            .outputs(&pairs)
            .map_err(|error| fail(&format!("cannot write the outputs: {error}")))?;
        return Ok(Exit::new(plan.describe(&live), 0));
    }
    let say = |line: String| {
        let _ = writeln!(std::io::stderr().lock(), "{line}");
    };
    for note in &live.notes {
        say(note.clone());
    }
    let (number, url, created) = plan
        .write(&live, &say, reporter)
        .map_err(|message| fail(&message))?;
    let number_text = number.to_string();
    outputs.retain(|(key, _)| !matches!(*key, "issue" | "url" | "created"));
    outputs.push(("issue", number_text.clone()));
    outputs.push(("url", url.clone()));
    outputs.push(("created", created.to_string()));
    let pairs: Vec<(&str, &str)> = outputs
        .iter()
        .map(|(key, value)| (*key, value.as_str()))
        .collect();
    reporter
        .outputs(&pairs)
        .map_err(|error| fail(&format!("cannot write the outputs: {error}")))?;
    let rc = if arguments.rc() { " --rc" } else { "" };
    let verb = if created { "Filed" } else { "Reused" };
    Ok(Exit::new(
        reporter.notice(&format!(
            "{verb} #{number} {url} for {} in milestone {}. Next: tools release bump {}{rc} --issue {number}",
            plan.values.tag,
            plan.values.milestone,
            arguments.target()
        )),
        0,
    ))
}

/// Everything decided from the arguments and the configuration, before GitHub is read.
struct Plan {
    release: Release,
    issue: Issue,
    root: PathBuf,
    config: Option<PathBuf>,
    project: Option<u32>,
    base: String,
    parent: Option<u64>,
    /// The version the target resolves to, the one `tools release bump` would write.
    resolved: Version,
    values: Values,
    title: String,
    body: String,
}

/// What GitHub said, and what that means for the run.
struct Live {
    /// The live milestone number.
    milestone: u64,
    /// The other open items of the milestone, as `#n title` lines.
    open_items: Vec<String>,
    parent: Option<ParentIssue>,
    existing: Option<OpenIssue>,
    /// Whether the existing issue already has a board card (always `false` without one).
    card: bool,
    /// What the existing issue lacks, in the order it is completed.
    adds: Vec<Add>,
    notes: Vec<String>,
}

/// One thing a reused issue is missing.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Add {
    Labels(Vec<String>),
    Milestone,
    Parent(u64),
    Card,
}

impl Add {
    fn describe(&self) -> String {
        match self {
            Self::Labels(labels) => labels.join(", "),
            Self::Milestone => "milestone".to_owned(),
            Self::Parent(parent) => format!("parent #{parent}"),
            Self::Card => "board card".to_owned(),
        }
    }
}

impl Plan {
    fn new(arguments: &Arguments) -> Result<Self, String> {
        let loaded = load_or_find(arguments.config()).map_err(|error| error.to_string())?;
        let release = loaded
            .release()
            .map_err(|error| error.to_string())?
            .ok_or_else(|| super::NO_RELEASE.to_owned())?;
        let root = config_root(arguments.config());
        let issue = release
            .issue()
            .cloned()
            .ok_or_else(|| {
                "tools.toml has no [release.issue] table: declare the labels of the bump issue, for example\n\n[release.issue]\nlabels = [\"type:chore\", \"area:tooling\"]"
                    .to_owned()
            })?;
        let parent = match arguments.parent() {
            Some(text) => Some(
                text.parse::<u64>()
                    .ok()
                    .filter(|number| *number > 0 && text.bytes().all(|byte| byte.is_ascii_digit()))
                    .ok_or_else(|| format!("--parent `{text}` is not an issue number"))?,
            ),
            None => issue.parent(),
        };
        let target =
            Bump::parse(arguments.target(), arguments.rc()).map_err(|error| error.to_string())?;
        let base = arguments
            .base()
            .unwrap_or_else(|| release.bump().base())
            .to_owned();
        let git = Worktree::new(&root);
        git.fetch(REMOTE, &base)
            .map_err(|error| error.to_string())?;
        let revision = format!("{REMOTE}/{base}");
        let file = release.source().file();
        let manifest = git
            .show(&revision, file)
            .map_err(|error| error.to_string())?
            .ok_or_else(|| format!("cannot read {file} at {revision}"))?;
        let previous = read_version(release.source(), &manifest)
            .map_err(|error| error.to_string())?
            .version;
        let resolved = target.apply(&previous).map_err(|error| error.to_string())?;
        let tag = release.tag_for(&resolved);
        if git
            .resolve(&format!("refs/tags/{tag}"))
            .map_err(|error| error.to_string())?
            .is_some()
        {
            return Err(format!("tag '{tag}' already exists"));
        }
        let version = issue_version(&resolved);
        let issue_tag = release.tag_for(&version);
        let values = Values {
            milestone: issue_tag.clone(),
            tag: issue_tag,
            version: version.clone(),
            previous,
            base: base.clone(),
        };
        let title = issue.title().render(&values);
        let body = body_text(&issue, &values, &root)?;
        Ok(Self {
            release,
            root,
            config: arguments.config().map(Path::to_path_buf),
            project: loaded.project_number(),
            base,
            parent,
            resolved,
            values,
            title,
            body: with_marker(&body, &version),
            issue,
        })
    }

    fn target(&self) -> Result<Target, String> {
        let repository = repository_of_checkout(&self.root)?;
        let (owner, name) = repository
            .split_once('/')
            .ok_or_else(|| format!("'{repository}' is not <owner>/<repo>"))?;
        Ok(Target::single(owner, name, self.project))
    }

    /// Reads GitHub and checks everything the command needs, writing nothing.
    fn read(&self, reporter: &Reporter) -> Result<Live, String> {
        GhRunner::default()
            .auth_status()
            .map_err(|error| match error {
                tools_core::adapters::github::error::GhError::Missing => {
                    "the GitHub CLI `gh` is required to file the issue".to_owned()
                }
                _ => "`gh` is not authenticated: run `gh auth login` first".to_owned(),
            })?;
        let title = &self.values.milestone;
        self.declared_milestone(title)?;
        let target = self.target()?;
        let found = GhRepo::new(target.clone())
            .open_items(title)
            .map_err(|error| format!("cannot read the milestone {title}: {error}"))?
            .ok_or_else(|| {
                format!(
                    "milestone {title} does not exist on GitHub: create it first (`tools repo milestones sync`)"
                )
            })?;
        if found.closed {
            return Err(format!(
                "milestone {title} is closed: a release is filed into an open milestone"
            ));
        }
        let issues = GhReleaseIssue::new(target);
        let parent = match self.parent {
            Some(number) => {
                let parent = issues
                    .issue(number)
                    .map_err(|error| format!("cannot read the parent #{number}: {error}"))?
                    .filter(|parent| !parent.pull_request)
                    .ok_or_else(|| {
                        format!("the parent #{number} is not an issue of this repository")
                    })?;
                if !parent.open {
                    return Err(format!("the parent #{number} is closed"));
                }
                Some(parent)
            }
            None => None,
        };
        let matching: Vec<OpenIssue> = issues
            .open_issues()
            .map_err(|error| format!("cannot list the open issues: {error}"))?
            .into_iter()
            .filter(|open| {
                is_bump_issue(&self.values.version, &self.title, &open.title, &open.body)
            })
            .collect();
        if matching.len() > 1 {
            let list: Vec<String> = matching
                .iter()
                .map(|open| format!("  #{} {}", open.number, open.title))
                .collect();
            return Err(format!(
                "several open issues are the bump issue of {}: close the extra ones, then run it again\n{}",
                self.values.tag,
                list.join("\n")
            ));
        }
        let mut live = Live {
            milestone: found.number,
            open_items: found
                .items
                .iter()
                .map(|item| format!("  #{} {}", item.number, item.title))
                .chain((found.more > 0).then(|| format!("  ... and {} more", found.more)))
                .collect(),
            parent,
            existing: matching.into_iter().next(),
            card: false,
            adds: Vec::new(),
            notes: Vec::new(),
        };
        if !live.open_items.is_empty() {
            live.notes.push(reporter.notice(&format!(
                "milestone {title} has other open items (the bump refuses to release while they are open):\n{}",
                live.open_items.join("\n")
            )));
        }
        if self.project.is_none() {
            live.notes
                .push(reporter.notice("no [github.project]: no board card is added"));
        }
        if let Some(existing) = live.existing.clone() {
            self.complete(&mut live, &existing, &issues)?;
        }
        Ok(live)
    }

    /// Checks that `[github.milestones]`, when declared, lists the release's milestone open.
    fn declared_milestone(&self, title: &str) -> Result<(), String> {
        let path = resolve_path(self.config.as_deref()).map_err(|error| error.to_string())?;
        let name = path.file_name().map_or_else(
            || "tools.toml".to_owned(),
            |name| name.to_string_lossy().into_owned(),
        );
        let text = std::fs::read_to_string(&path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        match close_milestone(&name, &text, title).map_err(|error| error.to_string())? {
            Closed::NoEntry => Err(format!(
                "{name} declares [github.milestones] but no item titled '{title}': add it (state = \"open\") first"
            )),
            Closed::Already => Err(format!(
                "{name} declares milestone {title} as closed: a release is filed into an open milestone"
            )),
            Closed::Now(_) | Closed::NoTable => Ok(()),
        }
    }

    /// What the reused issue lacks, refusing when it conflicts with the settings.
    fn complete(
        &self,
        live: &mut Live,
        existing: &OpenIssue,
        issues: &GhReleaseIssue,
    ) -> Result<(), String> {
        let number = existing.number;
        if let Some(milestone) = &existing.milestone
            && milestone.number != live.milestone
        {
            return Err(format!(
                "#{number} is in milestone {}, not {}: move it or close it, then run again",
                milestone.title, self.values.milestone
            ));
        }
        if let (Some(have), Some(want)) = (existing.parent, self.parent)
            && have != want
        {
            return Err(format!(
                "#{number} is a sub-issue of #{have}, not of #{want}: fix one of them, then run again"
            ));
        }
        let missing: Vec<String> = self
            .issue
            .labels()
            .iter()
            .filter(|label| !existing.labels.contains(label))
            .cloned()
            .collect();
        if !missing.is_empty() {
            live.adds.push(Add::Labels(missing));
        }
        if existing.milestone.is_none() {
            live.adds.push(Add::Milestone);
        }
        if let (None, Some(want)) = (existing.parent, self.parent) {
            live.adds.push(Add::Parent(want));
        }
        if self.project.is_some() {
            live.card = issues
                .has_card(number)
                .map_err(|error| format!("cannot read the board card of #{number}: {error}"))?;
            if !live.card {
                live.adds.push(Add::Card);
            }
        }
        Ok(())
    }

    fn describe(&self, live: &Live) -> String {
        let line = |name: &str, value: String| format!("{name:<11}{value}");
        let mut lines = vec![
            "Dry run: nothing is filed or changed.".to_owned(),
            line(
                "Version:",
                format!(
                    "{} -> {} (tag {})",
                    self.values.previous,
                    self.resolved,
                    self.release.tag_for(&self.resolved)
                ),
            ),
            line("Base:", self.base.clone()),
            line(
                "Milestone:",
                format!(
                    "{} ({} open items)",
                    self.values.milestone,
                    live.open_items.len()
                ),
            ),
        ];
        lines.extend(live.open_items.iter().cloned());
        lines.push(line("Labels:", self.issue.labels().join(", ")));
        lines.push(line(
            "Parent:",
            self.parent
                .map_or_else(|| "none".to_owned(), |parent| format!("#{parent}")),
        ));
        lines.push(line(
            "Board:",
            match (self.project, live.existing.is_some(), live.card) {
                (None, ..) => "none ([github.project] is not declared)".to_owned(),
                (Some(project), _, true) => format!("project {project} (card present)"),
                (Some(project), ..) => format!("project {project} (card would be added)"),
            },
        ));
        lines.push(line(
            "Issue:",
            match &live.existing {
                None => "would be filed".to_owned(),
                Some(existing) if live.adds.is_empty() => {
                    format!("reuses #{} (nothing to add)", existing.number)
                }
                Some(existing) => format!(
                    "reuses #{} (adds: {})",
                    existing.number,
                    live.adds
                        .iter()
                        .map(Add::describe)
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            },
        ));
        lines.push(line("Title:", self.title.clone()));
        lines.push("Body:".to_owned());
        lines.push(self.body.clone());
        lines.join("\n")
    }

    /// Files or completes the issue; returns its number, address and whether it was filed.
    fn write(
        &self,
        live: &Live,
        say: &dyn Fn(String),
        reporter: &Reporter,
    ) -> Result<(u64, String, bool), String> {
        let issues = GhReleaseIssue::new(self.target()?);
        let (number, url, id, node_id, created) = match &live.existing {
            Some(existing) => (
                existing.number,
                existing.url.clone(),
                existing.id,
                existing.node_id.clone(),
                false,
            ),
            None => {
                let made = issues
                    .create(&self.title, &self.body, self.issue.labels(), live.milestone)
                    .map_err(|error| format!("cannot file the issue: {error}"))?;
                say(reporter.notice(&format!("Filed #{} {}", made.number, made.url)));
                (made.number, made.url, made.id, made.node_id, true)
            }
        };
        let half = |step: &str, error: &dyn ToString| {
            let what = if created { "was filed" } else { "was found" };
            format!(
                "#{number} {url} {what}, but {step} failed: {}. Run the command again to complete it.",
                error.to_string()
            )
        };
        if let Some(Add::Labels(labels)) =
            live.adds.iter().find(|add| matches!(add, Add::Labels(_)))
        {
            issues
                .add_labels(number, labels)
                .map_err(|error| half("adding the labels", &error))?;
            say(reporter.notice(&format!(
                "#{number}: added the labels {}",
                labels.join(", ")
            )));
        }
        if live.adds.contains(&Add::Milestone) {
            issues
                .set_milestone(number, live.milestone)
                .map_err(|error| half("setting the milestone", &error))?;
            say(reporter.notice(&format!(
                "#{number}: set the milestone {}",
                self.values.milestone
            )));
        }
        if let Some(parent) = &live.parent
            && (created || live.adds.contains(&Add::Parent(parent.number)))
        {
            issues
                .link_parent(parent.number, id)
                .map_err(|error| half("linking the parent", &error))?;
            say(reporter.notice(&format!(
                "#{number}: linked to the parent #{}",
                parent.number
            )));
        }
        if self.project.is_some() && (created || live.adds.contains(&Add::Card)) {
            issues
                .add_card(&node_id)
                .map_err(|error| half("adding the board card", &error))?;
            say(reporter.notice(&format!("#{number}: added to the board")));
        }
        Ok((number, url, created))
    }
}

/// The text of the body template: the config's, the file's or the built-in one, rendered.
fn body_text(issue: &Issue, values: &Values, root: &Path) -> Result<String, String> {
    match issue.body() {
        Body::Inline(template) => Ok(template.render(values)),
        Body::File(file) => {
            let path = root.join(file);
            let text = std::fs::read_to_string(&path).map_err(|error| {
                format!("cannot read the issue body {}: {error}", path.display())
            })?;
            Template::new("issue.body_file", text)
                .map(|template| template.render(values))
                .map_err(|error| format!("{file}: {error}"))
        }
        Body::Default => {
            let text = if maintenance_line(&values.base).is_some() {
                MAINTENANCE_BODY
            } else {
                DEFAULT_BODY
            };
            Template::new("issue.body", text)
                .map(|template| template.render(values))
                .map_err(|error| error.to_string())
        }
    }
}
