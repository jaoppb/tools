//! Rotating a Keep a Changelog file: the `Unreleased` section moves under a new version heading,
//! and the compare links follow.
//!
//! The file needs a `## [Unreleased]` heading, no `TODO(bump)` marker under it, no section for
//! the new version yet, and an `[Unreleased]: <url>/compare/<prefix><previous>...HEAD` link,
//! where `<previous>` is a release version (`X.Y.Z` or `X.Y.Z-rc.N`). Rotating leaves an empty
//! `Unreleased` on top, adds `## [<version>] - <date>` under it, points `[Unreleased]` at the new
//! tag and adds a `[<version>]` link comparing from the tag before it.
//!
//! A release candidate (`X.Y.Z-rc.N`) rotates like any version, so its link compares from the
//! newest tag (the previous release, or the previous candidate). The final release `X.Y.Z` of
//! release candidates folds every `## [X.Y.Z-rc.N]` section and `Unreleased` (oldest first) into
//! its section, removes the candidates' sections and links, and compares from the tag the first
//! candidate compared from. Text before the first `###` heading of each folded section is kept
//! once per distinct line; the `###` categories keep the order they first appear in, their entries
//! appended oldest first. `Unreleased` must have content, except when candidates are folded.

use std::collections::BTreeMap;

use super::Version;
use super::bump::ReleaseDate;

const UNRELEASED: &str = "## [Unreleased]";
const UNRELEASED_LINK: &str = "[Unreleased]: ";

/// Why a changelog cannot be rotated. Rotating never changes anything when it fails.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ChangelogError {
    /// There is no `## [Unreleased]` heading.
    #[error("has no '## [Unreleased]' heading")]
    NoUnreleased,
    /// The version already has a section.
    #[error("already has a section for {0}")]
    AlreadyReleased(Version),
    /// `Unreleased` still carries a `TODO(bump)` marker.
    #[error("Unreleased still has a TODO(bump) marker: resolve it first")]
    TodoBump,
    /// Nothing to release.
    #[error("Unreleased is empty: nothing to release")]
    Empty,
    /// The `[Unreleased]` compare link is missing or does not compare from a tag to `HEAD`.
    #[error("has no '[Unreleased]: <repo>/compare/{0}X.Y.Z...HEAD' link")]
    NoLink(String),
    /// A folded release candidate has no compare link to take the previous release from.
    #[error("has no '[{0}]: <repo>/compare/<previous tag>...<tag>' link to fold")]
    NoCandidateLink(Version),
}

/// The changelog `text` with `Unreleased` rotated into `version`, released on `date`; tags start
/// with `tag_prefix`.
///
/// # Errors
///
/// Returns a [`ChangelogError`] when the file does not meet the conditions in the module docs.
pub fn rotate(
    text: &str,
    version: &Version,
    date: &ReleaseDate,
    tag_prefix: &str,
) -> Result<String, ChangelogError> {
    let lines: Vec<&str> = text.lines().collect();
    let heading = lines
        .iter()
        .position(|line| *line == UNRELEASED)
        .ok_or(ChangelogError::NoUnreleased)?;
    let section = format!("## [{version}]");
    if lines.iter().any(|line| line.starts_with(&section)) {
        return Err(ChangelogError::AlreadyReleased(version.clone()));
    }
    let body = section_end(&lines, heading);
    if lines[heading + 1..body]
        .iter()
        .any(|line| line.contains("TODO(bump)"))
    {
        return Err(ChangelogError::TodoBump);
    }
    let (link, url, previous) = lines
        .iter()
        .enumerate()
        .find_map(|(index, line)| {
            let (url, previous) = compare_from(line.strip_prefix(UNRELEASED_LINK)?, tag_prefix)?;
            Some((index, url, previous))
        })
        .ok_or_else(|| ChangelogError::NoLink(tag_prefix.to_owned()))?;
    let candidates = candidates(&lines, version);
    let rotated = if candidates.is_empty() {
        if !lines[heading + 1..body].iter().any(|line| is_content(line)) {
            return Err(ChangelogError::Empty);
        }
        let mut rotated: Vec<String> = Vec::with_capacity(lines.len() + 3);
        for (index, line) in lines.iter().enumerate() {
            if index == heading {
                rotated.push((*line).to_owned());
                rotated.push(String::new());
                rotated.push(format!("{section} - {date}"));
            } else if index == link {
                rotated.extend(links(url, tag_prefix, version, previous));
            } else {
                rotated.push((*line).to_owned());
            }
        }
        rotated
    } else {
        fold(
            &lines,
            heading,
            link,
            url,
            &candidates,
            version,
            date,
            tag_prefix,
        )?
    };
    let mut out = rotated.join("\n");
    if text.ends_with('\n') {
        out.push('\n');
    }
    Ok(out)
}

