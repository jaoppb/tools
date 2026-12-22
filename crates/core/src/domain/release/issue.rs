//! The release's bump issue: the `[release.issue]` settings, the texts it is filed with, the
//! marker that finds it again and the rule that says which open issue is the one.
//!
//! There is one bump issue per release `X.Y.Z`, shared by its release candidates and the final
//! release, so the *issue version* is the release core of the version being bumped to.

use super::{ReleaseError, Version};

/// The placeholders an issue title or body may use.
pub const PLACEHOLDERS: [&str; 5] = ["version", "previous", "tag", "milestone", "base"];

/// The placeholders an issue text may use, as the error lists them.
pub const PLACEHOLDER_LIST: &str = "{version}, {previous}, {tag}, {milestone} or {base}";

/// The default issue title.
pub const DEFAULT_TITLE: &str = "chore: bump version to {version}";

/// The default issue body.
pub const DEFAULT_BODY: &str = "### Description\n\nRelease `{tag}` from `{base}` (currently `{previous}`).\n\nRun `tools release bump {version} --issue <this issue>` to open the bump pull request; merging it tags `{tag}` and publishes the release.\n\n### Dependencies\n\nNone.\n\n### Definition of Done\n\n- [ ] Bump pull request merged\n- [ ] `{tag}` tagged and released\n- [ ] Milestone `{milestone}` closed";

/// The default body on a maintenance base `release/vX.Y`.
pub const MAINTENANCE_BODY: &str = "### Description\n\nRelease `{tag}` from `{base}` (currently `{previous}`).\n\nRun `tools release bump {version} --base {base} --issue <this issue>` to open the bump pull request; merging it tags `{tag}` and publishes the release.\n\nClose this issue by hand after the bump pull request merges: closing keywords do not fire on a base that is not the default branch.\n\n### Dependencies\n\nNone.\n\n### Definition of Done\n\n- [ ] Bump pull request merged\n- [ ] `{tag}` tagged and released\n- [ ] Milestone `{milestone}` closed";

/// `X.Y` of a maintenance base `release/vX.Y`, `None` for any other branch.
#[must_use]
pub fn maintenance_line(base: &str) -> Option<&str> {
    let line = base.strip_prefix("release/v")?;
    let (major, minor) = line.split_once('.')?;
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    (digits(major) && digits(minor)).then_some(line)
}

/// The version a release's one bump issue is about: the release core `X.Y.Z` of `version`
/// (`0.8.0` for `0.8.0-rc.1`), or `version` as written when it is not a release version.
#[must_use]
pub fn issue_version(version: &Version) -> Version {
    version.release().map_or_else(
        || version.clone(),
        |release| {
            Version::new(format!(
                "{}.{}.{}",
                release.major, release.minor, release.patch
            ))
        },
    )
}

/// The last line of every body the command files; it finds the issue again.
#[must_use]
pub fn marker(version: &Version) -> String {
    format!("<!-- tools:release-issue version={} -->", version.as_str())
}

/// `body` with the marker as its last line, after a blank line.
#[must_use]
pub fn with_marker(body: &str, version: &Version) -> String {
    format!("{}\n\n{}", body.trim_end(), marker(version))
}

/// Whether an open issue is the bump issue: its body holds the marker line, or its title is
/// the rendered title (which catches an issue filed by hand).
#[must_use]
pub fn is_bump_issue(version: &Version, rendered_title: &str, title: &str, body: &str) -> bool {
    let marker = marker(version);
    title.trim() == rendered_title.trim() || body.lines().any(|line| line.trim() == marker)
}

/// A text with `{version}`, `{previous}`, `{tag}`, `{milestone}` and `{base}` placeholders.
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

    /// The text with every placeholder replaced.
    #[must_use]
    pub fn render(&self, values: &Values) -> String {
        self.0
            .replace("{version}", values.version.as_str())
            .replace("{previous}", values.previous.as_str())
            .replace("{tag}", &values.tag)
            .replace("{milestone}", &values.milestone)
            .replace("{base}", &values.base)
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
    /// `{version}`: the issue version.
    pub version: Version,
    /// `{previous}`: the current version at the base.
    pub previous: Version,
    /// `{tag}`: the release tag of the issue version.
    pub tag: String,
    /// `{milestone}`: the release's milestone title.
    pub milestone: String,
    /// `{base}`: the branch the release is made from.
    pub base: String,
}

/// Where the issue body comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Body {
    /// The built-in body.
    Default,
    /// `body`: the text in the config.
    Inline(Template),
    /// `body_file`: a file next to the config, read when the command runs.
    File(String),
}

/// `[release.issue]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    labels: Vec<String>,
    title: Template,
    body: Body,
    parent: Option<u64>,
}

