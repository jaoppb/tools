//! The release model: where a repository keeps its version, and how a version maps to a tag.
//!
//! A [`VersionSource`] names a manifest file, its [`Format`], the candidate [`KeyPath`]s of the
//! version inside it (the first one present wins) and the command that syncs the lockfile after a
//! write. The [`Preset`]s cover the package managers `tools` knows; `tools.toml` can override any
//! field of a preset or declare a source without one. Reading and writing the manifest text lives
//! in `adapters::manifest`; this layer imports only `std`.

use std::fmt;

/// The `[release]` settings of a repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    tag_prefix: String,
    source: VersionSource,
}

impl Release {
    /// The settings for this tag prefix and version source.
    ///
    /// # Errors
    ///
    /// Returns [`ReleaseError::TagPrefix`] when the prefix has a character that is not a
    /// letter, digit, `.`, `_`, `/` or `-`, or starts with `-` or `/`.
    pub fn new(tag_prefix: impl Into<String>, source: VersionSource) -> Result<Self, ReleaseError> {
        let tag_prefix = tag_prefix.into();
        let valid = tag_prefix
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '/' | '-'))
            && !tag_prefix.starts_with(['-', '/']);
        if !valid {
            return Err(ReleaseError::TagPrefix(tag_prefix));
        }
        Ok(Self { tag_prefix, source })
    }

    /// What every release tag starts with (`v` by default).
    #[must_use]
    pub fn tag_prefix(&self) -> &str {
        &self.tag_prefix
    }

    /// Where the version lives.
    #[must_use]
    pub const fn source(&self) -> &VersionSource {
        &self.source
    }

    /// The tag a version is released under: the prefix, then the version.
    #[must_use]
    pub fn tag_for(&self, version: &Version) -> String {
        format!("{}{}", self.tag_prefix, version.as_str())
    }

    /// Whether `tag` is the release tag of `version`, a plain `X.Y.Z` release version.
    ///
    /// # Errors
    ///
    /// Returns [`TagMismatch::NotPlain`] when the version is not a plain release version (it is
    /// never tagged), and [`TagMismatch::Differs`] when `tag` is not its tag.
    pub fn check_tag(&self, version: &Version, tag: &str) -> Result<(), TagMismatch> {
        if !version.is_plain() {
            return Err(TagMismatch::NotPlain);
        }
        let expected = self.tag_for(version);
        if tag == expected {
            Ok(())
        } else {
            Err(TagMismatch::Differs { expected })
        }
    }
}

/// Why a tag is not the release tag of a version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TagMismatch {
    /// The version is not a plain `X.Y.Z` release version, so no tag is its release tag.
    NotPlain,
    /// The version is released under another tag.
    Differs {
        /// The tag the version is released under.
        expected: String,
    },
}

/// A version as written in the manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version(String);

impl Version {
    /// The version text, untouched.
    #[must_use]
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }

    /// The version text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether this is a plain release version: `X.Y.Z` with decimal numbers and nothing
    /// else (no pre-release or build suffix). Only plain versions are tagged.
    #[must_use]
    pub fn is_plain(&self) -> bool {
        let parts: Vec<&str> = self.0.split('.').collect();
        parts.len() == 3
            && parts
                .iter()
                .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The syntax of a manifest file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// TOML (`Cargo.toml`, `pyproject.toml`).
    Toml,
    /// JSON (`package.json`).
    Json,
}

impl fmt::Display for Format {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Toml => "toml",
            Self::Json => "json",
        })
    }
}

/// A dotted path to a value inside a manifest, such as `workspace.package.version`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyPath(Vec<String>);

impl KeyPath {
    /// Parses a dotted path.
    ///
    /// # Errors
    ///
    /// Returns [`ReleaseError::Key`] when the path or one of its segments is empty.
    pub fn parse(text: &str) -> Result<Self, ReleaseError> {
        let segments: Vec<String> = text.split('.').map(str::to_owned).collect();
        if segments.iter().any(|segment| segment.trim().is_empty()) {
            return Err(ReleaseError::Key(text.to_owned()));
        }
        Ok(Self(segments))
    }

    /// The segments, outermost first.
    #[must_use]
    pub fn segments(&self) -> &[String] {
        &self.0
    }
}

impl fmt::Display for KeyPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.join("."))
    }
}

/// Where a repository keeps its version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionSource {
    file: String,
    format: Format,
    keys: Vec<KeyPath>,
    lock: Option<String>,
}

