//! Extracts platform constants from CSS custom properties and regex-matched source files,
//! normalises colour literals, and confines platform paths to the repository root.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use regex::Regex;

use crate::domain::design::{
    DuplicateConstant, Extract, ExtractThemes, ExtractedPlatform, Extractor,
};

/// Confines a relative platform path to `root`, rejecting absolute paths, `..` traversal escaping
/// `root`, `.git/` paths, and symlinks resolving outside `root` or into `.git/`.
///
/// # Errors
///
/// Returns an error message when the path is empty, absolute, targets `.git/`, escapes `root`, or
/// `root` cannot be canonicalised.
pub fn confine_path(root: &Path, relative: &str) -> Result<PathBuf, String> {
    if relative.is_empty() {
        return Err("platform path must not be empty".to_owned());
    }
    let rel_path = Path::new(relative);
    if rel_path.is_absolute() {
        return Err(format!(
            "platform path `{relative}` must be relative to the repository root"
        ));
    }
    let mut depth: usize = 0;
    for component in rel_path.components() {
        match component {
            Component::Normal(part) => {
                if part == ".git" {
                    return Err(format!(
                        "platform path `{relative}` must not target `.git/`"
                    ));
                }
                depth += 1;
            }
            Component::CurDir => {}
            Component::ParentDir => {
                if depth == 0 {
                    return Err(format!(
                        "platform path `{relative}` escapes the repository root"
                    ));
                }
                depth -= 1;
            }
            Component::RootDir | Component::Prefix(_) => {
                return Err(format!(
                    "platform path `{relative}` must be relative to the repository root"
                ));
            }
        }
    }
    let canon_root = std::fs::canonicalize(root)
        .map_err(|error| format!("cannot resolve repository root {}: {error}", root.display()))?;
    let candidate = root.join(rel_path);
    if candidate.exists() {
        let canon = std::fs::canonicalize(&candidate)
            .map_err(|error| format!("cannot resolve platform path `{relative}`: {error}"))?;
        let rel_canon = canon.strip_prefix(&canon_root).map_err(|_| {
            format!("platform path `{relative}` resolves outside the repository root")
        })?;
        if has_git_component(rel_canon) {
            return Err(format!(
                "platform path `{relative}` resolves inside `.git/`"
            ));
        }
        return Ok(canon);
    }
    for ancestor in candidate.ancestors() {
        if ancestor.exists() {
            let canon_ancestor = std::fs::canonicalize(ancestor)
                .map_err(|error| format!("cannot resolve platform path `{relative}`: {error}"))?;
            let rel_ancestor = canon_ancestor.strip_prefix(&canon_root).map_err(|_| {
                format!("platform path `{relative}` resolves outside the repository root")
            })?;
            if has_git_component(rel_ancestor) {
                return Err(format!(
                    "platform path `{relative}` resolves inside `.git/`"
                ));
            }
            let suffix = candidate
                .strip_prefix(ancestor)
                .unwrap_or_else(|_| Path::new(""));
            return Ok(canon_ancestor.join(suffix));
        }
    }
    Ok(candidate)
}

fn has_git_component(path: &Path) -> bool {
    path.components()
        .any(|component| matches!(component, Component::Normal(part) if part == ".git"))
}

/// Normalises a captured colour literal to lowercase `#rrggbb` or `#rrggbbaa`, stripping opaque
/// `ff` alpha. Non-colour values are returned trimmed as-is.
#[must_use]
pub fn normalize_color(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(hex) = trimmed.strip_prefix('#') {
        if is_ascii_hex_len(hex, 6) {
            return format!("#{}", hex.to_ascii_lowercase());
        }
        if is_ascii_hex_len(hex, 8) {
            let lower = hex.to_ascii_lowercase();
            if &lower[6..8] == "ff" {
                return format!("#{}", &lower[..6]);
            }
            return format!("#{lower}");
        }
    }
    if let Some(hex) = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
    {
        if is_ascii_hex_len(hex, 6) {
            return format!("#{}", hex.to_ascii_lowercase());
        }
        if is_ascii_hex_len(hex, 8) {
            let lower = hex.to_ascii_lowercase();
            let alpha = &lower[..2];
            let rgb = &lower[2..8];
            if alpha == "ff" {
                return format!("#{rgb}");
            }
            return format!("#{rgb}{alpha}");
        }
    }
    if let Some(hex) = parse_decimal_rgba(trimmed) {
        return hex;
    }
    trimmed.to_owned()
}