/// The `[Unreleased]` and `[<version>]` link lines.
fn links(url: &str, tag_prefix: &str, version: &Version, previous: &str) -> [String; 2] {
    [
        format!("{UNRELEASED_LINK}{url}/compare/{tag_prefix}{version}...HEAD"),
        format!("[{version}]: {url}/compare/{tag_prefix}{previous}...{tag_prefix}{version}"),
    ]
}

/// A release candidate section of the version being released.
struct Candidate {
    number: u64,
    heading: usize,
    end: usize,
    version: Version,
}

/// The `## [X.Y.Z-rc.N]` sections of `version` (a final release), oldest first.
fn candidates(lines: &[&str], version: &Version) -> Vec<Candidate> {
    let final_release = version.release().filter(|release| !release.is_prerelease());
    let Some(final_release) = final_release else {
        return Vec::new();
    };
    let mut found: Vec<Candidate> = lines
        .iter()
        .enumerate()
        .filter_map(|(index, line)| {
            let label = line.strip_prefix("## [")?.split_once(']')?.0;
            let candidate = Version::new(label);
            let release = candidate.release()?;
            let same = release.rc.is_some()
                && (release.major, release.minor, release.patch)
                    == (
                        final_release.major,
                        final_release.minor,
                        final_release.patch,
                    );
            same.then(|| Candidate {
                number: release.rc.unwrap_or_default(),
                heading: index,
                end: section_end(lines, index),
                version: candidate,
            })
        })
        .collect();
    found.sort_by_key(|candidate| candidate.number);
    found
}

/// Folds the candidates and `Unreleased` into the final release's section.
#[allow(clippy::too_many_arguments)]
fn fold(
    lines: &[&str],
    heading: usize,
    link: usize,
    url: &str,
    candidates: &[Candidate],
    version: &Version,
    date: &ReleaseDate,
    tag_prefix: &str,
) -> Result<Vec<String>, ChangelogError> {
    let first = &candidates[0];
    let first_link = format!("[{}]: ", first.version);
    let previous = lines
        .iter()
        .find_map(|line| {
            let target = line.strip_prefix(first_link.as_str())?;
            let (_, range) = target.rsplit_once("/compare/")?;
            let (from, _) = range.split_once("...")?;
            let from = from.strip_prefix(tag_prefix)?;
            Version::new(from).is_taggable().then_some(from)
        })
        .ok_or_else(|| ChangelogError::NoCandidateLink(first.version.clone()))?;
    let unreleased_end = section_end(lines, heading);
    let mut sources: Vec<&[&str]> = candidates
        .iter()
        .map(|candidate| &lines[candidate.heading + 1..candidate.end])
        .collect();
    sources.push(&lines[heading + 1..unreleased_end]);
    let body = merge(&sources);
    if body.is_empty() {
        return Err(ChangelogError::Empty);
    }
    let candidate_links: Vec<String> = candidates
        .iter()
        .map(|candidate| format!("[{}]: ", candidate.version))
        .collect();
    let mut rotated = Vec::with_capacity(lines.len());
    let mut index = 0;
    while index < lines.len() {
        let line = lines[index];
        if index == heading {
            rotated.push(line.to_owned());
            rotated.push(String::new());
            rotated.push(format!("## [{version}] - {date}"));
            rotated.push(String::new());
            rotated.extend(body.iter().cloned());
            rotated.push(String::new());
            index = unreleased_end;
        } else if let Some(candidate) = candidates.iter().find(|c| c.heading == index) {
            index = candidate.end;
        } else if index == link {
            rotated.extend(links(url, tag_prefix, version, previous));
            index += 1;
        } else if candidate_links
            .iter()
            .any(|prefix| line.starts_with(prefix.as_str()))
        {
            index += 1;
        } else {
            rotated.push(line.to_owned());
            index += 1;
        }
    }
    Ok(rotated)
}

