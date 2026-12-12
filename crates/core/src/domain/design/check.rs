//! The checks of `tools design check`, over files already read.

use std::collections::{BTreeMap, BTreeSet};

use super::{Design, ExtraGroup, Finding, GroupKind, Mapping, Severity, Token, TokenSet, Value};

/// The statuses a platform mapping may have.
const STATUSES: [&str; 3] = ["differs", "match", "missing"];
/// The built-in group of theme colors.
pub const COLOR: &str = "color";
/// The built-in group of text styles.
pub const TYPOGRAPHY: &str = "typography";
/// The fields a text style has.
pub const TYPOGRAPHY_FIELDS: [&str; 4] = ["fontFamily", "fontWeight", "fontSize", "lineHeight"];
/// The built-in groups that hold no checked value.
const PLAIN: [&str; 3] = ["radius", "spacing", "effects"];

/// Everything a check reads, already loaded from disk.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Sources {
    /// Problems found while reading the files (unparsable token file, for example).
    pub problems: Vec<Finding>,
    /// The parsed token file, `None` when it could not be read.
    pub tokens: Option<TokenSet>,
    /// Configured files that do not exist.
    pub missing: Vec<String>,
    /// The `docs` files, as (path, text).
    pub docs: Vec<(String, String)>,
    /// The `*.md` files of the surfaces directory, by file stem, as (path, text).
    pub surfaces: BTreeMap<String, (String, String)>,
    /// The CSS files of each platform, as (path, text).
    pub css: BTreeMap<String, Vec<(String, String)>>,
    /// The current rule catalogue, rendered as the checked-in copies must be.
    pub rules_expected: String,
    /// The checked-in copies of the catalogue, as (path, text); `None` when the file is absent.
    pub rules_copies: Vec<(String, Option<String>)>,
}

/// `true` for `#rrggbb` and `#rrggbbaa` in lowercase.
#[must_use]
pub fn is_hex(value: &str) -> bool {
    value.strip_prefix('#').is_some_and(|digits| {
        matches!(digits.len(), 6 | 8)
            && digits
                .bytes()
                .all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f'))
    })
}

/// Runs every check and returns the findings, in a stable order.
#[must_use]
pub fn check(design: &Design, sources: &Sources) -> Vec<Finding> {
    let mut run = Run {
        design,
        findings: sources.problems.clone(),
    };
    for path in &sources.missing {
        run.push(
            "design/file-missing",
            path,
            1,
            format!("missing file: {path}"),
            "create the file or fix its path in [design]".to_owned(),
        );
    }
    let Some(tokens) = sources
        .tokens
        .as_ref()
        .filter(|_| sources.missing.is_empty())
    else {
        return run.findings;
    };
    let code_hexes = css_hexes(sources);
    run.tokens(tokens, &code_hexes);
    run.docs(tokens, sources);
    run.surfaces(tokens, sources);
    run.rules_copies(sources);
    run.findings
}

struct Run<'a> {
    design: &'a Design,
    findings: Vec<Finding>,
}