fn is_ascii_hex_len(s: &str, len: usize) -> bool {
    s.len() == len && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn parse_decimal_rgba(s: &str) -> Option<String> {
    let parts: Vec<&str> = s.split(',').map(str::trim).collect();
    if !matches!(parts.len(), 3 | 4) {
        return None;
    }
    let r: u8 = parts[0].parse().ok()?;
    let g: u8 = parts[1].parse().ok()?;
    let b: u8 = parts[2].parse().ok()?;
    if parts.len() == 3 {
        return Some(format!("#{r:02x}{g:02x}{b:02x}"));
    }
    let a_str = parts[3];
    let a: u8 = if a_str.contains('.') {
        let f: f64 = a_str.parse().ok()?;
        if !f.is_finite() || !(0.0..=1.0).contains(&f) {
            return None;
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        {
            (f * 255.0).round() as u8
        }
    } else {
        let v: u8 = a_str.parse().ok()?;
        if v <= 1 { v * 255 } else { v }
    };
    if a == 255 {
        Some(format!("#{r:02x}{g:02x}{b:02x}"))
    } else {
        Some(format!("#{r:02x}{g:02x}{b:02x}{a:02x}"))
    }
}

/// Extracts platform constants under `root`, appending any missing file paths to `missing`.
///
/// # Errors
///
/// Returns an error if any configured path escapes `root` or if an internal regex fails to compile.
pub fn extract_platform(
    root: &Path,
    extract: &Extract,
    missing: &mut Vec<String>,
) -> Result<ExtractedPlatform, String> {
    match extract.extractor {
        Extractor::CssCustomProperties => {
            let ExtractThemes::Selectors(selectors) = &extract.themes else {
                return Err("invalid themes configuration for css-custom-properties".to_owned());
            };
            extract_css(root, &extract.files, selectors, missing)
        }
        Extractor::Pattern => {
            let pattern = extract
                .pattern
                .as_deref()
                .ok_or_else(|| "missing pattern for pattern extractor".to_owned())?;
            let regex =
                Regex::new(pattern).map_err(|error| format!("invalid extract pattern: {error}"))?;
            match &extract.themes {
                ExtractThemes::Files(by_theme) => {
                    extract_pattern_by_theme(root, &regex, by_theme, missing)
                }
                ExtractThemes::Capture => {
                    extract_pattern_capture(root, &regex, &extract.files, missing)
                }
                ExtractThemes::Selectors(_) => {
                    Err("invalid themes configuration for pattern extractor".to_owned())
                }
            }
        }
    }
}

fn read_confined(
    root: &Path,
    relative: &str,
    missing: &mut Vec<String>,
) -> Result<Option<String>, String> {
    let resolved = confine_path(root, relative)?;
    match std::fs::read_to_string(&resolved) {
        Ok(text) => Ok(Some(text)),
        Err(_) => {
            missing.push(relative.to_owned());
            Ok(None)
        }
    }
}

struct Seen {
    file: String,
    line: usize,
}

fn record_constant(
    out: &mut ExtractedPlatform,
    seen: &mut BTreeMap<(String, String), Seen>,
    theme: &str,
    name: &str,
    value: String,
    file: &str,
    line: usize,
) {
    let key = (theme.to_owned(), name.to_owned());
    if let Some(first) = seen.get(&key) {
        out.duplicates.push(DuplicateConstant {
            theme: theme.to_owned(),
            name: name.to_owned(),
            first_file: first.file.clone(),
            first_line: first.line,
            file: file.to_owned(),
            line,
        });
        return;
    }
    seen.insert(
        key,
        Seen {
            file: file.to_owned(),
            line,
        },
    );
    out.constants
        .entry(theme.to_owned())
        .or_default()
        .insert(name.to_owned(), value);
}

fn extract_css(
    root: &Path,
    files: &[String],
    selectors: &BTreeMap<String, String>,
    missing: &mut Vec<String>,
) -> Result<ExtractedPlatform, String> {
    let mut out = ExtractedPlatform {
        compared_themes: selectors.keys().cloned().collect(),
        ..Default::default()
    };
    let mut seen = BTreeMap::new();
    for file in files {
        let Some(text) = read_confined(root, file, missing)? else {
            continue;
        };
        let stripped = strip_css_comments(&text);
        for (selector, name, value, line) in parse_css_custom_properties(&stripped) {
            let matching_themes: Vec<&String> = selectors
                .iter()
                .filter(|(_, target)| selector_matches(&selector, target))
                .map(|(theme, _)| theme)
                .collect();
            if matching_themes.is_empty() {
                continue;
            }
            let normalised = normalize_color(&value);
            for theme in matching_themes {
                record_constant(
                    &mut out,
                    &mut seen,
                    theme,
                    &name,
                    normalised.clone(),
                    file,
                    line,
                );
            }
        }
    }
    Ok(out)
}

fn selector_matches(block_selector: &str, target_selector: &str) -> bool {
    let target = target_selector.trim();
    block_selector.split(',').any(|part| part.trim() == target)
}

/// Replaces CSS `/* ... */` comments with spaces while preserving `\n` characters so line numbers
/// remain exact.
fn strip_css_comments(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    let mut quote: Option<u8> = None;
    while i < bytes.len() {
        if let Some(q) = quote {
            let Some(ch) = text[i..].chars().next() else {
                break;
            };
            out.push(ch);
            if bytes[i] == b'\\' && i + 1 < bytes.len() {
                i += ch.len_utf8();
                if let Some(next) = text[i..].chars().next() {
                    out.push(next);
                    i += next.len_utf8();
                }
                continue;
            }
            if bytes[i] == q {
                quote = None;
            }
            i += ch.len_utf8();
            continue;
        }
        if bytes[i] == b'"' || bytes[i] == b'\'' {
            quote = Some(bytes[i]);
            out.push(bytes[i] as char);
            i += 1;
            continue;
        }
        if bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            out.push_str("  ");
            i += 2;
            while i < bytes.len() {
                if bytes[i] == b'*' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
                    out.push_str("  ");
                    i += 2;
                    break;
                }
                if bytes[i] == b'\n' {
                    out.push('\n');
                } else {
                    out.push(' ');
                }
                i += 1;
            }
            continue;
        }
        let Some(ch) = text[i..].chars().next() else {
            break;
        };
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Parses `(block_selector, --name, value, 1-based line)` from comment-stripped CSS.
fn parse_css_custom_properties(text: &str) -> Vec<(String, String, String, usize)> {
    let mut results = Vec::new();
    let mut depth: usize = 0;
    let mut line: usize = 1;
    let mut quote: Option<u8> = None;
    let mut selector = String::new();
    let mut current_selector = String::new();
    let mut decl = String::new();
    let mut decl_line: usize = 1;

    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let Some(ch) = text[i..].chars().next() else {
            break;
        };
        if ch == '\n' {
            line += 1;
        }
        if let Some(q) = quote {
            if depth == 0 {
                selector.push(ch);
            } else if depth == 1 {
                decl.push(ch);
            }
            if bytes[i] == b'\\' && i + 1 < bytes.len() {
                i += ch.len_utf8();
                if let Some(next) = text[i..].chars().next() {
                    if next == '\n' {
                        line += 1;
                    }
                    if depth == 0 {
                        selector.push(next);
                    } else if depth == 1 {
                        decl.push(next);
                    }
                    i += next.len_utf8();
                }
                continue;
            }
            if bytes[i] == q {
                quote = None;
            }
            i += ch.len_utf8();
            continue;
        }
        if bytes[i] == b'"' || bytes[i] == b'\'' {
            quote = Some(bytes[i]);
            if depth == 0 {
                selector.push(ch);
            } else if depth == 1 {
                if decl.trim().is_empty() {
                    decl_line = line;
                }
                decl.push(ch);
            }
            i += 1;
            continue;
        }
        match ch {
            '{' => {
                if depth == 0 {
                    current_selector = selector.trim().to_owned();
                    selector.clear();
                    decl.clear();
                    decl_line = line;
                }
                depth += 1;
            }
            '}' => {
                if depth == 1 {
                    if let Some((name, value)) = parse_css_decl(&decl) {
                        results.push((current_selector.clone(), name, value, decl_line));
                    }
                    decl.clear();
                    current_selector.clear();
                }
                depth = depth.saturating_sub(1);
            }
            ';' if depth == 1 => {
                if let Some((name, value)) = parse_css_decl(&decl) {
                    results.push((current_selector.clone(), name, value, decl_line));
                }
                decl.clear();
                decl_line = line;
            }
            _ => {
                if depth == 0 {
                    selector.push(ch);
                } else if depth == 1 {
                    if decl.trim().is_empty() && !ch.is_whitespace() {
                        decl_line = line;
                    }
                    decl.push(ch);
                }
            }
        }
        i += ch.len_utf8();
    }
    results
}

fn parse_css_decl(decl: &str) -> Option<(String, String)> {
    let trimmed = decl.trim();
    if !trimmed.starts_with("--") {
        return None;
    }
    let (name, value) = trimmed.split_once(':')?;
    let name = name.trim();
    let value = value.trim();
    if name.is_empty() || value.is_empty() {
        return None;
    }
    Some((name.to_owned(), value.to_owned()))
}

fn extract_pattern_by_theme(
    root: &Path,
    regex: &Regex,
    by_theme: &BTreeMap<String, Vec<String>>,
    missing: &mut Vec<String>,
) -> Result<ExtractedPlatform, String> {
    let mut out = ExtractedPlatform {
        compared_themes: by_theme.keys().cloned().collect(),
        ..Default::default()
    };
    let mut seen = BTreeMap::new();
    for (theme, files) in by_theme {
        for file in files {
            let Some(text) = read_confined(root, file, missing)? else {
                continue;
            };
            for caps in regex.captures_iter(&text) {
                let Some(m) = caps.get(0) else { continue };
                let Some(name) = caps.name("name").map(|n| n.as_str().trim()) else {
                    continue;
                };
                let Some(raw_val) = caps.name("value").map(|v| v.as_str().trim()) else {
                    continue;
                };
                let line = text[..m.start()].bytes().filter(|&b| b == b'\n').count() + 1;
                record_constant(
                    &mut out,
                    &mut seen,
                    theme,
                    name,
                    normalize_color(raw_val),
                    file,
                    line,
                );
            }
        }
    }
    Ok(out)
}

fn extract_pattern_capture(
    root: &Path,
    regex: &Regex,
    files: &[String],
    missing: &mut Vec<String>,
) -> Result<ExtractedPlatform, String> {
    let mut out = ExtractedPlatform::default();
    let mut seen = BTreeMap::new();
    let mut themes_seen = BTreeSet::new();
    for file in files {
        let Some(text) = read_confined(root, file, missing)? else {
            continue;
        };
        for caps in regex.captures_iter(&text) {
            let Some(m) = caps.get(0) else { continue };
            let Some(theme) = caps.name("theme").map(|t| t.as_str().trim()) else {
                continue;
            };
            let Some(name) = caps.name("name").map(|n| n.as_str().trim()) else {
                continue;
            };
            let Some(raw_val) = caps.name("value").map(|v| v.as_str().trim()) else {
                continue;
            };
            let line = text[..m.start()].bytes().filter(|&b| b == b'\n').count() + 1;
            themes_seen.insert(theme.to_owned());
            record_constant(
                &mut out,
                &mut seen,
                theme,
                name,
                normalize_color(raw_val),
                file,
                line,
            );
        }
    }
    out.compared_themes = themes_seen;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::{confine_path, normalize_color, parse_css_custom_properties, strip_css_comments};

    #[test]
    fn normalizes_hex_0x_and_decimal_colors() {
        assert_eq!(normalize_color("#F18522"), "#f18522");
        assert_eq!(normalize_color("#f18522ff"), "#f18522");
        assert_eq!(normalize_color("#f1852280"), "#f1852280");
        assert_eq!(normalize_color("0xFFf18522"), "#f18522");
        assert_eq!(normalize_color("0x80f18522"), "#f1852280");
        assert_eq!(normalize_color("0x00FF7F"), "#00ff7f");
        assert_eq!(normalize_color("1, 2, 3"), "#010203");
        assert_eq!(normalize_color("241, 133, 34, 1.0"), "#f18522");
        assert_eq!(normalize_color("241, 133, 34, 1"), "#f18522");
        assert_eq!(normalize_color("241, 133, 34, 0"), "#f1852200");
        assert_eq!(normalize_color("241, 133, 34, 128"), "#f1852280");
        assert_eq!(normalize_color("241, 133, 34, 255"), "#f18522");
        assert_eq!(normalize_color("241, 133, 34, 0.5"), "#f1852280");
        assert_eq!(normalize_color(" 8px "), "8px");
    }

    #[test]
    fn strips_comments_preserving_lines() {
        let css = ":root {\n  /* --ignored: #000000; */\n  --ok: #112233;\n}\n";
        let stripped = strip_css_comments(css);
        let props = parse_css_custom_properties(&stripped);
        assert_eq!(
            props,
            vec![(
                ":root".to_owned(),
                "--ok".to_owned(),
                "#112233".to_owned(),
                3
            )]
        );
    }

    #[test]
    fn rejects_escaping_paths() {
        let root = std::env::temp_dir();
        assert!(confine_path(&root, "../etc/passwd").is_err());
        assert!(confine_path(&root, "/etc/passwd").is_err());
        assert!(confine_path(&root, "src/tokens.css").is_ok());
    }
}
