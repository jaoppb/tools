//! Bumping the version: the target a bump asks for, the version it gives, the `[release.bump]`
//! settings (base branch, text templates, verification commands) and the release date.

use std::cmp::Ordering;
use std::fmt;

use super::{ReleaseError, ReleaseVersion, Version};

/// The version level a keyword target raises.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// `X+1.0.0`.
    Major,
    /// `X.Y+1.0`.
    Minor,
    /// `X.Y.Z+1`.
    Patch,
}

/// What a bump asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// The next major, minor or patch version of a final release; with `rc`, that version's
    /// first release candidate (`-rc.1`).
    Next {
        /// The level raised.
        level: Level,
        /// Whether to start a release candidate instead of a final release.
        rc: bool,
    },
    /// The next release candidate of the current one, `X.Y.Z-rc.N+1`.
    Rc,
    /// The final release of the current release candidate, `X.Y.Z`.
    Final,
    /// This release version (`X.Y.Z` or `X.Y.Z-rc.N`), which must follow the current one.
    Exact(Version),
}

impl Target {
    /// Parses `major`, `minor`, `patch` (with `rc` for `--rc`), `rc`, `final` or a release
    /// version.
    ///
    /// # Errors
    ///
    /// Returns [`BumpError::Target`] for anything else, and [`BumpError::RcFlag`] when `rc` is
    /// asked of a target other than `major`, `minor` or `patch`.
    pub fn parse(text: &str, rc: bool) -> Result<Self, BumpError> {
        let level = match text {
            "major" => Some(Level::Major),
            "minor" => Some(Level::Minor),
            "patch" => Some(Level::Patch),
            _ => None,
        };
        if let Some(level) = level {
            return Ok(Self::Next { level, rc });
        }
        if rc {
            return Err(BumpError::RcFlag(text.to_owned()));
        }
        match text {
            "rc" => Ok(Self::Rc),
            "final" => Ok(Self::Final),
            _ => {
                let version = Version::new(text);
                if version.is_taggable() {
                    Ok(Self::Exact(version))
                } else {
                    Err(BumpError::Target(text.to_owned()))
                }
            }
        }
    }

    /// The version this target gives from `current`.
    ///
    /// # Errors
    ///
    /// Returns [`BumpError::NotFinal`] when `major`, `minor` or `patch` starts from a release
    /// candidate, [`BumpError::NotPlain`] when it starts from a version that is not a release
    /// version, [`BumpError::NotCandidate`] when `rc` or `final` does not start from a release
    /// candidate, [`BumpError::NotSemver`] when `current` is not a semantic version at all, and
    /// [`BumpError::NotGreater`] when the new version does not follow `current` by semantic
    /// version precedence (so `0.4.0` follows `0.4.0-rc.2`).
    pub fn apply(&self, current: &Version) -> Result<Version, BumpError> {
        let parsed =
            Semver::parse(current.as_str()).ok_or_else(|| BumpError::NotSemver(current.clone()))?;
        let release = current.release();
        let candidate = || {
            release
                .filter(ReleaseVersion::is_prerelease)
                .ok_or_else(|| BumpError::NotCandidate(current.clone()))
        };
        let next = match self {
            Self::Next { level, rc } => {
                let base = match release {
                    Some(release) if release.is_prerelease() => {
                        return Err(BumpError::NotFinal(current.clone()));
                    }
                    Some(release) => release,
                    None => return Err(BumpError::NotPlain(current.clone())),
                };
                let (major, minor, patch) = match level {
                    Level::Major => (base.major + 1, 0, 0),
                    Level::Minor => (base.major, base.minor + 1, 0),
                    Level::Patch => (base.major, base.minor, base.patch + 1),
                };
                let suffix = if *rc { "-rc.1" } else { "" };
                Version::new(format!("{major}.{minor}.{patch}{suffix}"))
            }
            Self::Rc => {
                let release = candidate()?;
                Version::new(
                    ReleaseVersion {
                        rc: release.rc.map(|rc| rc + 1),
                        ..release
                    }
                    .to_string(),
                )
            }
            Self::Final => Version::new(
                ReleaseVersion {
                    rc: None,
                    ..candidate()?
                }
                .to_string(),
            ),
            Self::Exact(version) => version.clone(),
        };
        let follows = Semver::parse(next.as_str())
            .is_some_and(|new| new.precedence(&parsed) == Ordering::Greater);
        if follows {
            Ok(next)
        } else {
            Err(BumpError::NotGreater {
                new: next,
                current: current.clone(),
            })
        }
    }
}