impl Run<'_> {
    fn push(&mut self, id: &'static str, file: &str, line: usize, message: String, hint: String) {
        let default = if id == "design/unknown-group" {
            Severity::Warning
        } else {
            Severity::Error
        };
        let severity = self.design.severities.get(id).copied().unwrap_or(default);
        self.findings.push(Finding {
            id,
            severity,
            file: file.to_owned(),
            line,
            message,
            hint,
        });
    }

    fn tokens(&mut self, tokens: &TokenSet, code_hexes: &BTreeMap<String, BTreeSet<String>>) {
        let file = self.design.tokens.clone();
        let known: BTreeSet<&str> = [COLOR, TYPOGRAPHY]
            .into_iter()
            .chain(PLAIN)
            .chain(self.design.groups.iter().map(|group| group.name.as_str()))
            .collect();
        for group in &tokens.groups {
            if !known.contains(group.name.as_str()) {
                self.push(
                    "design/unknown-group",
                    &file,
                    group.tokens.first().map_or(1, |token| token.line),
                    format!("group `{}` is not declared", group.name),
                    format!("declare [design.groups.{}] or remove the group", group.name),
                );
            }
        }
        for group in &tokens.groups {
            let extra = self
                .design
                .groups
                .iter()
                .find(|extra| extra.name == group.name);
            for token in &group.tokens {
                self.name(token, extra.and_then(|extra| extra.collection.as_deref()));
                self.value(&group.name, extra, token);
                self.platforms(token, code_hexes);
            }
        }
        for extra in &self.design.groups.clone() {
            for key in &extra.required {
                let present = tokens
                    .group(&extra.name)
                    .is_some_and(|group| group.tokens.iter().any(|token| &token.key == key));
                if !present {
                    self.push(
                        "design/token-required-missing",
                        &file,
                        1,
                        format!("{}: missing token {key}", extra.name),
                        format!("add token `{key}` to the `{}` group", extra.name),
                    );
                }
            }
        }
        if self.design.require_gaps && tokens.gaps.is_empty() {
            self.push(
                "design/gaps-empty",
                &file,
                1,
                "gaps must not be empty".to_owned(),
                "list the known design/code gaps under $extensions.\"tools.design\".gaps, or set require_gaps = false".to_owned(),
            );
        }
    }

    fn name(&mut self, token: &Token, collection: Option<&str>) {
        let file = self.design.tokens.clone();
        if self.design.name_matches_key && token.name.as_deref() != Some(token.key.as_str()) {
            self.push(
                "design/token-name-mismatch",
                &file,
                token.line,
                format!("{}: design name must equal the key", token.key),
                format!("set $extensions.\"tools.design\".name to \"{}\"", token.key),
            );
        }
        if let Some(expected) = collection
            && token.collection.as_deref() != Some(expected)
        {
            self.push(
                "design/token-collection-mismatch",
                &file,
                token.line,
                format!("{}: collection must be {expected}", token.key),
                format!("set $extensions.\"tools.design\".collection to \"{expected}\""),
            );
        }
    }

    fn value(&mut self, group: &str, extra: Option<&ExtraGroup>, token: &Token) {
        let file = self.design.tokens.clone();
        let modes: Option<&[String]> = match extra {
            Some(extra) if extra.kind == GroupKind::Color => Some(if extra.modes.is_empty() {
                &self.design.themes
            } else {
                &extra.modes
            }),
            None if group == COLOR => Some(&self.design.themes),
            _ => None,
        };
        if let Some(modes) = modes {
            let modes = modes.to_vec();
            for mode in &modes {
                let value = match &token.value {
                    Value::Map(values) => values.get(mode),
                    _ => None,
                };
                if !value.is_some_and(|value| is_hex(value)) {
                    self.push(
                        "design/token-color-value",
                        &file,
                        token.line,
                        format!(
                            "{}: bad hex for {mode}: {}",
                            token.key,
                            value.map_or("none", String::as_str)
                        ),
                        format!("give `{mode}` a lowercase #rrggbb or #rrggbbaa value"),
                    );
                }
            }
        }
        if extra.is_some_and(|extra| extra.kind == GroupKind::Number) {
            match &token.value {
                Value::Number(Some(number), _) if *number > 0.0 => {}
                Value::Number(_, text) => self.push(
                    "design/token-number-value",
                    &file,
                    token.line,
                    format!("{}: value must be a positive number, got {text}", token.key),
                    "set $value to a positive number".to_owned(),
                ),
                _ => self.push(
                    "design/token-number-value",
                    &file,
                    token.line,
                    format!("{}: value must be a positive number", token.key),
                    "set $value to a positive number".to_owned(),
                ),
            }
        }
        if group == TYPOGRAPHY && extra.is_none() {
            for field in TYPOGRAPHY_FIELDS {
                let present =
                    matches!(&token.value, Value::Map(fields) if fields.contains_key(field));
                if !present {
                    self.push(
                        "design/token-typography-field",
                        &file,
                        token.line,
                        format!("{}: missing {field}", token.key),
                        format!("add {field} to the typography $value"),
                    );
                }
            }
        }
    }

    fn platforms(&mut self, token: &Token, code_hexes: &BTreeMap<String, BTreeSet<String>>) {
        let file = self.design.tokens.clone();
        let platforms: Vec<String> = self
            .design
            .platforms
            .iter()
            .filter(|(_, settings)| !settings.lint_only())
            .map(|(name, _)| name.clone())
            .collect();
        for platform in platforms {
            let mapping = token.platforms.get(&platform);
            let status = mapping.and_then(|mapping| mapping.status.as_deref());
            let Some(status) = status.filter(|status| STATUSES.contains(status)) else {
                self.push(
                    "design/platform-status",
                    &file,
                    token.line,
                    format!(
                        "{}: {platform}.status must be one of {STATUSES:?}",
                        token.key
                    ),
                    format!("set platforms.{platform}.status in the token's extension"),
                );
                continue;
            };
            let mapping = mapping.cloned().unwrap_or_default();
            if status != "missing" && mapping.target.as_deref().is_none_or(str::is_empty) {
                self.push(
                    "design/platform-target-missing",
                    &file,
                    token.line,
                    format!("{}: status {status} requires {platform}.target", token.key),
                    format!("set platforms.{platform}.target, or the status to `missing`"),
                );
            }
            self.code(token, &platform, &mapping, code_hexes.get(&platform));
        }
    }

    fn code(
        &mut self,
        token: &Token,
        platform: &str,
        mapping: &Mapping,
        hexes: Option<&BTreeSet<String>>,
    ) {
        let file = self.design.tokens.clone();
        for (theme, value) in &mapping.code {
            let designed = match &token.value {
                Value::Map(values) => values.get(theme),
                _ => None,
            };
            match value {
                Some(value) if is_hex(value) => {
                    if !hexes.is_some_and(|hexes| hexes.contains(value)) {
                        self.push(
                            "design/platform-code-unknown",
                            &file,
                            token.line,
                            format!(
                                "{}: quoted code value {value} ({theme}) not in the {platform} sources",
                                token.key
                            ),
                            format!("quote a value that exists in the {platform} css_files"),
                        );
                    } else if designed == Some(value) {
                        self.push(
                            "design/platform-code-equal",
                            &file,
                            token.line,
                            format!(
                                "{}: code value for {theme} equals the design value; drop it",
                                token.key
                            ),
                            format!("remove `{theme}` from platforms.{platform}.code"),
                        );
                    }
                }
                other => self.push(
                    "design/platform-code-hex",
                    &file,
                    token.line,
                    format!(
                        "{}: bad code hex for {theme}: {}",
                        token.key,
                        other.as_deref().unwrap_or("none")
                    ),
                    "quote a lowercase #rrggbb or #rrggbbaa value".to_owned(),
                ),
            }
        }
    }

    fn docs(&mut self, tokens: &TokenSet, sources: &Sources) {
        for (path, text) in &sources.docs {
            for key in tokens.keys() {
                if !text.contains(&format!("`{key}`")) {
                    self.push(
                        "design/docs-token-missing",
                        path,
                        1,
                        format!("{path} does not mention token `{key}`"),
                        format!("document `{key}` in {path}"),
                    );
                }
            }
            for gap in &tokens.gaps {
                if !text.contains(&format!("**{gap}**")) {
                    self.push(
                        "design/docs-gap-missing",
                        path,
                        1,
                        format!("{path} gaps section missing gap id {gap}"),
                        format!("add a **{gap}** entry to {path}"),
                    );
                }
            }
            let Some(colors) = tokens.group(COLOR) else {
                continue;
            };
            for token in &colors.tokens {
                if is_ramp(&token.key) {
                    continue;
                }
                let Value::Map(values) = &token.value else {
                    continue;
                };
                for theme in &self.design.themes.clone() {
                    if let Some(value) = values.get(theme)
                        && !text.contains(value.as_str())
                    {
                        self.push(
                            "design/docs-color-missing",
                            path,
                            1,
                            format!("{path} table lacks {} value {value} ({theme})", token.key),
                            format!(
                                "add {value} to the {} row of the tables in {path}",
                                token.key
                            ),
                        );
                    }
                }
            }
        }
    }

    fn surfaces(&mut self, tokens: &TokenSet, sources: &Sources) {
        let Some(surfaces) = self.design.surfaces.clone() else {
            return;
        };
        let known: BTreeSet<&str> = tokens.keys().collect();
        for name in &surfaces.required {
            let path = format!("{}/{name}.md", surfaces.dir.trim_end_matches('/'));
            let Some((path, text)) = sources.surfaces.get(name) else {
                self.push(
                    "design/surface-missing",
                    &path,
                    1,
                    format!("missing surface file: {path}"),
                    format!("create {path}"),
                );
                continue;
            };
            for section in &surfaces.sections {
                if !text.contains(&format!("## {section}")) {
                    self.push(
                        "design/surface-section-missing",
                        path,
                        1,
                        format!("{path}: missing section ## {section}"),
                        format!("add a `## {section}` heading"),
                    );
                }
            }
            let (found, any) = tokens_used(text, &surfaces.tokens_section);
            for (line, token) in &found {
                if !known.contains(token.as_str()) {
                    self.push(
                        "design/surface-unknown-token",
                        path,
                        *line,
                        format!("{path}: unknown token `{token}`"),
                        "name a token of the token file, or add the token".to_owned(),
                    );
                }
            }
            if any && found.is_empty() && !text.contains(&surfaces.not_designed) {
                let section = &surfaces.tokens_section;
                self.push(
                    "design/surface-no-tokens",
                    path,
                    1,
                    format!("{path}: no tokens parsed from '## {section}'"),
                    format!(
                        "list `- `token`` lines, or say \"{}\"",
                        surfaces.not_designed
                    ),
                );
            }
        }
        let required: BTreeSet<&str> = surfaces.required.iter().map(String::as_str).collect();
        let extra: Vec<&String> = sources
            .surfaces
            .keys()
            .filter(|stem| !required.contains(stem.as_str()))
            .collect();
        for stem in extra {
            let path = sources.surfaces[stem].0.clone();
            self.push(
                "design/surface-unexpected",
                &path,
                1,
                format!("unexpected surface file: {stem}"),
                "add the surface to [design.surfaces].required, or delete the file".to_owned(),
            );
        }
    }

    fn rules_copies(&mut self, sources: &Sources) {
        for (path, text) in &sources.rules_copies {
            let current = text
                .as_deref()
                .is_some_and(|text| text == sources.rules_expected);
            if !current {
                let finding = super::rules::stale_copy(
                    path,
                    text.is_none(),
                    self.design
                        .severities
                        .get("design/rules-copy-stale")
                        .copied()
                        .unwrap_or(Severity::Error),
                );
                self.findings.push(finding);
            }
        }
    }
}

