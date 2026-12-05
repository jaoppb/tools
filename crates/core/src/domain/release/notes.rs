//! Release notes from a Keep a Changelog file: the section of one version, with the relative
//! links of the repository made absolute at the release tag.
//!
//! A release page resolves a relative link against `/<owner>/<repo>/releases/tag/`, so
//! `[guide](docs/migrations/v0.3.0.md)` breaks there while it works in the file view of
//! `CHANGELOG.md`. Inline links `[text](path)` and reference definitions `[id]: path` whose target
//! has no URL scheme and is not a bare `#anchor` become
//! `https://github.com/<owner>/<repo>/blob/<tag>/<path>` (images `![alt](path)` use `raw/`
//! instead of `blob/`). A leading `/` means the repository root and a `?query` or `#fragment`
//! suffix is kept. Fenced code blocks are left alone, and so are `code spans`, which are found by
//! pairing the backticks of each line. Footnotes `[^n]: text`, `<bracketed targets>`, links split
//! over lines and fences indented four spaces or more (in nested list items) are not handled.
//!
//! This layer imports only `std`: whether a rewritten path exists at the tag is for the caller,
//! which gets them from [`Notes::paths`].

use super::Version;

/// Why release notes cannot be made.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NotesError {
    /// The changelog has no `## [<version>]` heading.
    #[error("the changelog has no '## [{0}]' section")]
    Missing(Version),
    /// The section has no content.
    #[error("the '## [{0}]' section of the changelog is empty")]
    Empty(Version),
    /// The repository is not `<owner>/<repo>`.
    #[error("'{0}' is not <owner>/<repo>")]
    Repository(String),
}

/// A published section: its text with absolute links, and the repository paths those links name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notes {
    text: String,
    paths: Vec<String>,
}

impl Notes {
    /// The section body, without its heading, ending in a newline.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The distinct, sorted repository paths the rewritten links point at (without `?query` or
    /// `#fragment`), which should exist in the tagged checkout.
    #[must_use]
    pub fn paths(&self) -> &[String] {
        &self.paths
    }
}

/// The notes of `version` in `changelog`, with links absolute for `repository` (`<owner>/<repo>`)
/// at `tag`.
///
/// # Errors
///
/// Returns [`NotesError`] when the repository is malformed or the version has no section, or an
/// empty one.
pub fn notes(
    changelog: &str,
    version: &Version,
    repository: &str,
    tag: &str,
) -> Result<Notes, NotesError> {
    if !valid_repository(repository) {
        return Err(NotesError::Repository(repository.to_owned()));
    }
    let body = section(changelog, version)?;
    let base = format!("https://github.com/{repository}");
    let mut paths = Vec::new();
    let text = rewrite_links(&body, &base, tag, &mut paths);
    paths.sort();
    paths.dedup();
    Ok(Notes { text, paths })
}

/// `<owner>/<repo>` of a git remote URL (`https://host/o/r(.git)`, `git@host:o/r(.git)`,
/// `ssh://git@host/o/r(.git)`); `None` when it has no such tail.
#[must_use]
pub fn repository_of_url(url: &str) -> Option<String> {
    let url = url.trim().trim_end_matches('/');
    let url = url.strip_suffix(".git").unwrap_or(url);
    let tail = match url.split_once("://") {
        Some((_, rest)) => rest.split_once('/')?.1,
        None => url.rsplit_once(':')?.1,
    };
    let mut parts = tail.rsplit('/');
    let repo = parts.next()?;
    let owner = parts.next()?;
    let found = format!("{owner}/{repo}");
    valid_repository(&found).then_some(found)
}

fn valid_repository(text: &str) -> bool {
    let name = |part: &str| {
        !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    };
    text.split_once('/')
        .is_some_and(|(owner, repo)| name(owner) && name(repo))
}

/// The body of the `## [<version>]` section: up to the next `## ` heading, without the compare
/// link definitions that close the file and without blank lines around it.
fn section(changelog: &str, version: &Version) -> Result<String, NotesError> {
    let heading = format!("## [{}]", version.as_str());
    let mut lines = changelog.lines();
    let found = lines.any(|line| {
        line.strip_prefix(&heading)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', '\t']))
    });
    if !found {
        return Err(NotesError::Missing(version.clone()));
    }
    let mut body: Vec<&str> = lines.take_while(|line| !line.starts_with("## ")).collect();
    while body
        .last()
        .is_some_and(|line| line.trim().is_empty() || is_compare_link(line))
    {
        body.pop();
    }
    let body = body.join("\n");
    let body = body.trim_matches('\n');
    if body.trim().is_empty() {
        return Err(NotesError::Empty(version.clone()));
    }
    Ok(body.to_owned())
}