/// Why a bump target cannot be applied.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BumpError {
    /// The target is not a keyword or a release version.
    #[error(
        "invalid target `{0}`: expected major, minor, patch, rc, final or a version X.Y.Z or X.Y.Z-rc.N (e.g. 1.2.3)"
    )]
    Target(String),
    /// `--rc` with a target that is not `major`, `minor` or `patch`.
    #[error("--rc only goes with major, minor or patch, not `{0}`")]
    RcFlag(String),
    /// A keyword target starts from a release candidate.
    #[error(
        "the current version {0} is a release candidate: bump it with `rc` (next candidate) or `final` (its release)"
    )]
    NotFinal(Version),
    /// A keyword target starts from a version that is not a release version.
    #[error(
        "the current version {0} is not a plain X.Y.Z version: give the new version explicitly (X.Y.Z)"
    )]
    NotPlain(Version),
    /// `rc` or `final` starts from a version that is not a release candidate.
    #[error(
        "the current version {0} is not a release candidate (X.Y.Z-rc.N): start one with `major --rc`, `minor --rc` or `patch --rc`"
    )]
    NotCandidate(Version),
    /// The current version is not a semantic version.
    #[error("the current version `{0}` is not a semantic version (X.Y.Z)")]
    NotSemver(Version),
    /// The new version does not follow the current one.
    #[error("the new version {new} must be greater than the current version {current}")]
    NotGreater {
        /// The version asked for.
        new: Version,
        /// The current version.
        current: Version,
    },
}

/// The parts of a semantic version that matter for precedence.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Semver {
    major: u64,
    minor: u64,
    patch: u64,
    pre: Option<String>,
}

impl Semver {
    /// `X.Y.Z`, optionally followed by `-<pre-release>` and `+<build>` (ignored).
    fn parse(text: &str) -> Option<Self> {
        let without_build = text.split_once('+').map_or(text, |(version, _)| version);
        let (core, pre) = match without_build.split_once('-') {
            Some((core, pre)) if !pre.is_empty() => (core, Some(pre.to_owned())),
            Some(_) => return None,
            None => (without_build, None),
        };
        let numbers: Vec<u64> = core
            .split('.')
            .map(|part| {
                (!part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
                    .then(|| part.parse().ok())
                    .flatten()
            })
            .collect::<Option<_>>()?;
        let [major, minor, patch] = numbers[..] else {
            return None;
        };
        Some(Self {
            major,
            minor,
            patch,
            pre,
        })
    }

    /// Semantic version precedence: the numbers, then a release above any of its pre-releases,
    /// then the pre-release identifiers (numeric ones compared as numbers, below alphanumeric).
    fn precedence(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (&self.pre, &other.pre) {
                (None, None) => Ordering::Equal,
                (None, Some(_)) => Ordering::Greater,
                (Some(_), None) => Ordering::Less,
                (Some(left), Some(right)) => compare_pre(left, right),
            })
    }
}

fn compare_pre(left: &str, right: &str) -> Ordering {
    let mut lefts = left.split('.');
    let mut rights = right.split('.');
    loop {
        match (lefts.next(), rights.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(a), Some(b)) => {
                let order = match (a.parse::<u64>(), b.parse::<u64>()) {
                    (Ok(a), Ok(b)) => a.cmp(&b),
                    (Ok(_), Err(_)) => Ordering::Less,
                    (Err(_), Ok(_)) => Ordering::Greater,
                    (Err(_), Err(_)) => a.cmp(b),
                };
                if order != Ordering::Equal {
                    return order;
                }
            }
        }
    }
}

/// The placeholders a bump template may use.
pub const PLACEHOLDERS: [&str; 5] = ["version", "previous", "tag", "issue", "closes"];

/// The placeholders a bump template may use, as the error lists them.
pub const PLACEHOLDER_LIST: &str = "{version}, {previous}, {tag}, {issue} or {closes}";

/// A text with `{version}`, `{previous}`, `{tag}`, `{issue}` and `{closes}` placeholders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template(String);

