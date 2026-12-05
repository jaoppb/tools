//! Reading and writing the version in a manifest's text, keeping everything else as it was.
//!
//! TOML goes through `toml_edit`, so comments and layout survive a write. JSON is validated with
//! `serde_json` and then edited in place: only the bytes of the version string change, so the
//! file's indentation, key order and line endings stay. A key path walks objects only, from the
//! top level, so a `"version"` nested under `dependencies` or `engines` is never touched.

use std::ops::Range;

use crate::domain::release::{Format, KeyPath, Version, VersionSource};

/// The version read from a manifest, and the key it was found under.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// The first candidate key present in the manifest.
    pub key: KeyPath,
    /// Its value.
    pub version: Version,
}

/// Why a manifest's version cannot be read or written.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ManifestError {
    /// The text is not valid TOML or JSON.
    #[error("{file} is not valid {format}: {reason}")]
    Syntax {
        /// The manifest file.
        file: String,
        /// Its expected syntax.
        format: Format,
        /// What the parser said.
        reason: String,
    },
    /// None of the candidate keys is present.
    #[error("{file} has no {keys}")]
    NoKey {
        /// The manifest file.
        file: String,
        /// The candidate keys, joined with ` or `.
        keys: String,
    },
    /// The first present key does not hold a string.
    #[error("{key} in {file} is not a string")]
    NotString {
        /// The manifest file.
        file: String,
        /// The key.
        key: KeyPath,
    },
}

/// Reads the version: the value of the first candidate key of `source` present in `text`.
///
/// # Errors
///
/// Returns [`ManifestError`] when the text does not parse, no candidate key is present, or the
/// first present one does not hold a string.
pub fn read_version(source: &VersionSource, text: &str) -> Result<Found, ManifestError> {
    match source.format() {
        Format::Toml => read_toml(source, text),
        Format::Json => read_json(source, text),
    }
}

/// Writes `version` under the key [`read_version`] finds, leaving the rest of `text` as it was.
///
/// # Errors
///
/// Returns the same [`ManifestError`]s as [`read_version`].
pub fn write_version(
    source: &VersionSource,
    text: &str,
    version: &str,
) -> Result<String, ManifestError> {
    match source.format() {
        Format::Toml => write_toml(source, text, version),
        Format::Json => write_json(source, text, version),
    }
}

fn no_key(source: &VersionSource) -> ManifestError {
    let keys: Vec<String> = source.keys().iter().map(ToString::to_string).collect();
    ManifestError::NoKey {
        file: source.file().to_owned(),
        keys: keys.join(" or "),
    }
}

fn not_string(source: &VersionSource, key: &KeyPath) -> ManifestError {
    ManifestError::NotString {
        file: source.file().to_owned(),
        key: key.clone(),
    }
}

fn syntax(source: &VersionSource, reason: impl ToString) -> ManifestError {
    ManifestError::Syntax {
        file: source.file().to_owned(),
        format: source.format(),
        reason: reason.to_string().trim().to_owned(),
    }
}

// --- TOML ---------------------------------------------------------------------------------------

fn parse_toml(source: &VersionSource, text: &str) -> Result<toml_edit::DocumentMut, ManifestError> {
    text.parse::<toml_edit::DocumentMut>()
        .map_err(|error| syntax(source, error))
}

fn toml_item<'a>(
    document: &'a toml_edit::DocumentMut,
    key: &KeyPath,
) -> Option<&'a toml_edit::Item> {
    key.segments()
        .iter()
        .try_fold(document.as_item(), |item, segment| {
            item.get(segment.as_str())
        })
}

fn first_toml_key<'a>(
    source: &'a VersionSource,
    document: &toml_edit::DocumentMut,
) -> Result<&'a KeyPath, ManifestError> {
    source
        .keys()
        .iter()
        .find(|key| toml_item(document, key).is_some())
        .ok_or_else(|| no_key(source))
}

fn read_toml(source: &VersionSource, text: &str) -> Result<Found, ManifestError> {
    let document = parse_toml(source, text)?;
    let key = first_toml_key(source, &document)?;
    let version = toml_item(&document, key)
        .and_then(toml_edit::Item::as_str)
        .ok_or_else(|| not_string(source, key))?;
    Ok(Found {
        key: key.clone(),
        version: Version::new(version),
    })
}

