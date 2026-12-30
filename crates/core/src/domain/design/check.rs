//! The checks of `tools design check`, over files already read.

use std::collections::{BTreeMap, BTreeSet};

use super::compose::{self, ComposeTarget};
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
    /// Constants extracted from platform sources for platforms with `[design.platforms.<name>.extract]`.
    pub extracted: BTreeMap<String, ExtractedPlatform>,
    /// The current rule catalogue, rendered as the checked-in copies must be.
    pub rules_expected: String,
    /// The checked-in copies of the catalogue, as (path, text); `None` when the file is absent.
    pub rules_copies: Vec<(String, Option<String>)>,
    /// Rendered platform outputs and their committed contents for stale checking.
    pub generated: Vec<GeneratedOutput>,
}

/// A rendered platform output and the committed bytes on disk (if any), for stale checking.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedOutput {
    /// Relative path of the output file.
    pub path: String,
    /// Newly rendered bytes.
    pub expected: Vec<u8>,
    /// Committed bytes on disk, or `None` when the file is missing.
    pub actual: Option<Vec<u8>>,
}

/// Extracted constants for a platform that declares `[design.platforms.<name>.extract]`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ExtractedPlatform {
    /// Themes that have a declared extraction source (or extracted constants in `theme`-capture
    /// mode).
    pub compared_themes: BTreeSet<String>,
    /// Extracted constants per theme: `theme -> (constant_name -> normalised_value)`.
    pub constants: BTreeMap<String, BTreeMap<String, String>>,
    /// Duplicate constant names captured within a single theme.
    pub duplicates: Vec<DuplicateConstant>,
}

/// A constant name captured more than once in the same theme.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateConstant {
    /// Theme in which the duplicate appeared.
    pub theme: String,
    /// Constant name.
    pub name: String,
    /// File of the first capture.
    pub first_file: String,
    /// 1-based line of the first capture.
    pub first_line: usize,
    /// File of the duplicate capture.
    pub file: String,
    /// 1-based line of the duplicate capture.
    pub line: usize,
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
    run.extracted_platforms(sources);
    run.tokens(tokens, &code_hexes, sources);
    run.docs(tokens, sources);
    run.surfaces(tokens, sources);
    run.rules_copies(sources);
    run.generated_outputs(sources);
    run.findings
}

/// Checks rendered platform outputs against their committed bytes on disk, emitting
/// `design/generated-stale` for missing or differing files.
#[must_use]
pub fn check_generated(design: &Design, generated: &[GeneratedOutput]) -> Vec<Finding> {
    let severity = design
        .severities
        .get("design/generated-stale")
        .copied()
        .unwrap_or(Severity::Error);
    generated
        .iter()
        .filter(|output| output.actual.as_deref() != Some(output.expected.as_slice()))
        .map(|output| Finding {
            id: "design/generated-stale",
            severity,
            file: output.path.clone(),
            line: 1,
            message: if output.actual.is_none() {
                "generated output does not exist".to_owned()
            } else {
                "generated output is stale".to_owned()
            },
            hint: "run `tools design generate`".to_owned(),
        })
        .collect()
}

struct Run<'a> {
    design: &'a Design,
    findings: Vec<Finding>,
}