impl VersionSource {
    /// A source reading `keys` (first present wins) from `file`, relative to the repository
    /// root, and syncing the lockfile with `lock` after a write (`None` when nothing needs it).
    ///
    /// # Errors
    ///
    /// Returns [`ReleaseError::File`] when `file` is empty, absolute or leaves the repository
    /// (`..`), and [`ReleaseError::NoKey`] when `keys` is empty.
    pub fn new(
        file: impl Into<String>,
        format: Format,
        keys: Vec<KeyPath>,
        lock: Option<String>,
    ) -> Result<Self, ReleaseError> {
        let file = file.into();
        let escapes = file.starts_with('/')
            || file.starts_with('\\')
            || file.split(['/', '\\']).any(|part| part == "..")
            || file.get(1..2) == Some(":");
        if file.trim().is_empty() || escapes {
            return Err(ReleaseError::File(file));
        }
        if keys.is_empty() {
            return Err(ReleaseError::NoKey);
        }
        let lock = lock.filter(|command| !command.trim().is_empty());
        Ok(Self {
            file,
            format,
            keys,
            lock,
        })
    }

    /// The manifest file, relative to the repository root.
    #[must_use]
    pub fn file(&self) -> &str {
        &self.file
    }

    /// The manifest syntax.
    #[must_use]
    pub const fn format(&self) -> Format {
        self.format
    }

    /// The candidate key paths of the version, in order; the first one present wins.
    #[must_use]
    pub fn keys(&self) -> &[KeyPath] {
        &self.keys
    }

    /// The shell command that syncs the lockfile after the version is written, if any.
    #[must_use]
    pub fn lock(&self) -> Option<&str> {
        self.lock.as_deref()
    }
}

/// A package manager `tools` knows, named `builtin:<name>` in `tools.toml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    /// Cargo: `Cargo.toml`, `[workspace.package].version` then `[package].version`.
    Cargo,
    /// npm: `package.json` `version`, and `package-lock.json` synced.
    Npm,
    /// pnpm: `package.json` `version`; `pnpm-lock.yaml` does not record it.
    Pnpm,
    /// Yarn Berry (2+): `package.json` `version`; `yarn.lock` does not record it.
    Yarn,
}

impl Preset {
    /// Every preset, in the order the docs list them.
    pub const ALL: [Self; 4] = [Self::Cargo, Self::Npm, Self::Pnpm, Self::Yarn];

    /// The preset named `builtin:<name>`.
    ///
    /// # Errors
    ///
    /// Returns [`ReleaseError::UnknownPreset`] for any other name.
    pub fn parse(name: &str) -> Result<Self, ReleaseError> {
        Self::ALL
            .into_iter()
            .find(|preset| preset.name() == name)
            .ok_or_else(|| ReleaseError::UnknownPreset(name.to_owned()))
    }

    /// The name as written in `tools.toml`, `builtin:<name>`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Cargo => "builtin:cargo",
            Self::Npm => "builtin:npm",
            Self::Pnpm => "builtin:pnpm",
            Self::Yarn => "builtin:yarn",
        }
    }

    /// The manifest file.
    #[must_use]
    pub const fn file(self) -> &'static str {
        match self {
            Self::Cargo => "Cargo.toml",
            Self::Npm | Self::Pnpm | Self::Yarn => "package.json",
        }
    }

    /// The manifest syntax.
    #[must_use]
    pub const fn format(self) -> Format {
        match self {
            Self::Cargo => Format::Toml,
            Self::Npm | Self::Pnpm | Self::Yarn => Format::Json,
        }
    }

    /// The candidate key paths, in order.
    #[must_use]
    pub fn keys(self) -> Vec<KeyPath> {
        let paths: &[&[&str]] = match self {
            Self::Cargo => &[
                &["workspace", "package", "version"],
                &["package", "version"],
            ],
            Self::Npm | Self::Pnpm | Self::Yarn => &[&["version"]],
        };
        paths
            .iter()
            .map(|path| KeyPath(path.iter().map(|&segment| segment.to_owned()).collect()))
            .collect()
    }

    /// The lockfile sync command, `None` when the lockfile does not record the version.
    #[must_use]
    pub const fn lock(self) -> Option<&'static str> {
        match self {
            Self::Cargo => Some("cargo update --workspace"),
            Self::Npm => Some("npm install --package-lock-only --ignore-scripts"),
            Self::Pnpm | Self::Yarn => None,
        }
    }
}