fn write_toml(source: &VersionSource, text: &str, version: &str) -> Result<String, ManifestError> {
    let mut document = parse_toml(source, text)?;
    let key = first_toml_key(source, &document)?.clone();
    let item = key
        .segments()
        .iter()
        .try_fold(document.as_item_mut(), |item, segment| {
            item.get_mut(segment.as_str())
        })
        .ok_or_else(|| no_key(source))?;
    let value = item
        .as_value_mut()
        .filter(|value| value.is_str())
        .ok_or_else(|| not_string(source, &key))?;
    let decor = value.decor().clone();
    *value = toml_edit::Value::from(version);
    *value.decor_mut() = decor;
    Ok(document.to_string())
}

// --- JSON ---------------------------------------------------------------------------------------

/// Where a value sits in the text, and whether it is a string.
#[derive(Debug, Clone)]
struct Span {
    range: Range<usize>,
    string: bool,
}

fn json_span(source: &VersionSource, text: &str) -> Result<(KeyPath, Span), ManifestError> {
    serde_json::from_str::<serde_json::Value>(text).map_err(|error| syntax(source, error))?;
    for key in source.keys() {
        let mut scanner = Scanner::new(text);
        // The text parsed above, so the scanner only fails on a bug; report it as syntax.
        match scanner.find(key.segments()) {
            Ok(Some(span)) => return Ok((key.clone(), span)),
            Ok(None) => {}
            Err(reason) => return Err(syntax(source, reason)),
        }
    }
    Err(no_key(source))
}

fn read_json(source: &VersionSource, text: &str) -> Result<Found, ManifestError> {
    let (key, span) = json_span(source, text)?;
    let raw = text.get(span.range).unwrap_or_default();
    let version = span
        .string
        .then(|| serde_json::from_str::<String>(raw).ok())
        .flatten()
        .ok_or_else(|| not_string(source, &key))?;
    Ok(Found {
        key,
        version: Version::new(version),
    })
}

fn write_json(source: &VersionSource, text: &str, version: &str) -> Result<String, ManifestError> {
    let (key, span) = json_span(source, text)?;
    if !span.string {
        return Err(not_string(source, &key));
    }
    let encoded = serde_json::to_string(version).map_err(|error| syntax(source, error))?;
    let mut written = String::with_capacity(text.len() + encoded.len());
    written.push_str(text.get(..span.range.start).unwrap_or_default());
    written.push_str(&encoded);
    written.push_str(text.get(span.range.end..).unwrap_or_default());
    Ok(written)
}

/// A minimal JSON walker over text that is already known to be valid: it finds the span of the
/// value at a key path. A key repeated in one object resolves to its last occurrence, as
/// `serde_json` reads it.
struct Scanner<'a> {
    bytes: &'a [u8],
    text: &'a str,
    position: usize,
}

impl<'a> Scanner<'a> {
    const fn new(text: &'a str) -> Self {
        Self {
            bytes: text.as_bytes(),
            text,
            position: 0,
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.position).copied()
    }

