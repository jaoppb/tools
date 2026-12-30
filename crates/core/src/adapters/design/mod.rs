//! Reads the files `[design]` names, runs the checks over them, and renders the result.

#[cfg(feature = "design")]
mod compose;
mod constraints;
pub mod extract;
#[cfg(feature = "design")]
pub mod generate;
pub mod migrate;
pub mod report;
pub mod tokens;

use std::fmt;
use std::path::Path;

use crate::domain::design::{self, Design, Finding, Sources, TokenSet};

/// What a check run found, and the catalogue it compared the adapters' copies with.
#[derive(Debug, Clone, PartialEq)]
pub struct Checked {
    /// The findings, in a stable order.
    pub findings: Vec<Finding>,
}

/// Error returned by [`check`] when the run cannot complete (exit 2), carrying any findings
/// already gathered before the failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckError {
    /// Findings gathered before the failure.
    pub findings: Vec<Finding>,
    /// Why the run could not complete.
    pub message: String,
}

impl fmt::Display for CheckError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl From<String> for CheckError {
    fn from(message: String) -> Self {
        Self {
            findings: Vec::new(),
            message,
        }
    }
}

/// Reads every file of `design` under `root` and checks them.
///
/// # Errors
///
/// Returns an error when a configured platform path escapes `root`, extraction cannot run, or
/// rendering a declared template output fails.
pub fn check(root: &Path, design: &Design) -> Result<Checked, CheckError> {
    let sources = load(root, design)?;
    #[cfg_attr(not(feature = "design"), allow(unused_mut))]
    let mut findings = design::check(design, &sources);
    #[cfg(feature = "design")]
    if sources.tokens.is_some() {
        let skip_platforms: std::collections::BTreeSet<String> = design
            .platforms
            .keys()
            .filter(|platform| {
                let status_needle = format!(": {platform}.status must be one of ");
                let target_needle = format!(": {platform}.target `");
                findings.iter().any(|f| {
                    (f.id == "design/platform-status" && f.message.contains(&status_needle))
                        || (f.id == "design/emitter-target-unknown"
                            && f.message.contains(&target_needle))
                })
            })
            .cloned()
            .collect();
        let generated =
            generate::render_for_check(root, design, &skip_platforms).map_err(|message| {
                CheckError {
                    findings: findings.clone(),
                    message,
                }
            })?;
        findings.extend(design::check_generated(design, &generated));
    }
    if let Some(tokens) = sources
        .tokens
        .as_ref()
        .filter(|_| sources.missing.is_empty())
    {
        constraints::check(design, tokens, &mut findings)?;
    }
    Ok(Checked { findings })
}

/// The token file under `root`, parsed.
///
/// # Errors
///
/// Returns what is wrong when the file cannot be read or parsed.
pub fn read_tokens(root: &Path, design: &Design) -> Result<TokenSet, String> {
    let path = root.join(&design.tokens);
    let text = std::fs::read_to_string(&path)
        .map_err(|error| format!("cannot read {}: {error}", design.tokens))?;
    tokens::parse(&text).map_err(|error| format!("{}: {error}", design.tokens))
}

/// The rule catalogue of `design` as JSON; the token values give it its allowed colors, and a
/// token file that cannot be read gives none.
#[must_use]
pub fn rules_json(root: &Path, design: &Design) -> String {
    let tokens = read_tokens(root, design).ok();
    report::catalogue_json(&design::catalogue(design, tokens.as_ref()))
}

fn read(root: &Path, relative: &str) -> Option<String> {
    std::fs::read_to_string(root.join(relative)).ok()
}

fn relative(dir: &str, name: &str) -> String {
    format!("{}/{name}", dir.trim_end_matches('/'))
}

fn load(root: &Path, design: &Design) -> Result<Sources, String> {
    let mut sources = Sources::default();
    match read_tokens(root, design) {
        Ok(set) => sources.tokens = Some(set),
        Err(message) if root.join(&design.tokens).is_file() => {
            sources.problems.push(Finding {
                id: "design/tokens-unreadable",
                severity: design::Severity::Error,
                file: design.tokens.clone(),
                line: 1,
                message,
                hint: "make the file a valid DTCG token document".to_owned(),
            });
        }
        Err(_) => sources.missing.push(design.tokens.clone()),
    }
    for doc in &design.docs {
        match read(root, doc) {
            Some(text) => sources.docs.push((doc.clone(), text)),
            None => sources.missing.push(doc.clone()),
        }
    }
    if let Some(product) = &design.product
        && !root.join(product).is_file()
    {
        sources.missing.push(product.clone());
    }
    if let Some(surfaces) = &design.surfaces
        && let Ok(entries) = std::fs::read_dir(root.join(&surfaces.dir))
    {
        for entry in entries.flatten() {
            let path = entry.path();
            let stem = path.file_stem().and_then(|stem| stem.to_str());
            let name = path.file_name().and_then(|name| name.to_str());
            if let (Some(stem), Some(name)) = (stem, name)
                && path.extension().is_some_and(|extension| extension == "md")
                && let Ok(text) = std::fs::read_to_string(&path)
            {
                sources
                    .surfaces
                    .insert(stem.to_owned(), (relative(&surfaces.dir, name), text));
            }
        }
    }
    for (platform, settings) in &design.platforms {
        let mut files = Vec::new();
        for css in &settings.css_files {
            let resolved = extract::confine_path(root, css)?;
            match std::fs::read_to_string(&resolved) {
                Ok(text) => files.push((css.clone(), text)),
                Err(_) => sources.missing.push(css.clone()),
            }
        }
        sources.css.insert(platform.clone(), files);
        for lint in settings.lint_files.iter().chain(settings.rust_files.iter()) {
            let resolved = extract::confine_path(root, lint)?;
            if !resolved.exists() {
                sources.missing.push(lint.clone());
            }
        }
        if let Some(extract_cfg) = &settings.extract {
            let extracted = extract::extract_platform(root, extract_cfg, &mut sources.missing)?;
            sources.extracted.insert(platform.clone(), extracted);
        }
    }
    sources.rules_expected = rules_json(root, design);
    sources.rules_copies = design
        .rules_copies
        .iter()
        .map(|path| (path.clone(), read(root, path)))
        .collect();
    Ok(sources)
}