impl Issue {
    /// The settings.
    ///
    /// # Errors
    ///
    /// Returns [`ReleaseError::Issue`] when `labels` is empty or holds a blank or repeated
    /// entry, when `body_file` is blank, or when `parent` is 0.
    pub fn new(
        labels: Vec<String>,
        title: Template,
        body: Body,
        parent: Option<u64>,
    ) -> Result<Self, ReleaseError> {
        if labels.is_empty() {
            return Err(ReleaseError::Issue(
                "`labels` must name at least one label".to_owned(),
            ));
        }
        for (index, label) in labels.iter().enumerate() {
            if label.trim().is_empty() {
                return Err(ReleaseError::Issue("`labels` has a blank label".to_owned()));
            }
            if labels[..index].contains(label) {
                return Err(ReleaseError::Issue(format!(
                    "`labels` names `{label}` twice"
                )));
            }
        }
        if matches!(&body, Body::File(file) if file.trim().is_empty()) {
            return Err(ReleaseError::Blank("issue.body_file"));
        }
        if parent == Some(0) {
            return Err(ReleaseError::Issue(
                "`parent` must be an issue number (1 or more)".to_owned(),
            ));
        }
        Ok(Self {
            labels,
            title,
            body,
            parent,
        })
    }

    /// The labels the issue gets.
    #[must_use]
    pub fn labels(&self) -> &[String] {
        &self.labels
    }

    /// The title template.
    #[must_use]
    pub const fn title(&self) -> &Template {
        &self.title
    }

    /// Where the body comes from.
    #[must_use]
    pub const fn body(&self) -> &Body {
        &self.body
    }

    /// The issue it becomes a sub-issue of, when set.
    #[must_use]
    pub const fn parent(&self) -> Option<u64> {
        self.parent
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values() -> Values {
        Values {
            version: Version::new("0.8.0"),
            previous: Version::new("0.7.0"),
            tag: "v0.8.0".into(),
            milestone: "v0.8.0".into(),
            base: "main".into(),
        }
    }

    #[test]
    fn the_issue_version_is_the_release_core() {
        for (version, issue) in [
            ("0.8.0", "0.8.0"),
            ("0.8.0-rc.1", "0.8.0"),
            ("1.0.0-rc.12", "1.0.0"),
            ("next", "next"),
            ("0.8.0-beta.1", "0.8.0-beta.1"),
        ] {
            assert_eq!(issue_version(&Version::new(version)).as_str(), issue);
        }
    }

    #[test]
    fn the_marker_is_the_last_line_and_finds_the_issue() {
        let version = Version::new("0.8.0");
        let body = with_marker("text\n\n", &version);
        assert_eq!(body, "text\n\n<!-- tools:release-issue version=0.8.0 -->");
        assert!(is_bump_issue(&version, "t", "edited", &body));
        assert!(is_bump_issue(&version, "t", " t ", "no marker"));
        assert!(!is_bump_issue(&version, "t", "edited", "no marker"));
        let other = with_marker("text", &Version::new("0.9.0"));
        assert!(!is_bump_issue(&version, "t", "edited", &other));
    }

    #[test]
    fn templates_know_five_placeholders_and_refuse_others() {
        let template = Template::new(
            "issue.title",
            "{version} {previous} {tag} {milestone} {base}",
        )
        .unwrap();
        assert_eq!(template.render(&values()), "0.8.0 0.7.0 v0.8.0 v0.8.0 main");
        for word in ["issue", "closes", "verison"] {
            assert_eq!(
                Template::new("issue.body", format!("a {{{word}}}")),
                Err(ReleaseError::Placeholder {
                    setting: "issue.body",
                    placeholder: word.into(),
                    allowed: PLACEHOLDER_LIST,
                })
            );
        }
        assert_eq!(
            Template::new("issue.title", " "),
            Err(ReleaseError::Blank("issue.title"))
        );
    }

    #[test]
    fn the_built_in_texts_use_only_known_placeholders() {
        for text in [DEFAULT_TITLE, DEFAULT_BODY, MAINTENANCE_BODY] {
            assert!(Template::new("issue", text).is_ok(), "{text}");
        }
    }

    #[test]
    fn a_maintenance_base_names_its_line() {
        assert_eq!(maintenance_line("release/v0.3"), Some("0.3"));
        for other in ["main", "release/0.3", "release/v0", "release/v0.3.1"] {
            assert_eq!(maintenance_line(other), None, "{other}");
        }
    }

    #[test]
    fn the_settings_need_clean_labels_and_a_real_parent() {
        let title = || Template::new("issue.title", DEFAULT_TITLE).unwrap();
        let make = |labels: &[&str], parent| {
            Issue::new(
                labels.iter().map(|label| (*label).to_owned()).collect(),
                title(),
                Body::Default,
                parent,
            )
        };
        assert!(make(&["type:chore"], Some(4)).is_ok());
        for bad in [&[][..], &[" "], &["a", "a"]] {
            assert!(
                matches!(make(bad, None), Err(ReleaseError::Issue(_))),
                "{bad:?}"
            );
        }
        assert!(matches!(make(&["a"], Some(0)), Err(ReleaseError::Issue(_))));
        assert_eq!(
            Issue::new(vec!["a".into()], title(), Body::File(" ".into()), None),
            Err(ReleaseError::Blank("issue.body_file"))
        );
    }
}