impl Run<'_> {
    fn push(&mut self, id: &'static str, file: &str, line: usize, message: String, hint: String) {
        let default = if matches!(
            id,
            "design/unknown-group" | "design/platform-theme-uncompared"
        ) {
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

    fn extracted_platforms(&mut self, sources: &Sources) {
        let platforms: Vec<(String, Option<String>)> = self
            .design
            .platforms
            .iter()
            .filter_map(|(name, settings)| {
                settings.extract.as_ref().map(|extract| {
                    let first_file = extract.files.first().cloned().or_else(|| {
                        if let super::ExtractThemes::Files(map) = &extract.themes {
                            map.values().next().and_then(|v| v.first()).cloned()
                        } else {
                            None
                        }
                    });
                    (name.clone(), first_file)
                })
            })
            .collect();
        for (platform, first_file) in platforms {
            let Some(extracted) = sources.extracted.get(&platform) else {
                continue;
            };
            for dup in &extracted.duplicates {
                self.push(
                    "design/platform-constant-duplicate",
                    &dup.file,
                    dup.line,
                    format!(
                        "platform `{platform}` ({}): duplicate constant `{}` (first seen at {}:{})",
                        dup.theme, dup.name, dup.first_file, dup.first_line
                    ),
                    format!("remove the duplicate `{}` declaration", dup.name),
                );
            }
            if extracted.constants.values().all(BTreeMap::is_empty) {
                let target_file = first_file.unwrap_or_else(|| self.design.tokens.clone());
                self.push(
                    "design/platform-extract-empty",
                    &target_file,
                    1,
                    format!("platform `{platform}`: extraction yielded zero constants"),
                    format!(
                        "check [design.platforms.{platform}.extract] files, themes, or pattern"
                    ),
                );
                continue;
            }
            for theme in self.design.themes.clone() {
                if !extracted.compared_themes.contains(&theme) {
                    let tokens_file = self.design.tokens.clone();
                    self.push(
                        "design/platform-theme-uncompared",
                        &tokens_file,
                        1,
                        format!(
                            "platform `{platform}`: theme `{theme}` has no extraction source and is not compared"
                        ),
                        format!("add `{theme}` to [design.platforms.{platform}.extract].themes"),
                    );
                }
            }
        }
    }

    fn tokens(
        &mut self,
        tokens: &TokenSet,
        code_hexes: &BTreeMap<String, BTreeSet<String>>,
        sources: &Sources,
    ) {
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
                self.platforms(&group.name, extra, token, code_hexes, sources);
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

    fn platforms(
        &mut self,
        group: &str,
        extra: Option<&ExtraGroup>,
        token: &Token,
        code_hexes: &BTreeMap<String, BTreeSet<String>>,
        sources: &Sources,
    ) {
        let file = self.design.tokens.clone();
        let is_color = extra.map_or(group == COLOR, |extra| extra.kind == GroupKind::Color);
        let platforms: Vec<(String, bool, bool, bool, bool, bool)> = self
            .design
            .platforms
            .iter()
            .filter(|(_, settings)| !settings.lint_only())
            .map(|(name, settings)| {
                let has_template = settings.has_template_output();
                let has_emitter = settings.has_emitter_output();
                (
                    name.clone(),
                    settings.extract.is_some(),
                    settings.extract.is_some() || !settings.outputs.is_empty(),
                    has_template || has_emitter,
                    has_template,
                    has_emitter,
                )
            })
            .collect();
        for (
            platform,
            has_extract,
            skip_code_unknown,
            suppress_target_unknown,
            has_template,
            has_emitter,
        ) in platforms
        {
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
            self.code(
                token,
                &platform,
                &mapping,
                code_hexes.get(&platform),
                skip_code_unknown,
            );
            if has_emitter
                && status != "missing"
                && let Some(target) = mapping.target.as_deref().filter(|t| !t.is_empty())
            {
                self.emitter_target(
                    group,
                    extra,
                    is_color,
                    token,
                    &platform,
                    target,
                    has_template,
                    has_extract
                        .then(|| sources.extracted.get(&platform))
                        .flatten(),
                );
            }
            if has_extract
                && status != "missing"
                && let Some(target) = mapping.target.as_deref().filter(|t| !t.is_empty())
                && let Some(extracted) = sources.extracted.get(&platform)
                && !extracted.constants.values().all(BTreeMap::is_empty)
            {
                self.extracted_mapping(
                    token,
                    &platform,
                    status,
                    target,
                    &mapping,
                    is_color,
                    extra,
                    extracted,
                    suppress_target_unknown,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn emitter_target(
        &mut self,
        group: &str,
        extra: Option<&ExtraGroup>,
        is_color: bool,
        token: &Token,
        platform: &str,
        target: &str,
        has_template: bool,
        extracted: Option<&ExtractedPlatform>,
    ) {
        let file = self.design.tokens.clone();
        match compose::classify_target(group, target) {
            ComposeTarget::ColorRole(_)
            | ComposeTarget::TypographySlot(_)
            | ComposeTarget::DimensionConst(_) => {}
            ComposeTarget::Unknown(reason) => {
                self.push(
                    "design/emitter-target-unknown",
                    &file,
                    token.line,
                    format!("{}: {platform}.target `{target}`: {reason}", token.key),
                    "use a known `material.<role>` / `material.<slot>`, or a valid Kotlin identifier for radius/spacing".to_owned(),
                );
            }
            ComposeTarget::Unhandled => {
                if has_template {
                    return;
                }
                let resolved_by_extract = extracted.is_some_and(|ext| {
                    if ext.compared_themes.is_empty()
                        || ext.constants.values().all(BTreeMap::is_empty)
                    {
                        return false;
                    }
                    if is_color {
                        let modes: Vec<String> = match extra {
                            Some(extra) if !extra.modes.is_empty() => extra.modes.clone(),
                            _ => self.design.themes.clone(),
                        };
                        ext.compared_themes
                            .iter()
                            .filter(|theme| modes.contains(*theme))
                            .all(|theme| {
                                ext.constants
                                    .get(theme)
                                    .is_some_and(|map| map.contains_key(target))
                            })
                    } else {
                        ext.compared_themes.iter().any(|theme| {
                            ext.constants
                                .get(theme)
                                .is_some_and(|map| map.contains_key(target))
                        })
                    }
                });
                if !resolved_by_extract {
                    self.push(
                        "design/emitter-target-unhandled",
                        &file,
                        token.line,
                        format!(
                            "{}: {platform}.target `{target}` is not handled by the Compose emitter, extraction, or a template output",
                            token.key
                        ),
                        format!(
                            "map `{target}` into `material.*`, add a template output, or extract `{target}` from hand-written sources"
                        ),
                    );
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn extracted_mapping(
        &mut self,
        token: &Token,
        platform: &str,
        status: &str,
        target: &str,
        mapping: &Mapping,
        is_color: bool,
        extra: Option<&ExtraGroup>,
        extracted: &ExtractedPlatform,
        suppress_target_unknown: bool,
    ) {
        let file = self.design.tokens.clone();
        if !is_color {
            let found = extracted.compared_themes.iter().any(|theme| {
                extracted
                    .constants
                    .get(theme)
                    .is_some_and(|map| map.contains_key(target))
            });
            if !found && !extracted.compared_themes.is_empty() && !suppress_target_unknown {
                self.push(
                    "design/platform-target-unknown",
                    &file,
                    token.line,
                    format!(
                        "{}: {platform}.target `{target}` not found in extracted constants",
                        token.key
                    ),
                    format!("declare `{target}` in {platform} sources or fix platforms.{platform}.target"),
                );
            }
            return;
        }
        let modes: Vec<String> = match extra {
            Some(extra) if !extra.modes.is_empty() => extra.modes.clone(),
            _ => self.design.themes.clone(),
        };
        for theme in &extracted.compared_themes {
            if !modes.contains(theme) {
                continue;
            }
            let Some(extracted_value) = extracted
                .constants
                .get(theme)
                .and_then(|map| map.get(target))
            else {
                if !suppress_target_unknown {
                    self.push(
                        "design/platform-target-unknown",
                        &file,
                        token.line,
                        format!(
                            "{}: {platform}.target `{target}` not found for theme {theme}",
                            token.key
                        ),
                        format!("declare `{target}` for {theme} in {platform} sources"),
                    );
                }
                continue;
            };
            let designed = match &token.value {
                Value::Map(values) => values.get(theme),
                _ => None,
            };
            let Some(designed_hex) = designed.filter(|v| is_hex(v)) else {
                continue;
            };
            let expected_design = normalize_hex(designed_hex);
            if status == "match" {
                if extracted_value != &expected_design {
                    self.push(
                        "design/platform-value-mismatch",
                        &file,
                        token.line,
                        format!(
                            "{}: {platform} `{target}` ({theme}) is {extracted_value}, expected {expected_design}",
                            token.key
                        ),
                        format!("update `{target}` in {platform} sources or mark status as `differs`"),
                    );
                }
            } else if status == "differs" {
                match mapping.code.get(theme) {
                    Some(Some(code_hex)) if is_hex(code_hex) => {
                        let expected_code = normalize_hex(code_hex);
                        if extracted_value != &expected_code {
                            self.push(
                                "design/platform-code-mismatch",
                                &file,
                                token.line,
                                format!(
                                    "{}: {platform} `{target}` ({theme}) is {extracted_value}, expected quoted code {expected_code}",
                                    token.key
                                ),
                                format!("update `{target}` or platforms.{platform}.code.{theme}"),
                            );
                        }
                    }
                    Some(_) => {}
                    None => {
                        if extracted_value != &expected_design {
                            self.push(
                                "design/platform-value-mismatch",
                                &file,
                                token.line,
                                format!(
                                    "{}: {platform} `{target}` ({theme}) is {extracted_value}, expected {expected_design}",
                                    token.key
                                ),
                                format!("update `{target}` in {platform} sources or quote the difference in platforms.{platform}.code.{theme}"),
                            );
                        }
                    }
                }
            }
        }
    }

    fn code(
        &mut self,
        token: &Token,
        platform: &str,
        mapping: &Mapping,
        hexes: Option<&BTreeSet<String>>,
        skip_code_unknown: bool,
    ) {
        let file = self.design.tokens.clone();
        for (theme, value) in &mapping.code {
            let designed = match &token.value {
                Value::Map(values) => values.get(theme),
                _ => None,
            };
            match value {
                Some(value) if is_hex(value) => {
                    if !skip_code_unknown && !hexes.is_some_and(|hexes| hexes.contains(value)) {
                        self.push(
                            "design/platform-code-unknown",
                            &file,
                            token.line,
                            format!(
                                "{}: quoted code value {value} ({theme}) not in the {platform} sources",
                                token.key
                            ),
                            format!("quote a value that exists in the {platform} source files"),
                        );
                    } else if designed.is_some_and(|d| normalize_hex(d) == normalize_hex(value)) {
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

    fn generated_outputs(&mut self, sources: &Sources) {
        self.findings
            .extend(check_generated(self.design, &sources.generated));
    }
}

/// Strips opaque `ff` alpha from a lowercase `#rrggbbaa` hex value.
fn normalize_hex(value: &str) -> String {
    if value.len() == 9 && value.ends_with("ff") {
        value[..7].to_owned()
    } else {
        value.to_owned()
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