/// The merged body of `sources` (oldest first): distinct preamble lines, then each `###`
/// category in first-seen order with its entries appended. Empty when no source has content.
fn merge<'a>(sources: &[&[&'a str]]) -> Vec<String> {
    let mut preamble: Vec<&'a str> = Vec::new();
    let mut order: Vec<&'a str> = Vec::new();
    let mut categories: BTreeMap<&'a str, Vec<&'a str>> = BTreeMap::new();
    for (name, block) in sources.iter().flat_map(|source| segments(source)) {
        let trimmed = trim_blank(&block);
        match name {
            None => {
                for line in trimmed {
                    if is_content(line) && !preamble.contains(&line) {
                        preamble.push(line);
                    }
                }
            }
            Some(name) => {
                if !order.contains(&name) {
                    order.push(name);
                }
                categories.entry(name).or_default().extend(trimmed);
            }
        }
    }
    let mut body: Vec<String> = Vec::new();
    if !preamble.is_empty() {
        body.extend(preamble.iter().map(|line| (*line).to_owned()));
    }
    for name in order {
        let entries = &categories[name];
        if !entries.iter().any(|line| is_content(line)) {
            continue;
        }
        if !body.is_empty() {
            body.push(String::new());
        }
        body.push(name.to_owned());
        body.push(String::new());
        body.extend(entries.iter().map(|line| (*line).to_owned()));
    }
    body
}

/// A section body split at its `###` headings: the preamble (no heading), then each category.
fn segments<'a>(source: &[&'a str]) -> Vec<(Option<&'a str>, Vec<&'a str>)> {
    let mut segments = vec![(None, Vec::new())];
    for line in source {
        if line.starts_with("### ") {
            segments.push((Some(*line), Vec::new()));
        } else if let Some((_, block)) = segments.last_mut() {
            block.push(*line);
        }
    }
    segments
}

/// `block` without its leading and trailing blank lines.
fn trim_blank<'a>(block: &[&'a str]) -> Vec<&'a str> {
    let start = block.iter().position(|line| !line.trim().is_empty());
    let end = block.iter().rposition(|line| !line.trim().is_empty());
    match (start, end) {
        (Some(start), Some(end)) => block[start..=end].to_vec(),
        _ => Vec::new(),
    }
}

/// The index just past the section whose heading is at `heading`: the next `## [` heading or
/// link reference definition, or the end.
fn section_end(lines: &[&str], heading: usize) -> usize {
    lines[heading + 1..]
        .iter()
        .position(|line| line.starts_with("## [") || is_link(line))
        .map_or(lines.len(), |offset| heading + 1 + offset)
}

/// Whether a line is a link reference definition, `[label]: target`.
fn is_link(line: &str) -> bool {
    line.strip_prefix('[')
        .and_then(|rest| rest.split_once("]: "))
        .is_some_and(|(label, _)| !label.is_empty() && !label.contains(']'))
}

/// Whether a line is content: not blank and not a one-line HTML comment.
fn is_content(line: &str) -> bool {
    let trimmed = line.trim();
    !(trimmed.is_empty() || (trimmed.starts_with("<!--") && trimmed.ends_with("-->")))
}