impl Template {
    /// A template; `name` is the setting it comes from, for the error.
    ///
    /// # Errors
    ///
    /// Returns [`ReleaseError::Placeholder`] when a `{word}` names no placeholder, and
    /// [`ReleaseError::Blank`] when the text is blank.
    pub fn new(name: &'static str, text: impl Into<String>) -> Result<Self, ReleaseError> {
        let text = text.into();
        if text.trim().is_empty() {
            return Err(ReleaseError::Blank(name));
        }
        if let Some(unknown) = words(&text).find(|word| !PLACEHOLDERS.contains(word)) {
            return Err(ReleaseError::Placeholder {
                setting: name,
                placeholder: unknown.to_owned(),
                allowed: PLACEHOLDER_LIST,
            });
        }
        Ok(Self(text))
    }

    /// The template text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether the template uses `{issue}`.
    #[must_use]
    pub fn uses_issue(&self) -> bool {
        words(&self.0).any(|word| word == "issue")
    }

    /// The text with every placeholder replaced; `{issue}` stays as it is without an issue.
    #[must_use]
    pub fn render(&self, values: &Values) -> String {
        let issue = values.issue.map(|issue| issue.to_string());
        let mut text = self
            .0
            .replace("{version}", values.version.as_str())
            .replace("{previous}", values.previous.as_str())
            .replace("{tag}", &values.tag)
            .replace("{closes}", values.closes());
        if let Some(issue) = issue {
            text = text.replace("{issue}", &issue);
        }
        text
    }
}

/// The `{word}`s of a text, where a word is lowercase letters and `_`.
fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split('{').skip(1).filter_map(|rest| {
        let (word, _) = rest.split_once('}')?;
        (!word.is_empty()
            && word
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte == b'_'))
        .then_some(word)
    })
}

/// What the placeholders stand for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Values {
    /// `{version}`: the new version.
    pub version: Version,
    /// `{previous}`: the current version.
    pub previous: Version,
    /// `{tag}`: the tag the new version is released under.
    pub tag: String,
    /// `{issue}`: the bump issue, when given.
    pub issue: Option<u64>,
    /// Whether a workflow pins pull request follows the bump.
    pub pins_follow: bool,
}

impl Values {
    /// `{closes}`: the keyword of the bump's own commit and pull request. It is
    /// [`Values::release_keyword`], except that with a pins pull request to follow it is `Refs`:
    /// that one is merged last, so it closes the issue.
    #[must_use]
    pub fn closes(&self) -> &'static str {
        if self.pins_follow {
            "Refs"
        } else {
            self.release_keyword()
        }
    }

    /// The keyword of the last pull request of the release: `Refs` for a release candidate,
    /// which must not close the bump issue it shares with the final release, and `Closes` for
    /// any other version.
    #[must_use]
    pub fn release_keyword(&self) -> &'static str {
        if self
            .version
            .release()
            .is_some_and(|release| release.is_prerelease())
        {
            "Refs"
        } else {
            "Closes"
        }
    }
}

/// `[release.bump]`: where the bump pull request goes, its text, and what runs on its commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bump {
    base: String,
    branch: Template,
    title: Template,
    body: Template,
    verify: Vec<String>,
    pins: Vec<WorkflowPin>,
}

/// A workflow file whose `with.version` pins follow the release: the steps running one of the
/// `uses` actions are rewritten to the new release tag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkflowPin {
    file: String,
    uses: Vec<String>,
}

impl WorkflowPin {
    /// A pin declaration.
    ///
    /// # Errors
    ///
    /// Returns [`ReleaseError::Blank`] when `file` or an action is blank, and
    /// [`ReleaseError::Missing`] when `uses` is empty.
    pub fn new(file: impl Into<String>, uses: Vec<String>) -> Result<Self, ReleaseError> {
        let file = file.into();
        if file.trim().is_empty() || uses.iter().any(|action| action.trim().is_empty()) {
            return Err(ReleaseError::Blank("bump.pins"));
        }
        if uses.is_empty() {
            return Err(ReleaseError::Missing("bump.pins.uses"));
        }
        Ok(Self { file, uses })
    }

    /// The workflow file, relative to `tools.toml`.
    #[must_use]
    pub fn file(&self) -> &str {
        &self.file
    }

    /// The `uses` values of the steps to pin.
    #[must_use]
    pub fn uses(&self) -> &[String] {
        &self.uses
    }
}

/// How `a` ranks against `b` by semantic version precedence, `None` when either is not one.
#[must_use]
pub fn precedence(a: &Version, b: &Version) -> Option<Ordering> {
    Some(Semver::parse(a.as_str())?.precedence(&Semver::parse(b.as_str())?))
}

