//! Required changelog sections: headings a release's section must hold before it ships.
//!
//! A [`Required`] names a `heading` (exact trimmed, case-sensitive text, at any level `#` to
//! `######`; headings inside fenced code blocks do not count). It can stop applying from the
//! version `until` (a version whose `X.Y.Z` core is lower still needs it, so `X.Y.Z-rc.N` follows
//! its final release) and can skip release candidates (`prereleases = false`). [`missing`] lists
//! the required headings absent from the `## [<version>]` section of a changelog; a changelog
//! without that section has none missing, because the version is not released yet.

use super::{ReleaseError, ReleaseVersion, Version};

/// A heading the changelog section of a release must hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Required {
    heading: String,
    until: Option<(u64, u64, u64)>,
    prereleases: bool,
}

impl Required {
    /// A required `heading`, for versions whose `X.Y.Z` core is below `until` when given, and for
    /// release candidates when `prereleases`.
    ///
    /// # Errors
    ///
    /// Returns [`ReleaseError::Blank`] when the heading is blank, and
    /// [`ReleaseError::RequiredSection`] when `until` is not a final release version `X.Y.Z`.
    pub fn new(
        heading: impl Into<String>,
        until: Option<&str>,
        prereleases: bool,
    ) -> Result<Self, ReleaseError> {
        let heading = heading.into().trim().to_owned();
        if heading.is_empty() {
            return Err(ReleaseError::Blank("heading"));
        }
        let until = until
            .map(|text| {
                Version::new(text)
                    .release()
                    .filter(|release| !release.is_prerelease())
                    .map(|release| (release.major, release.minor, release.patch))
                    .ok_or_else(|| {
                        ReleaseError::RequiredSection(format!(
                            "`until` is `{text}`, not a version X.Y.Z"
                        ))
                    })
            })
            .transpose()?;
        Ok(Self {
            heading,
            until,
            prereleases,
        })
    }

    /// The required heading text.
    #[must_use]
    pub fn heading(&self) -> &str {
        &self.heading
    }

    /// Whether the heading is required of `version`.
    #[must_use]
    pub fn applies_to(&self, version: &ReleaseVersion) -> bool {
        if version.is_prerelease() && !self.prereleases {
            return false;
        }
        self.until
            .is_none_or(|until| (version.major, version.minor, version.patch) < until)
    }
}

/// The headings of `required` that apply to `version` and are absent from its section of
/// `changelog`, in the order declared. Empty when `version` is not a release version or has no
/// `## [<version>]` section.
#[must_use]
pub fn missing<'a>(required: &'a [Required], changelog: &str, version: &Version) -> Vec<&'a str> {
    let Some(release) = version.release() else {
        return Vec::new();
    };
    let Some(headings) = headings(changelog, version) else {
        return Vec::new();
    };
    required
        .iter()
        .filter(|rule| rule.applies_to(&release))
        .map(Required::heading)
        .filter(|heading| !headings.iter().any(|found| found == heading))
        .collect()
}

/// The heading texts inside the section of `version`, `None` without the section.
fn headings(changelog: &str, version: &Version) -> Option<Vec<String>> {
    let start = format!("## [{version}]");
    let mut inside = false;
    let mut found = None;
    let mut fence: Option<char> = None;
    for line in changelog.lines() {
        if !inside {
            let at_heading = line
                .strip_prefix(start.as_str())
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '));
            if at_heading {
                inside = true;
                found = Some(Vec::new());
            }
            continue;
        }
        let trimmed = line.trim_start();
        let marker = ['`', '~']
            .into_iter()
            .find(|mark| trimmed.starts_with(&mark.to_string().repeat(3)));
        match (fence, marker) {
            (None, Some(mark)) => {
                fence = Some(mark);
                continue;
            }
            (Some(open), Some(mark)) if open == mark => {
                fence = None;
                continue;
            }
            (Some(_), _) => continue,
            _ => {}
        }
        if line.starts_with("## ") {
            break;
        }
        if let Some(text) = heading_text(line)
            && let Some(list) = found.as_mut()
        {
            list.push(text.to_owned());
        }
    }
    found
}

/// The text of an ATX heading line (`#` to `######`, then a space), trimmed.
fn heading_text(line: &str) -> Option<&str> {
    let text = line.trim_start_matches('#');
    let level = line.len() - text.len();
    ((1..=6).contains(&level) && text.starts_with([' ', '\t'])).then(|| text.trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "# Changelog\n\n## [Unreleased]\n\n## [0.2.0] - 2026-01-01\n\n### Added\n\n- x\n\n#### Security status\n\nok\n\n## [0.1.0] - 2025-01-01\n\n- y\n";

    fn rule(until: Option<&str>, prereleases: bool) -> Vec<Required> {
        vec![Required::new("Security status", until, prereleases).unwrap()]
    }

    #[test]
    fn a_heading_at_any_level_satisfies_the_rule() {
        let rules = rule(None, true);
        assert!(missing(&rules, LOG, &Version::new("0.2.0")).is_empty());
        assert_eq!(
            missing(&rules, LOG, &Version::new("0.1.0")),
            ["Security status"]
        );
    }

    #[test]
    fn an_absent_section_or_non_release_version_passes() {
        let rules = rule(None, true);
        assert!(missing(&rules, LOG, &Version::new("0.3.0")).is_empty());
        assert!(missing(&rules, LOG, &Version::new("nightly")).is_empty());
    }

    #[test]
    fn matching_is_exact_and_case_sensitive() {
        let log = "## [0.1.0]\n\n### security status\n\n### Security status update\n";
        assert_eq!(
            missing(&rule(None, true), log, &Version::new("0.1.0")),
            ["Security status"]
        );
    }

    #[test]
    fn fenced_headings_do_not_count() {
        let log = "## [0.1.0]\n\n```md\n### Security status\n```\n";
        assert_eq!(
            missing(&rule(None, true), log, &Version::new("0.1.0")),
            ["Security status"]
        );
    }

    #[test]
    fn until_is_exclusive_and_a_candidate_follows_its_final_release() {
        let log = |version: &str| format!("## [{version}]\n\n- x\n");
        let rules = rule(Some("1.0.0"), true);
        for (version, needed) in [
            ("0.9.9", true),
            ("0.9.9-rc.1", true),
            ("1.0.0", false),
            ("1.0.0-rc.1", false),
        ] {
            assert_eq!(
                !missing(&rules, &log(version), &Version::new(version)).is_empty(),
                needed,
                "{version}"
            );
        }
    }

    #[test]
    fn prereleases_false_skips_candidates() {
        let log = "## [0.1.0-rc.1]\n\n- x\n";
        assert!(missing(&rule(None, false), log, &Version::new("0.1.0-rc.1")).is_empty());
        assert_eq!(
            missing(&rule(None, true), log, &Version::new("0.1.0-rc.1")),
            ["Security status"]
        );
    }

    #[test]
    fn a_bad_rule_is_refused() {
        assert_eq!(
            Required::new(" ", None, true),
            Err(ReleaseError::Blank("heading"))
        );
        assert!(Required::new("a", Some("1.0"), true).is_err());
        assert!(Required::new("a", Some("1.0.0-rc.1"), true).is_err());
    }
}