/// A ramp step such as `color/secondary-60`, documented as a group.
fn is_ramp(key: &str) -> bool {
    key.rsplit_once('-').is_some_and(|(head, step)| {
        !head.is_empty() && !step.is_empty() && step.bytes().all(|byte| byte.is_ascii_digit())
    })
}

/// The `- `token`` lines under `## <section>`, with their 1-based lines; `true` when the section
/// exists.
fn tokens_used(text: &str, section: &str) -> (Vec<(usize, String)>, bool) {
    let heading = format!("## {section}");
    let mut found = Vec::new();
    let mut inside = false;
    let mut any = false;
    for (index, line) in text.lines().enumerate() {
        if line.starts_with("## ") {
            inside = line.contains(&heading) && !any;
            any |= inside;
            continue;
        }
        if inside
            && let Some(token) = line
                .strip_prefix("- `")
                .and_then(|rest| rest.strip_suffix('`'))
            && !token.contains('`')
            && !token.is_empty()
        {
            found.push((index + 1, token.to_owned()));
        }
    }
    (found, any)
}

/// Every `#rrggbb` and `#rrggbbaa` literal of each platform's CSS files, lowercased.
fn css_hexes(sources: &Sources) -> BTreeMap<String, BTreeSet<String>> {
    sources
        .css
        .iter()
        .map(|(platform, files)| {
            let hexes = files
                .iter()
                .flat_map(|(_, text)| hex_literals(text))
                .collect();
            (platform.clone(), hexes)
        })
        .collect()
}