/// The default bump branch.
pub const DEFAULT_BRANCH: &str = "chore/{issue}";
/// The default bump commit and pull request title.
pub const DEFAULT_TITLE: &str = "chore: bump version to {version} (#{issue})";
/// The default bump pull request body (also the bump commit's body).
pub const DEFAULT_BODY: &str = "Bumps the version from {previous} to {version}. Merging this PR tags {tag} and publishes the release.\n\n{closes} #{issue}";

impl Default for Bump {
    fn default() -> Self {
        Self {
            base: "main".to_owned(),
            branch: Template(DEFAULT_BRANCH.to_owned()),
            title: Template(DEFAULT_TITLE.to_owned()),
            body: Template(DEFAULT_BODY.to_owned()),
            verify: Vec::new(),
            pins: Vec::new(),
        }
    }
}

impl Bump {
    /// The settings; `verify` are shell commands run on the bump commit.
    ///
    /// # Errors
    ///
    /// Returns [`ReleaseError::Blank`] when `base` or a `verify` command is blank.
    pub fn new(
        base: impl Into<String>,
        branch: Template,
        title: Template,
        body: Template,
        verify: Vec<String>,
    ) -> Result<Self, ReleaseError> {
        let base = base.into();
        if base.trim().is_empty() {
            return Err(ReleaseError::Blank("bump.base"));
        }
        if verify.iter().any(|command| command.trim().is_empty()) {
            return Err(ReleaseError::Blank("bump.verify"));
        }
        Ok(Self {
            base,
            branch,
            title,
            body,
            verify,
            pins: Vec::new(),
        })
    }

    /// These workflow pins, moved by the bump on a pull request stacked on the bump's.
    #[must_use]
    pub fn with_pins(mut self, pins: Vec<WorkflowPin>) -> Self {
        self.pins = pins;
        self
    }

    /// The workflow pins the bump moves.
    #[must_use]
    pub fn pins(&self) -> &[WorkflowPin] {
        &self.pins
    }

    /// The branch the bump starts from and its pull request targets.
    #[must_use]
    pub fn base(&self) -> &str {
        &self.base
    }

    /// The bump branch template.
    #[must_use]
    pub const fn branch(&self) -> &Template {
        &self.branch
    }

    /// The commit and pull request title template.
    #[must_use]
    pub const fn title(&self) -> &Template {
        &self.title
    }

    /// The pull request body template, also the commit body.
    #[must_use]
    pub const fn body(&self) -> &Template {
        &self.body
    }

    /// The commands run on the bump commit before it is pushed.
    #[must_use]
    pub fn verify(&self) -> &[String] {
        &self.verify
    }

    /// Whether a template uses `{issue}`, so the bump needs an issue number.
    #[must_use]
    pub fn needs_issue(&self) -> bool {
        [&self.branch, &self.title, &self.body]
            .iter()
            .any(|template| template.uses_issue())
    }
}

/// A calendar date `YYYY-MM-DD`, the day a version is released.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseDate(String);

impl ReleaseDate {
    /// Parses `YYYY-MM-DD`.
    ///
    /// # Errors
    ///
    /// Returns [`DateError`] when the text is not a valid date in that form.
    pub fn parse(text: &str) -> Result<Self, DateError> {
        let invalid = || DateError(text.to_owned());
        let bytes = text.as_bytes();
        let shaped = bytes.len() == 10
            && bytes[4] == b'-'
            && bytes[7] == b'-'
            && bytes
                .iter()
                .enumerate()
                .all(|(index, byte)| index == 4 || index == 7 || byte.is_ascii_digit());
        if !shaped {
            return Err(invalid());
        }
        let year: u32 = text[0..4].parse().map_err(|_| invalid())?;
        let month: u32 = text[5..7].parse().map_err(|_| invalid())?;
        let day: u32 = text[8..10].parse().map_err(|_| invalid())?;
        if !(1..=12).contains(&month) || day == 0 || day > days_in_month(year, month) {
            return Err(invalid());
        }
        Ok(Self(text.to_owned()))
    }

    /// The UTC date `seconds` after the Unix epoch.
    #[must_use]
    pub fn from_unix_seconds(seconds: u64) -> Self {
        let days = i64::try_from(seconds / 86_400).unwrap_or(i64::MAX / 2);
        // Howard Hinnant's civil_from_days.
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = doy - (153 * mp + 2) / 5 + 1;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = yoe + era * 400 + i64::from(month <= 2);
        Self(format!("{year:04}-{month:02}-{day:02}"))
    }