/// Why a `[release]` setting is invalid.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ReleaseError {
    /// `source` names no preset.
    #[error(
        "unknown version source `{0}`; use builtin:cargo, builtin:npm, builtin:pnpm or builtin:yarn, or omit `source` and declare `file`, `format` and `key`"
    )]
    UnknownPreset(String),
    /// A field needed without a preset is missing.
    #[error("`{0}` is required when `source` is not set")]
    Missing(&'static str),
    /// A key path has an empty segment.
    #[error("key `{0}` is not a dotted path such as `package.version`")]
    Key(String),
    /// `key` is an empty list.
    #[error("`key` names no key path")]
    NoKey,
    /// The manifest path is empty or leaves the repository.
    #[error("file `{0}` must be a path inside the repository, relative to tools.toml")]
    File(String),
    /// The tag prefix has a character a tag name should not have.
    #[error(
        "tag_prefix `{0}` may only hold letters, digits, `.`, `_`, `/` and `-`, and may not start with `-` or `/`"
    )]
    TagPrefix(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cargo() -> Release {
        let preset = Preset::Cargo;
        let source = VersionSource::new(
            preset.file(),
            preset.format(),
            preset.keys(),
            preset.lock().map(str::to_owned),
        )
        .unwrap();
        Release::new("v", source).unwrap()
    }

    #[test]
    fn a_plain_version_is_three_decimal_numbers() {
        for plain in ["0.3.0", "1.20.300", "10.0.0"] {
            assert!(Version::new(plain).is_plain(), "{plain}");
        }
        for other in [
            "0.3.0-rc.1",
            "0.3",
            "0.3.0.1",
            "v0.3.0",
            "0.3.0+b",
            "a.b.c",
            "",
            "1..2",
        ] {
            assert!(!Version::new(other).is_plain(), "{other}");
        }
    }

    #[test]
    fn the_tag_is_the_prefix_then_the_version() {
        let release = cargo();
        assert_eq!(release.tag_for(&Version::new("0.4.0")), "v0.4.0");
        assert_eq!(release.check_tag(&Version::new("0.4.0"), "v0.4.0"), Ok(()));
        assert_eq!(
            release.check_tag(&Version::new("0.4.0"), "v0.3.0"),
            Err(TagMismatch::Differs {
                expected: "v0.4.0".into()
            })
        );
        assert_eq!(
            release.check_tag(&Version::new("0.4.0-rc.1"), "v0.4.0-rc.1"),
            Err(TagMismatch::NotPlain)
        );
    }

    #[test]
    fn an_empty_prefix_is_allowed_and_odd_characters_are_not() {
        let source = cargo().source().clone();
        assert!(Release::new("", source.clone()).is_ok());
        assert!(Release::new("release/v", source.clone()).is_ok());
        for bad in ["v ", "-v", "/v", "v~", "v:", "v^"] {
            assert_eq!(
                Release::new(bad, source.clone()),
                Err(ReleaseError::TagPrefix(bad.into())),
                "{bad}"
            );
        }
    }

    #[test]
    fn presets_are_named_builtin() {
        for preset in Preset::ALL {
            assert_eq!(Preset::parse(preset.name()), Ok(preset));
        }
        assert_eq!(
            Preset::parse("cargo"),
            Err(ReleaseError::UnknownPreset("cargo".into()))
        );
    }

    #[test]
    fn cargo_reads_the_workspace_version_before_the_package_one() {
        let keys: Vec<String> = Preset::Cargo
            .keys()
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(keys, ["workspace.package.version", "package.version"]);
        assert_eq!(Preset::Cargo.lock(), Some("cargo update --workspace"));
    }

    #[test]
    fn only_npm_among_the_node_presets_syncs_its_lockfile() {
        for preset in [Preset::Npm, Preset::Pnpm, Preset::Yarn] {
            assert_eq!(preset.file(), "package.json");
            assert_eq!(preset.format(), Format::Json);
            assert_eq!(preset.keys(), vec![KeyPath::parse("version").unwrap()]);
        }
        assert!(Preset::Npm.lock().is_some());
        assert_eq!(Preset::Pnpm.lock(), None);
        assert_eq!(Preset::Yarn.lock(), None);
    }

    #[test]
    fn key_paths_have_no_empty_segment() {
        assert_eq!(
            KeyPath::parse("tool.poetry.version").unwrap().segments(),
            ["tool", "poetry", "version"]
        );
        for bad in ["", ".", "a.", ".a", "a..b", "a. .b"] {
            assert_eq!(
                KeyPath::parse(bad),
                Err(ReleaseError::Key(bad.into())),
                "{bad}"
            );
        }
    }

    #[test]
    fn the_manifest_stays_inside_the_repository() {
        let keys = || vec![KeyPath::parse("version").unwrap()];
        assert!(
            VersionSource::new("packages/app/package.json", Format::Json, keys(), None).is_ok()
        );
        for bad in [
            "",
            " ",
            "/etc/x.toml",
            "../x.toml",
            "a/../../x",
            "C:\\x",
            "\\x",
        ] {
            assert_eq!(
                VersionSource::new(bad, Format::Toml, keys(), None),
                Err(ReleaseError::File(bad.into())),
                "{bad}"
            );
        }
        assert_eq!(
            VersionSource::new("x.toml", Format::Toml, Vec::new(), None),
            Err(ReleaseError::NoKey)
        );
    }

    #[test]
    fn a_blank_lock_command_means_none() {
        let source = VersionSource::new(
            "x.json",
            Format::Json,
            vec![KeyPath::parse("version").unwrap()],
            Some("  ".into()),
        )
        .unwrap();
        assert_eq!(source.lock(), None);
    }
}