fn hex_literals(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'#' {
            let digits = bytes[index + 1..]
                .iter()
                .take_while(|byte| byte.is_ascii_hexdigit())
                .count();
            if digits == 6 || digits == 8 {
                found.push(text[index..=index + digits].to_ascii_lowercase());
            }
            index += digits.max(1);
        } else {
            index += 1;
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::{hex_literals, is_hex, is_ramp, tokens_used};

    #[test]
    fn hex_accepts_six_and_eight_lowercase_digits_only() {
        assert!(is_hex("#00ff7f"));
        assert!(is_hex("#00ff7f80"));
        assert!(!is_hex("#00FF7F"));
        assert!(!is_hex("#fff"));
        assert!(!is_hex("00ff7f"));
    }

    #[test]
    fn a_ramp_key_ends_in_a_numeric_step() {
        assert!(is_ramp("color/secondary-60"));
        assert!(!is_ramp("color/on-primary"));
        assert!(!is_ramp("-5"));
    }

    #[test]
    fn css_hex_literals_are_found_and_lowercased() {
        assert_eq!(
            hex_literals("a{color:#AABBCC;b:#12345678;c:#abc;d:#1234567}"),
            vec!["#aabbcc", "#12345678"]
        );
    }

    #[test]
    fn tokens_used_reads_only_its_section() {
        let text = "## Route\n- `x`\n## Tokens used\n- `a`\ntext\n- `b`\n## Gaps\n- `c`\n";
        let (found, any) = tokens_used(text, "Tokens used");
        assert!(any);
        assert_eq!(found, vec![(4, "a".to_owned()), (6, "b".to_owned())]);
    }
}