    /// The date as `YYYY-MM-DD`.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ReleaseDate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

const fn days_in_month(year: u32, month: u32) -> u32 {
    match month {
        2 if (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400) => {
            29
        }
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// A date that is not `YYYY-MM-DD`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("`{0}` is not a date YYYY-MM-DD")]
pub struct DateError(String);

#[cfg(test)]
mod tests {
    use super::*;

    fn bump(target: &str, current: &str) -> Result<String, BumpError> {
        let (target, rc) = target
            .strip_suffix(" --rc")
            .map_or((target, false), |target| (target, true));
        Target::parse(target, rc)?
            .apply(&Version::new(current))
            .map(|version| version.as_str().to_owned())
    }

    #[test]
    fn keyword_targets_follow_the_script() {
        assert_eq!(bump("major", "0.3.9").unwrap(), "1.0.0");
        assert_eq!(bump("minor", "0.3.9").unwrap(), "0.4.0");
        assert_eq!(bump("patch", "0.3.9").unwrap(), "0.3.10");
        assert_eq!(bump("1.2.3", "0.3.9").unwrap(), "1.2.3");
    }

    #[test]
    fn an_explicit_version_must_be_greater() {
        for (target, current) in [
            ("0.3.0", "0.3.0"),
            ("0.2.9", "0.3.0"),
            ("0.3.0", "0.3.1"),
            ("0.4.0-rc.1", "0.4.0"),
            ("0.4.0-rc.1", "0.4.0-rc.2"),
        ] {
            assert!(
                matches!(bump(target, current), Err(BumpError::NotGreater { .. })),
                "{target} from {current}"
            );
        }
    }

    #[test]
    fn release_candidates_start_advance_and_finish() {
        assert_eq!(bump("minor --rc", "0.4.0").unwrap(), "0.5.0-rc.1");
        assert_eq!(bump("major --rc", "0.4.0").unwrap(), "1.0.0-rc.1");
        assert_eq!(bump("patch --rc", "0.4.0").unwrap(), "0.4.1-rc.1");
        assert_eq!(bump("rc", "0.5.0-rc.1").unwrap(), "0.5.0-rc.2");
        assert_eq!(bump("rc", "0.5.0-rc.9").unwrap(), "0.5.0-rc.10");
        assert_eq!(bump("final", "0.5.0-rc.2").unwrap(), "0.5.0");
        assert_eq!(bump("0.5.0", "0.5.0-rc.2").unwrap(), "0.5.0");
        assert_eq!(bump("0.5.0-rc.3", "0.4.0").unwrap(), "0.5.0-rc.3");
        assert_eq!(bump("0.5.0-rc.3", "0.5.0-rc.1").unwrap(), "0.5.0-rc.3");
        assert_eq!(
            bump("patch", "0.5.0-rc.2"),
            Err(BumpError::NotFinal(Version::new("0.5.0-rc.2")))
        );
        assert_eq!(
            bump("rc", "0.5.0"),
            Err(BumpError::NotCandidate(Version::new("0.5.0")))
        );
        assert_eq!(
            bump("final", "0.5.0-beta.1"),
            Err(BumpError::NotCandidate(Version::new("0.5.0-beta.1")))
        );
        assert_eq!(
            Target::parse("rc", true),
            Err(BumpError::RcFlag("rc".into()))
        );
        assert_eq!(
            Target::parse("1.0.0", true),
            Err(BumpError::RcFlag("1.0.0".into()))
        );
    }

    #[test]
    fn a_release_follows_its_pre_releases_but_keywords_need_a_plain_version() {
        assert_eq!(bump("0.4.0", "0.4.0-rc.1").unwrap(), "0.4.0");
        assert_eq!(bump("0.4.0", "0.4.0-dev").unwrap(), "0.4.0");
        assert!(matches!(
            bump("0.4.0", "0.4.0+build.7"),
            Err(BumpError::NotGreater { .. })
        ));
        assert_eq!(
            bump("patch", "0.4.0-dev"),
            Err(BumpError::NotPlain(Version::new("0.4.0-dev")))
        );
        assert_eq!(
            bump("1.0.0", "next"),
            Err(BumpError::NotSemver(Version::new("next")))
        );
    }

    #[test]
    fn a_target_is_a_keyword_or_a_release_version() {
        for bad in [
            "1.0",
            "v1.0.0",
            "1.0.0-beta.1",
            "1.0.0-rc.0",
            "premajor",
            "",
            "01.0.0x",
        ] {
            assert_eq!(
                Target::parse(bad, false),
                Err(BumpError::Target(bad.into())),
                "{bad}"
            );
        }
        assert_eq!(
            Target::parse("1.0.0-rc.2", false),
            Ok(Target::Exact(Version::new("1.0.0-rc.2")))
        );
    }

    #[test]
    fn pre_release_precedence_follows_semver() {
        let order = [
            "1.0.0-alpha",
            "1.0.0-alpha.1",
            "1.0.0-alpha.beta",
            "1.0.0-beta",
            "1.0.0-beta.2",
            "1.0.0-beta.11",
            "1.0.0-rc.1",
            "1.0.0",
        ];
        for pair in order.windows(2) {
            let low = Semver::parse(pair[0]).unwrap();
            let high = Semver::parse(pair[1]).unwrap();
            assert_eq!(high.precedence(&low), Ordering::Greater, "{pair:?}");
        }
    }

    #[test]
    fn templates_know_five_placeholders() {
        let template = Template::new(
            "bump.title",
            "v{version} from {previous} as {tag} (#{issue}) {closes}",
        )
        .unwrap();
        assert!(template.uses_issue());
        let values = Values {
            version: Version::new("1.1.0"),
            previous: Version::new("1.0.0"),
            tag: "v1.1.0".into(),
            issue: Some(9),
            pins_follow: false,
        };
        assert_eq!(
            template.render(&values),
            "v1.1.0 from 1.0.0 as v1.1.0 (#9) Closes"
        );
        let candidate = Values {
            version: Version::new("1.1.0-rc.1"),
            ..values.clone()
        };
        assert_eq!(
            template.render(&candidate),
            "v1.1.0-rc.1 from 1.0.0 as v1.1.0 (#9) Refs"
        );
        let other = Values {
            version: Version::new("next"),
            ..values.clone()
        };
        assert!(template.render(&other).ends_with("Closes"));
        assert_eq!(
            Template::new("bump.branch", "release/{verison}"),
            Err(ReleaseError::Placeholder {
                setting: "bump.branch",
                placeholder: "verison".into(),
                allowed: PLACEHOLDER_LIST,
            })
        );
        assert!(Template::new("bump.body", "json {\"a\": 1} and {} stay").is_ok());
        assert_eq!(
            Template::new("bump.title", " "),
            Err(ReleaseError::Blank("bump.title"))
        );
    }

    #[test]
    fn the_defaults_reproduce_the_script_and_need_an_issue() {
        let bump = Bump::default();
        assert_eq!(bump.base(), "main");
        assert!(bump.needs_issue());
        assert!(bump.verify().is_empty());
        let values = Values {
            version: Version::new("0.4.0"),
            previous: Version::new("0.3.0"),
            tag: "v0.4.0".into(),
            issue: Some(90),
            pins_follow: false,
        };
        assert_eq!(bump.branch().render(&values), "chore/90");
        assert_eq!(
            bump.title().render(&values),
            "chore: bump version to 0.4.0 (#90)"
        );
        assert!(bump.body().render(&values).ends_with("\n\nCloses #90"));
        let free = Template::new("t", "release {version}").unwrap();
        let custom = Bump::new("trunk", free.clone(), free.clone(), free, Vec::new()).unwrap();
        assert!(!custom.needs_issue());
    }

    #[test]
    fn dates_are_checked_and_computed_in_utc() {
        assert_eq!(
            ReleaseDate::parse("2024-02-29").unwrap().as_str(),
            "2024-02-29"
        );
        for bad in [
            "2023-02-29",
            "09-11-2026",
            "2026-13-01",
            "2026-1-01",
            "2026-11-00",
            "",
        ] {
            assert_eq!(ReleaseDate::parse(bad), Err(DateError(bad.into())), "{bad}");
        }
        assert_eq!(ReleaseDate::from_unix_seconds(0).as_str(), "1970-01-01");
        assert_eq!(
            ReleaseDate::from_unix_seconds(1_709_164_800).as_str(),
            "2024-02-29"
        );
        assert_eq!(
            ReleaseDate::from_unix_seconds(1_798_761_599).as_str(),
            "2026-12-31"
        );
    }
}
