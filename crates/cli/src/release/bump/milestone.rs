//! The release's milestone: a final release closes its entry in `[github.milestones]` of the
//! config file in the bump commit, after checking that the live milestone has nothing open; a
//! release candidate changes nothing and only warns about open items. The bump's own `--issue`
//! never counts as an open item.

use std::path::Path;

use tools_core::adapters::github::{GhRepo, Target};
use tools_core::adapters::manifest::milestone::{Closed, close_milestone};
use tools_core::domain::release::Release;
use tools_core::domain::release::bump::Values;

use super::super::{report::Reporter, repository_of_checkout};
use super::Edit;

/// What the bump does about the milestone, decided before anything changes.
#[derive(Debug, Default)]
pub struct Milestone {
    /// The config file with the entry closed, relative to the root.
    pub edit: Option<Edit>,
    /// What to tell the person, already formatted.
    pub notes: Vec<String>,
}

/// The milestone title of the release `values` belongs to, and whether it is a final release;
/// `None` when the version is not a release version.
fn title(release: &Release, values: &Values) -> Option<(String, bool)> {
    let version = values.version.release()?;
    let core = format!("{}.{}.{}", version.major, version.minor, version.patch);
    Some((
        format!("{}{core}", release.tag_prefix()),
        version.rc.is_none(),
    ))
}

impl Milestone {
    /// Checks the milestone for this bump.
    ///
    /// # Errors
    ///
    /// The refusal: a final release whose entry is missing from a declared
    /// `[github.milestones]`, whose live milestone has open items, or whose live state cannot be
    /// read.
    pub fn check(
        release: &Release,
        values: &Values,
        root: &Path,
        config: &Path,
        reporter: &Reporter,
    ) -> Result<Self, String> {
        let Some((title, is_final)) = title(release, values) else {
            return Ok(Self::default());
        };
        let mut found = Self::default();
        let live = live_items(root, &title, values.issue);
        if !is_final {
            match live {
                Ok(Some(items)) if !items.is_empty() => found.notes.push(reporter.warning(&format!(
                    "milestone {title} still has open items (a release candidate leaves it open):\n{}",
                    items.join("\n")
                ))),
                Ok(_) => {}
                Err(error) => found
                    .notes
                    .push(reporter.warning(&format!("cannot read milestone {title}: {error}"))),
            }
            return Ok(found);
        }
        match live.map_err(|error| format!("cannot check the milestone {title}: {error}"))? {
            Some(items) if !items.is_empty() => {
                return Err(format!(
                    "not bumping: milestone {title} still has open items:\n{}\nClose or move them, then bump again.",
                    items.join("\n")
                ));
            }
            Some(_) => {}
            None => found.notes.push(reporter.notice(&format!(
                "milestone {title} does not exist on GitHub: nothing is open"
            ))),
        }
        let name = config.file_name().map_or_else(
            || "tools.toml".to_owned(),
            |name| name.to_string_lossy().into_owned(),
        );
        let text = std::fs::read_to_string(config)
            .map_err(|error| format!("cannot read {}: {error}", config.display()))?;
        match close_milestone(&name, &text, &title).map_err(|error| error.to_string())? {
            Closed::Now(text) => {
                found.notes.push(reporter.notice(&format!(
                    "{name}: closing milestone {title} (run `tools repo milestones sync` after tagging)"
                )));
                found.edit = Some(Edit { file: name, text });
            }
            Closed::Already => found
                .notes
                .push(reporter.notice(&format!("{name}: milestone {title} is already closed"))),
            Closed::NoTable => found.notes.push(reporter.notice(&format!(
                "{name} has no [github.milestones]: no milestone is closed"
            ))),
            Closed::NoEntry => {
                return Err(format!(
                    "{name} declares [github.milestones] but no item titled '{title}': add it (state = \"open\") or the bump cannot close it"
                ));
            }
        }
        Ok(found)
    }
}

/// The open items of the live milestone `title` as `  #n title` lines, without the bump's own
/// issue `own` (a bump issue filed into its release's milestone must not block that release),
/// `None` when the repository has no such milestone.
fn live_items(root: &Path, title: &str, own: Option<u64>) -> Result<Option<Vec<String>>, String> {
    let repository = repository_of_checkout(root)?;
    let (owner, name) = repository
        .split_once('/')
        .ok_or_else(|| format!("'{repository}' is not <owner>/<repo>"))?;
    let found = GhRepo::new(Target::single(owner, name, None))
        .open_items(title)
        .map_err(|error| error.to_string())?;
    Ok(found.map(|milestone| {
        let mut lines: Vec<String> = milestone
            .items
            .iter()
            .filter(|item| Some(item.number) != own)
            .map(|item| format!("  #{} {}", item.number, item.title))
            .collect();
        if milestone.more > 0 {
            lines.push(format!("  ... and {} more", milestone.more));
        }
        lines
    }))
}