/// A compare link definition such as `[0.3.0]: https://host/compare/a...b` or `[Unreleased]: ...`,
/// which closes a Keep a Changelog file; a section's own reference definitions are not these.
fn is_compare_link(line: &str) -> bool {
    definition_head(line).is_some_and(|head| {
        let id = &line[line.find('[').map_or(0, |at| at + 1)..];
        (id.starts_with("Unreleased]") || id.starts_with(|c: char| c.is_ascii_digit()))
            && line[head..].split_whitespace().count() == 1
    })
}

/// The length of `[id]:` and the blanks after it, when the line (up to three spaces of indent)
/// is a reference definition and not a `[^footnote]:`.
fn definition_head(line: &str) -> Option<usize> {
    let indent = line.len() - line.trim_start_matches(' ').len();
    if indent > 3 {
        return None;
    }
    let rest = &line[indent..];
    let inner = rest.strip_prefix('[')?;
    if inner.starts_with(['^', ']']) {
        return None;
    }
    let close = inner.find(']')?;
    let after = inner[close + 1..].strip_prefix(':')?;
    let blanks = after.len() - after.trim_start_matches([' ', '\t']).len();
    Some(indent + 1 + close + 1 + 1 + blanks)
}

/// Makes the relative links of `text` absolute, noting the paths they name in `paths`.
fn rewrite_links(text: &str, base: &str, tag: &str, paths: &mut Vec<String>) -> String {
    let mut fence: Option<String> = None;
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        if let Some(open) = &fence {
            if closes_fence(line, open) {
                fence = None;
            }
            out.push(line.to_owned());
        } else if let Some(open) = opens_fence(line) {
            fence = Some(open);
            out.push(line.to_owned());
        } else if let Some(rewritten) = definition(line, base, tag, paths) {
            out.push(rewritten);
        } else {
            out.push(prose(line, base, tag, paths));
        }
    }
    let mut result = out.join("\n");
    result.push('\n');
    result
}

/// A fence closes only on a run of its own character at least as long as the opener, alone on
/// its line.
fn closes_fence(line: &str, open: &str) -> bool {
    let indent = line.len() - line.trim_start_matches(' ').len();
    if indent > 3 {
        return false;
    }
    let run = line[indent..].trim_end_matches([' ', '\t']);
    let Some(first) = run.chars().next() else {
        return false;
    };
    matches!(first, '`' | '~')
        && run.chars().all(|c| c == first)
        && open.starts_with(first)
        && run.len() >= open.len()
}

/// The opening run of a fence: up to three spaces, then three or more backticks or tildes. A
/// backtick run with another backtick later on the line opens a code span instead.
fn opens_fence(line: &str) -> Option<String> {
    let indent = line.len() - line.trim_start_matches(' ').len();
    if indent > 3 {
        return None;
    }
    let rest = &line[indent..];
    let first = rest.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let run = rest.len() - rest.trim_start_matches(first).len();
    if run < 3 {
        return None;
    }
    if first == '`' && rest[run..].contains('`') {
        return None;
    }
    Some(rest[..run].to_owned())
}

/// A reference definition line whose target is relative, rewritten; `None` for any other line.
fn definition(line: &str, base: &str, tag: &str, paths: &mut Vec<String>) -> Option<String> {
    let head = definition_head(line)?;
    let rest = &line[head..];
    let target = rest.split([' ', '\t']).next().unwrap_or("");
    relative(target).then(|| {
        format!(
            "{}{}{}",
            &line[..head],
            absolute(target, "blob", base, tag, paths),
            &rest[target.len()..]
        )
    })
}