/// The repository URL and previous version of `<url>/compare/<prefix><version>...HEAD`.
fn compare_from<'a>(target: &'a str, tag_prefix: &str) -> Option<(&'a str, &'a str)> {
    let (url, range) = target.rsplit_once("/compare/")?;
    let previous = range.strip_suffix("...HEAD")?.strip_prefix(tag_prefix)?;
    (!url.is_empty() && Version::new(previous).is_taggable()).then_some((url, previous))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A changelog whose Unreleased body is `body`, as the shell harness built it.
    fn changelog(body: &str) -> String {
        format!(
            "# Changelog\n\n## [Unreleased]\n\n{body}\n\n## [0.2.0] - 2026-11-06\n\n- old (#1)\n\n[Unreleased]: https://example.com/r/compare/v0.2.0...HEAD\n[0.2.0]: https://example.com/r/compare/v0.1.0...v0.2.0\n"
        )
    }

    fn run(text: &str, version: &str) -> Result<String, ChangelogError> {
        rotate(
            text,
            &Version::new(version),
            &ReleaseDate::parse("2026-11-09").unwrap(),
            "v",
        )
    }

    fn has(text: &str, line: &str) -> bool {
        text.lines().any(|candidate| candidate == line)
    }

    #[test]
    fn rotates_a_filled_unreleased() {
        let out = run(&changelog("- Added a thing (#2, #3)"), "0.3.0").unwrap();
        assert!(
            has(&out, "## [0.3.0] - 2026-11-09"),
            "adds the dated heading"
        );
        assert_eq!(
            out.lines().find(|line| line.starts_with("## ")),
            Some("## [Unreleased]"),
            "keeps an empty Unreleased on top"
        );
        let new_section: Vec<&str> = out
            .lines()
            .skip_while(|line| !line.starts_with("## [0.3.0]"))
            .take_while(|line| !line.starts_with("## [0.2.0]"))
            .collect();
        assert!(
            new_section
                .iter()
                .any(|line| line.contains("Added a thing")),
            "puts the entries under the new version"
        );
        assert!(has(
            &out,
            "[Unreleased]: https://example.com/r/compare/v0.3.0...HEAD"
        ));
        assert!(has(
            &out,
            "[0.3.0]: https://example.com/r/compare/v0.2.0...v0.3.0"
        ));
        assert!(has(&out, "## [0.2.0] - 2026-11-06"), "keeps older sections");
        assert_eq!(
            out,
            "# Changelog\n\n## [Unreleased]\n\n## [0.3.0] - 2026-11-09\n\n- Added a thing (#2, #3)\n\n## [0.2.0] - 2026-11-06\n\n- old (#1)\n\n[Unreleased]: https://example.com/r/compare/v0.3.0...HEAD\n[0.3.0]: https://example.com/r/compare/v0.2.0...v0.3.0\n[0.2.0]: https://example.com/r/compare/v0.1.0...v0.2.0\n"
        );
    }

    #[test]
    fn fails_on_an_empty_unreleased() {
        assert_eq!(run(&changelog(""), "0.3.0"), Err(ChangelogError::Empty));
        assert_eq!(
            run(&changelog("<!-- a comment only -->"), "0.3.0"),
            Err(ChangelogError::Empty),
            "a comment alone is empty"
        );
    }

    #[test]
    fn fails_while_todo_bump_is_present() {
        assert_eq!(
            run(
                &changelog("<!-- TODO(bump): resolve -->\n- entry (#2)"),
                "0.3.0"
            ),
            Err(ChangelogError::TodoBump)
        );
    }

    #[test]
    fn refuses_an_existing_version() {
        assert_eq!(
            run(&changelog("- entry (#2)"), "0.2.0"),
            Err(ChangelogError::AlreadyReleased(Version::new("0.2.0")))
        );
    }

    #[test]
    fn fails_without_the_unreleased_heading_or_compare_link() {
        let text = changelog("- entry (#2)");
        let without_link: String = text
            .lines()
            .filter(|line| !line.starts_with("[Unreleased]:"))
            .map(|line| format!("{line}\n"))
            .collect();
        assert_eq!(
            run(&without_link, "0.3.0"),
            Err(ChangelogError::NoLink("v".into()))
        );
        assert_eq!(
            run(&text.replace("## [Unreleased]", "## Unreleased"), "0.3.0"),
            Err(ChangelogError::NoUnreleased)
        );
    }

    #[test]
    fn the_links_use_the_tag_prefix() {
        let text = changelog("- entry (#2)").replace("compare/v0.", "compare/app-v0.");
        let out = rotate(
            &text,
            &Version::new("0.3.0"),
            &ReleaseDate::parse("2026-11-09").unwrap(),
            "app-v",
        )
        .unwrap();
        assert!(has(
            &out,
            "[Unreleased]: https://example.com/r/compare/app-v0.3.0...HEAD"
        ));
        assert!(has(
            &out,
            "[0.3.0]: https://example.com/r/compare/app-v0.2.0...app-v0.3.0"
        ));
        assert_eq!(
            run(&text, "0.3.0"),
            Err(ChangelogError::NoLink("v".into())),
            "a link under another prefix does not count"
        );
    }

    #[test]
    fn the_body_ends_at_the_link_block() {
        let text =
            "# C\n\n## [Unreleased]\n\n[Unreleased]: https://e.com/r/compare/v0.1.0...HEAD\n";
        assert_eq!(run(text, "0.2.0"), Err(ChangelogError::Empty));
    }

    #[test]
    fn release_candidates_rotate_and_chain_their_links() {
        let rc1 = run(&changelog("### Added\n\n- a (#1)"), "0.3.0-rc.1").unwrap();
        assert!(has(&rc1, "## [0.3.0-rc.1] - 2026-11-09"));
        assert!(has(
            &rc1,
            "[Unreleased]: https://example.com/r/compare/v0.3.0-rc.1...HEAD"
        ));
        assert!(has(
            &rc1,
            "[0.3.0-rc.1]: https://example.com/r/compare/v0.2.0...v0.3.0-rc.1"
        ));
        let rc2 = run(
            &rc1.replace(
                "## [Unreleased]\n",
                "## [Unreleased]\n\n### Fixed\n\n- b (#2)\n",
            ),
            "0.3.0-rc.2",
        )
        .unwrap();
        assert!(has(
            &rc2,
            "[0.3.0-rc.2]: https://example.com/r/compare/v0.3.0-rc.1...v0.3.0-rc.2"
        ));
        assert!(
            run(&rc2, "0.3.0-rc.3") == Err(ChangelogError::Empty),
            "a candidate needs new entries"
        );
    }

    /// Two release candidates of 0.3.0 and an Unreleased with `unreleased`.
    fn candidates_then(unreleased: &str) -> String {
        format!(
            "# Changelog\n\n## [Unreleased]\n\n{unreleased}## [0.3.0-rc.2] - 2026-11-08\n\n> **Migration guide:** [v0.2.0 → v0.3.0](docs/migrations/v0.3.0.md).\n\n### Fixed\n\n- b (#2)\n\n## [0.3.0-rc.1] - 2026-11-07\n\n> **Migration guide:** [v0.2.0 → v0.3.0](docs/migrations/v0.3.0.md).\n\n### Added\n\n- a (#1)\n\n### Fixed\n\n- a0 (#0)\n\n## [0.2.0] - 2026-11-06\n\n- old (#1)\n\n[Unreleased]: https://example.com/r/compare/v0.3.0-rc.2...HEAD\n[0.3.0-rc.2]: https://example.com/r/compare/v0.3.0-rc.1...v0.3.0-rc.2\n[0.3.0-rc.1]: https://example.com/r/compare/v0.2.0...v0.3.0-rc.1\n[0.2.0]: https://example.com/r/compare/v0.1.0...v0.2.0\n"
        )
    }

    #[test]
    fn the_final_release_folds_its_candidates() {
        let out = run(
            &candidates_then("### Fixed\n\n- c (#3)\n\n### Removed\n\n- d (#4)\n\n"),
            "0.3.0",
        )
        .unwrap();
        assert_eq!(
            out,
            "# Changelog\n\n## [Unreleased]\n\n## [0.3.0] - 2026-11-09\n\n> **Migration guide:** [v0.2.0 → v0.3.0](docs/migrations/v0.3.0.md).\n\n### Added\n\n- a (#1)\n\n### Fixed\n\n- a0 (#0)\n- b (#2)\n- c (#3)\n\n### Removed\n\n- d (#4)\n\n## [0.2.0] - 2026-11-06\n\n- old (#1)\n\n[Unreleased]: https://example.com/r/compare/v0.3.0...HEAD\n[0.3.0]: https://example.com/r/compare/v0.2.0...v0.3.0\n[0.2.0]: https://example.com/r/compare/v0.1.0...v0.2.0\n"
        );
    }

    #[test]
    fn a_final_release_with_candidates_may_have_an_empty_unreleased() {
        let out = run(&candidates_then(""), "0.3.0").unwrap();
        assert!(has(&out, "## [0.3.0] - 2026-11-09"));
        assert!(!out.contains("rc."), "{out}");
        assert_eq!(
            run(&candidates_then("<!-- TODO(bump) -->\n\n"), "0.3.0"),
            Err(ChangelogError::TodoBump)
        );
    }

    #[test]
    fn folding_needs_the_first_candidates_link() {
        let text = candidates_then("").replace(
            "[0.3.0-rc.1]: https://example.com/r/compare/v0.2.0...v0.3.0-rc.1\n",
            "",
        );
        assert_eq!(
            run(&text, "0.3.0"),
            Err(ChangelogError::NoCandidateLink(Version::new("0.3.0-rc.1")))
        );
    }

    #[test]
    fn candidates_of_another_version_are_not_folded() {
        let out = run(&candidates_then("- e (#5)\n\n"), "0.4.0").unwrap();
        assert!(has(&out, "## [0.3.0-rc.1] - 2026-11-07"));
        assert!(has(
            &out,
            "[0.4.0]: https://example.com/r/compare/v0.3.0-rc.2...v0.4.0"
        ));
    }
}
