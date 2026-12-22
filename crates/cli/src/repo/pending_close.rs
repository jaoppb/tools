//! Which milestone's close may be pending: the one of the final release the checkout is at,
//! read from `[release]`, with the title its bump issue is filed under.

use std::path::Path;

use tools_core::adapters::manifest::read_version;
use tools_core::config::Config;
use tools_core::domain::release::Version;
use tools_core::domain::release::issue::{DEFAULT_TITLE, Template, Values, issue_version};
use tools_core::domain::repo::{MilestoneState, PendingClose, RepoSpec};

/// The pending close `check` may accept; `None` without `[release]`, without a closed item in
/// `[github.milestones]`, or when the checkout is not at a final release.
///
/// # Errors
///
/// The reason the `[release]` version cannot be read.
pub fn resolve(cfg: &Config, spec: &RepoSpec, root: &Path) -> Result<Option<PendingClose>, String> {
    let closes = spec.milestones.as_ref().is_some_and(|milestones| {
        milestones
            .items
            .iter()
            .any(|item| item.state == MilestoneState::Closed)
    });
    if !closes {
        return Ok(None);
    }
    let Some(release) = cfg.release().map_err(|error| error.to_string())? else {
        return Ok(None);
    };
    let path = root.join(release.source().file());
    let manifest = std::fs::read_to_string(&path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let version = read_version(release.source(), &manifest)
        .map_err(|error| error.to_string())?
        .version;
    if version.release().is_none_or(|found| found.is_prerelease()) {
        return Ok(None);
    }
    let version = issue_version(&version);
    let milestone = release.tag_for(&version);
    let title = match release.issue() {
        Some(issue) => issue.title().clone(),
        None => Template::new("issue.title", DEFAULT_TITLE).map_err(|error| error.to_string())?,
    };
    let issue_title = title.render(&Values {
        version: version.clone(),
        // The version before the bump is gone from the checkout: a title that uses it is only
        // found by the marker.
        previous: Version::new("{previous}"),
        tag: milestone.clone(),
        milestone: milestone.clone(),
        base: release.bump().base().to_owned(),
    });
    Ok(Some(PendingClose {
        milestone,
        version,
        issue_title,
    }))
}