/// A line of prose: links are rewritten outside `code spans` (odd pieces between backticks).
fn prose(line: &str, base: &str, tag: &str, paths: &mut Vec<String>) -> String {
    line.split('`')
        .enumerate()
        .map(|(index, piece)| {
            if index % 2 == 0 {
                inline(piece, base, tag, paths)
            } else {
                piece.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("`")
}

/// Rewrites every inline link and image target in `text`, a stretch outside code spans.
fn inline(text: &str, base: &str, tag: &str, paths: &mut Vec<String>) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find("](") {
        let after = at + 2;
        let target_length = rest[after..]
            .find(|c: char| c == ')' || c.is_whitespace())
            .unwrap_or(rest.len() - after);
        let target = &rest[after..after + target_length];
        let before = &rest[..after];
        out.push_str(before);
        if relative(target) {
            let kind = if is_image(before) { "raw" } else { "blob" };
            out.push_str(&absolute(target, kind, base, tag, paths));
        } else {
            out.push_str(target);
        }
        rest = &rest[after + target_length..];
    }
    out.push_str(rest);
    out
}

/// Whether the link text that ends with `](` opens with `![`.
fn is_image(before: &str) -> bool {
    let Some(label) = before.strip_suffix("](") else {
        return false;
    };
    let tail = label.rfind(']').map_or(label, |close| &label[close + 1..]);
    tail.contains("![")
}

/// A target to rewrite: not empty, no scheme (`http:`, `mailto:`, ...), not `//host`, not
/// `#anchor`, not `<bracketed>`.
fn relative(target: &str) -> bool {
    let scheme = target.split_once(':').is_some_and(|(name, _)| {
        name.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'))
    });
    !target.is_empty()
        && !scheme
        && !target.starts_with("//")
        && !target.starts_with('#')
        && !target.starts_with('<')
}

fn absolute(target: &str, kind: &str, base: &str, tag: &str, paths: &mut Vec<String>) -> String {
    let mut path = target;
    while let Some(stripped) = path.strip_prefix("./").or_else(|| path.strip_prefix('/')) {
        path = stripped;
    }
    let file = path.split(['?', '#']).next().unwrap_or("");
    if !file.is_empty() {
        paths.push(file.to_owned());
    }
    format!("{base}/{kind}/{tag}/{path}")
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLOB: &str = "https://github.com/acme/tools/blob/v1.2.3";

    fn version() -> Version {
        Version::new("1.2.3")
    }

    /// The notes of a one-section changelog whose body is `body`.
    fn rewritten(body: &str) -> Notes {
        let changelog = format!("## [Unreleased]\n\n## [1.2.3] - 2026-01-01\n\n{body}\n");
        notes(&changelog, &version(), "acme/tools", "v1.2.3").unwrap()
    }

    fn expect(name: &str, input: &str, want: &str) {
        assert_eq!(rewritten(input).text(), format!("{want}\n"), "{name}");
    }

    #[test]
    fn rewrites_an_inline_link() {
        expect(
            "inline",
            "> **Migration guide:** [v0.2.0 → v0.3.0](docs/migrations/v0.3.0.md).",
            &format!("> **Migration guide:** [v0.2.0 → v0.3.0]({BLOB}/docs/migrations/v0.3.0.md)."),
        );
    }

    #[test]
    fn rewrites_every_link_on_a_line() {
        expect(
            "every",
            "[a](README.md) and [b](./docs/migrations/v0.3.0.md)",
            &format!("[a]({BLOB}/README.md) and [b]({BLOB}/docs/migrations/v0.3.0.md)"),
        );
    }

    #[test]
    fn a_leading_slash_is_the_repository_root() {
        expect("root", "[a](/README.md)", &format!("[a]({BLOB}/README.md)"));
    }

    #[test]
    fn keeps_a_fragment_and_a_link_title() {
        expect(
            "fragment",
            "[a](README.md#install \"Install\")",
            &format!("[a]({BLOB}/README.md#install \"Install\")"),
        );
    }

    #[test]
    fn rewrites_a_reference_definition() {
        expect(
            "definition",
            "- see the guide\n[guide]: docs/migrations/v0.3.0.md",
            &format!("- see the guide\n[guide]: {BLOB}/docs/migrations/v0.3.0.md"),
        );
        expect(
            "no space",
            "- see the guide\n[guide]:README.md",
            &format!("- see the guide\n[guide]:{BLOB}/README.md"),
        );
    }

    #[test]
    fn points_an_image_at_raw() {
        expect(
            "image",
            "![logo](logo.png)",
            "![logo](https://github.com/acme/tools/raw/v1.2.3/logo.png)",
        );
    }

    #[test]
    fn leaves_absolute_links_and_anchors_alone() {
        for same in [
            "[k](https://keepachangelog.com/en/1.1.0/) [m](mailto:a@b.c) [p](//host/x)",
            "[top](#changelog)",
            "[0.3.0]: https://github.com/acme/tools/compare/v0.2.0...v0.3.0 trailing",
            "[^1]: See the guide.",
            "- `tools repo check` fails on drift (#1, #2)",
        ] {
            expect(same, same, same);
        }
    }

    #[test]
    fn leaves_code_spans_alone() {
        expect(
            "spans",
            "Links `docs/migrations/<version>.md` and `[x](y.md)`, then [a](README.md)",
            &format!(
                "Links `docs/migrations/<version>.md` and `[x](y.md)`, then [a]({BLOB}/README.md)"
            ),
        );
    }

    #[test]
    fn leaves_fenced_code_alone() {
        for (name, input) in [
            ("fence", "```md\n[x](y.md)\n```"),
            ("own marker", "~~~\n```\n[x](y.md)\n~~~"),
            ("as long as the opener", "````\n```\n[x](y.md)\n````"),
        ] {
            expect(
                name,
                &format!("{input}\n[a](README.md)"),
                &format!("{input}\n[a]({BLOB}/README.md)"),
            );
        }
    }

    #[test]
    fn a_line_opening_with_a_code_span_is_no_fence() {
        expect(
            "span",
            "```x``` is new\n[a](README.md)",
            &format!("```x``` is new\n[a]({BLOB}/README.md)"),
        );
    }

    #[test]
    fn lists_each_rewritten_path_once_without_query_or_fragment() {
        let found = rewritten("[a](README.md#x) [b](README.md) [c](./docs/g.md?raw=1) [d](#top)");
        assert_eq!(found.paths(), ["README.md", "docs/g.md"]);
    }

    #[test]
    fn the_section_ends_at_the_next_heading_and_drops_the_trailing_links() {
        let changelog = "# Changelog\n\n## [Unreleased]\n\n- later\n\n## [1.2.3] - 2026-01-01\n\n### Added\n\n- a\n\n## [1.2.2] - 2026-01-00\n\n- old\n\n[Unreleased]: https://x/compare/v1.2.3...HEAD\n[1.2.3]: https://x/compare/v1.2.2...v1.2.3\n";
        let found = notes(changelog, &version(), "acme/tools", "v1.2.3").unwrap();
        assert_eq!(found.text(), "### Added\n\n- a\n");
        let last = notes(changelog, &Version::new("1.2.2"), "acme/tools", "v1.2.2").unwrap();
        assert_eq!(last.text(), "- old\n");
    }

    #[test]
    fn a_release_candidate_has_its_own_section() {
        let changelog = "## [1.2.3-rc.1] - 2026-01-01\n\n- rc\n\n## [1.2.2]\n\n- old\n";
        let found = notes(
            changelog,
            &Version::new("1.2.3-rc.1"),
            "acme/tools",
            "v1.2.3-rc.1",
        );
        assert_eq!(found.unwrap().text(), "- rc\n");
        assert_eq!(
            notes(changelog, &Version::new("1.2.3"), "acme/tools", "v1.2.3"),
            Err(NotesError::Missing(Version::new("1.2.3")))
        );
    }

    #[test]
    fn an_empty_section_is_refused() {
        let changelog = "## [1.2.3] - 2026-01-01\n\n\n## [1.2.2]\n\n- old\n";
        assert_eq!(
            notes(changelog, &version(), "acme/tools", "v1.2.3"),
            Err(NotesError::Empty(version()))
        );
    }

    #[test]
    fn a_malformed_repository_is_refused() {
        for repository in ["not-a-repo", "a/b/c", "a/", "/b", "a b/c"] {
            assert_eq!(
                notes("## [1.2.3]\n\n- a\n", &version(), repository, "v1.2.3"),
                Err(NotesError::Repository(repository.to_owned())),
                "{repository}"
            );
        }
    }

    #[test]
    fn reads_the_repository_of_a_remote_url() {
        for url in [
            "https://github.com/acme/tools.git",
            "https://github.com/acme/tools",
            "git@github.com:acme/tools.git",
            "ssh://git@github.com/acme/tools.git",
            "https://github.com/acme/tools/",
        ] {
            assert_eq!(
                repository_of_url(url).as_deref(),
                Some("acme/tools"),
                "{url}"
            );
        }
        assert_eq!(repository_of_url("/srv/git/tools.git"), None);
    }
}