    fn skip_whitespace(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.position += 1;
        }
    }

    fn consume(&mut self, byte: u8) -> Result<(), String> {
        self.skip_whitespace();
        if self.peek() == Some(byte) {
            self.position += 1;
            Ok(())
        } else {
            Err(format!(
                "expected `{}` at byte {}",
                char::from(byte),
                self.position
            ))
        }
    }

    /// The span of the value at `path` below the value starting here, `None` when absent.
    fn find(&mut self, path: &[String]) -> Result<Option<Span>, String> {
        self.skip_whitespace();
        let Some((segment, rest)) = path.split_first() else {
            let start = self.position;
            let string = self.peek() == Some(b'"');
            self.skip_value()?;
            return Ok(Some(Span {
                range: start..self.position,
                string,
            }));
        };
        if self.peek() != Some(b'{') {
            self.skip_value()?;
            return Ok(None);
        }
        self.position += 1;
        let mut found = None;
        self.skip_whitespace();
        if self.peek() == Some(b'}') {
            self.position += 1;
            return Ok(None);
        }
        loop {
            self.skip_whitespace();
            let key = self.string()?;
            self.consume(b':')?;
            if key == *segment {
                found = self.find(rest)?;
            } else {
                self.skip_value()?;
            }
            self.skip_whitespace();
            match self.peek() {
                Some(b',') => self.position += 1,
                Some(b'}') => {
                    self.position += 1;
                    return Ok(found);
                }
                _ => return Err(format!("expected `,` or `}}` at byte {}", self.position)),
            }
        }
    }

    /// Reads a string token and returns its decoded value.
    fn string(&mut self) -> Result<String, String> {
        let start = self.position;
        self.skip_string()?;
        let raw = self.text.get(start..self.position).unwrap_or_default();
        serde_json::from_str::<String>(raw).map_err(|error| error.to_string())
    }

    fn skip_string(&mut self) -> Result<(), String> {
        if self.peek() != Some(b'"') {
            return Err(format!("expected a string at byte {}", self.position));
        }
        self.position += 1;
        loop {
            match self.peek() {
                Some(b'\\') => self.position += 2,
                Some(b'"') => {
                    self.position += 1;
                    return Ok(());
                }
                Some(_) => self.position += 1,
                None => return Err("unterminated string".to_owned()),
            }
        }
    }

    fn skip_value(&mut self) -> Result<(), String> {
        self.skip_whitespace();
        match self.peek() {
            Some(b'"') => self.skip_string(),
            Some(open @ (b'{' | b'[')) => {
                let close = if open == b'{' { b'}' } else { b']' };
                self.position += 1;
                self.skip_whitespace();
                if self.peek() == Some(close) {
                    self.position += 1;
                    return Ok(());
                }
                loop {
                    if open == b'{' {
                        self.skip_whitespace();
                        self.skip_string()?;
                        self.consume(b':')?;
                    }
                    self.skip_value()?;
                    self.skip_whitespace();
                    match self.peek() {
                        Some(b',') => self.position += 1,
                        Some(byte) if byte == close => {
                            self.position += 1;
                            return Ok(());
                        }
                        _ => return Err(format!("unexpected byte at {}", self.position)),
                    }
                }
            }
            Some(_) => {
                // A number, `true`, `false` or `null`: runs until a delimiter.
                while !matches!(
                    self.peek(),
                    None | Some(b',' | b'}' | b']' | b' ' | b'\t' | b'\n' | b'\r')
                ) {
                    self.position += 1;
                }
                Ok(())
            }
            None => Err("unexpected end of input".to_owned()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::release::Preset;

    fn source(preset: Preset) -> VersionSource {
        VersionSource::new(
            preset.file(),
            preset.format(),
            preset.keys(),
            preset.lock().map(str::to_owned),
        )
        .unwrap()
    }

    fn custom(format: Format, keys: &[&str]) -> VersionSource {
        let keys = keys
            .iter()
            .map(|key| KeyPath::parse(key).unwrap())
            .collect();
        VersionSource::new("manifest", format, keys, None).unwrap()
    }

    const WORKSPACE: &str = r#"[workspace]
resolver = "3"
members = ["crates/core"]

[workspace.package]
version = "0.3.0" # bumped by tools release bump
edition = "2024"

[package]
version = "9.9.9"
"#;

    #[test]
    fn cargo_reads_the_workspace_version_first() {
        let found = read_version(&source(Preset::Cargo), WORKSPACE).unwrap();
        assert_eq!(found.version.as_str(), "0.3.0");
        assert_eq!(found.key.to_string(), "workspace.package.version");
    }

    #[test]
    fn cargo_falls_back_to_the_package_version() {
        let text = "[package]\nname = \"x\"\nversion = \"1.2.3\"\n";
        let found = read_version(&source(Preset::Cargo), text).unwrap();
        assert_eq!(found.version.as_str(), "1.2.3");
        assert_eq!(found.key.to_string(), "package.version");
    }

    #[test]
    fn a_toml_write_changes_only_the_version() {
        let written = write_version(&source(Preset::Cargo), WORKSPACE, "0.4.0").unwrap();
        assert_eq!(
            written,
            WORKSPACE.replace("version = \"0.3.0\"", "version = \"0.4.0\"")
        );
    }

    #[test]
    fn a_toml_inline_table_and_dotted_keys_are_walked() {
        let text = "package = { name = \"x\", version = \"1.0.0\" }\n";
        let written = write_version(&source(Preset::Cargo), text, "1.1.0").unwrap();
        assert_eq!(written, "package = { name = \"x\", version = \"1.1.0\" }\n");
        let dotted = "workspace.package.version = \"2.0.0\"\n";
        let found = read_version(&source(Preset::Cargo), dotted).unwrap();
        assert_eq!(found.version.as_str(), "2.0.0");
    }

    #[test]
    fn a_missing_or_non_string_toml_key_is_an_error() {
        let cargo = source(Preset::Cargo);
        assert_eq!(
            read_version(&cargo, "[workspace]\nmembers = []\n"),
            Err(ManifestError::NoKey {
                file: "Cargo.toml".into(),
                keys: "workspace.package.version or package.version".into()
            })
        );
        // The first present key wins even when it holds no string: no silent fallback.
        let inherited = "[workspace.package]\nversion = 3\n[package]\nversion = \"1.0.0\"\n";
        assert!(matches!(
            read_version(&cargo, inherited),
            Err(ManifestError::NotString { .. })
        ));
        assert!(matches!(
            write_version(&cargo, inherited, "1.0.1"),
            Err(ManifestError::NotString { .. })
        ));
        assert!(matches!(
            read_version(&cargo, "[workspace"),
            Err(ManifestError::Syntax { .. })
        ));
    }

    const PACKAGE: &str = "{\r\n  \"name\": \"app\",\r\n  \"dependencies\": { \"version\": \"^1.0.0\" },\r\n  \"engines\": {\"node\": \">=20\", \"version\": \"x\"},\r\n  \"scripts\": {\"v\": \"echo \\\"version\\\": 1\"},\r\n  \"version\"  :   \"0.3.0\",\r\n  \"private\": true\r\n}\r\n";

    #[test]
    fn npm_reads_the_top_level_version_only() {
        let found = read_version(&source(Preset::Npm), PACKAGE).unwrap();
        assert_eq!(found.version.as_str(), "0.3.0");
    }

    #[test]
    fn a_json_write_changes_only_the_top_level_version_bytes() {
        let written = write_version(&source(Preset::Npm), PACKAGE, "0.4.0").unwrap();
        assert_eq!(written, PACKAGE.replace("\"0.3.0\"", "\"0.4.0\""));
        assert!(written.contains("\"version\": \"^1.0.0\""));
        assert!(written.contains("\"version\": \"x\""));
    }

    #[test]
    fn a_json_nested_key_path_is_walked() {
        let text = r#"{"tool": {"meta": [1, {"a": null}], "release": {"version": "2.0.0"}}}"#;
        let nested = custom(Format::Json, &["tool.release.version"]);
        assert_eq!(
            read_version(&nested, text).unwrap().version.as_str(),
            "2.0.0"
        );
        assert_eq!(
            write_version(&nested, text, "2.1.0").unwrap(),
            text.replace("2.0.0", "2.1.0")
        );
    }

    #[test]
    fn a_repeated_json_key_resolves_to_its_last_value() {
        let text = r#"{"version": "1.0.0", "version": "2.0.0"}"#;
        let npm = source(Preset::Npm);
        assert_eq!(read_version(&npm, text).unwrap().version.as_str(), "2.0.0");
        assert_eq!(
            write_version(&npm, text, "2.0.1").unwrap(),
            r#"{"version": "1.0.0", "version": "2.0.1"}"#
        );
    }

    #[test]
    fn json_escapes_are_decoded_and_encoded() {
        let text = r#"{"version": "1.0.0"}"#;
        let npm = source(Preset::Npm);
        assert_eq!(read_version(&npm, text).unwrap().version.as_str(), "1.0.0");
        assert_eq!(
            write_version(&npm, text, "1.0.\"1").unwrap(),
            r#"{"version": "1.0.\"1"}"#
        );
    }

    #[test]
    fn a_missing_non_string_or_invalid_json_version_is_an_error() {
        let npm = source(Preset::Npm);
        assert!(matches!(
            read_version(&npm, r#"{"name": "x", "deps": {"version": "1"}}"#),
            Err(ManifestError::NoKey { .. })
        ));
        assert!(matches!(
            read_version(&npm, r#"{"version": 1}"#),
            Err(ManifestError::NotString { .. })
        ));
        assert!(matches!(
            write_version(&npm, r#"{"version": {"a": "1"}}"#, "2"),
            Err(ManifestError::NotString { .. })
        ));
        assert!(matches!(
            read_version(&npm, r#"{"version": "1.0.0",}"#),
            Err(ManifestError::Syntax { .. })
        ));
        assert!(matches!(
            read_version(&npm, r#"["version"]"#),
            Err(ManifestError::NoKey { .. })
        ));
    }

    #[test]
    fn candidate_keys_are_tried_in_order() {
        let text = r#"{"b": "2.0.0", "a": "1.0.0"}"#;
        let both = custom(Format::Json, &["missing", "a", "b"]);
        let found = read_version(&both, text).unwrap();
        assert_eq!(
            (found.key.to_string().as_str(), found.version.as_str()),
            ("a", "1.0.0")
        );
    }
}
