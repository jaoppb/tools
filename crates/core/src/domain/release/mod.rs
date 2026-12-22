//! The release model: where a repository keeps its version, and how a version maps to a tag.
//!
//! A [`VersionSource`] names a manifest file, its [`Format`], the candidate [`KeyPath`]s of the
//! version inside it (the first one present wins) and the command that syncs the lockfile after a
//! write. The [`Preset`]s cover the package managers `tools` knows; `tools.toml` can override any
//! field of a preset or declare a source without one. Reading and writing the manifest text lives
//! in `adapters::manifest`; this layer imports only `std`.

use std::fmt;

pub mod arch;
pub mod bump;
pub mod changelog;
pub mod image;
pub mod issue;
mod lock;
pub mod notes;
pub mod package;
pub mod required;

pub use lock::Lock;

/// The `[release]` settings of a repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    tag_prefix: String,
    source: VersionSource,
    bump: bump::Bump,
    issue: Option<issue::Issue>,
    changelog: Option<String>,
    required: Vec<required::Required>,
    arch: Option<arch::Arch>,
    image: image::Image,
    package: Option<package::Package>,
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
        Ok(Self {
            tag_prefix,
            source,
            bump: bump::Bump::default(),
            issue: None,
            changelog: None,
            required: Vec::new(),
            arch: None,
            image: image::Image::default(),
            package: None,
        })
    }

    /// These settings with `[release.issue]` set.
    #[must_use]
    pub fn with_issue(self, issue: issue::Issue) -> Self {
        Self {
            issue: Some(issue),
            ..self
        }
    }

    /// `[release.issue]`, `None` when the table is absent.
    #[must_use]
    pub const fn issue(&self) -> Option<&issue::Issue> {
        self.issue.as_ref()
    }

    /// These settings with `[release.bump]` replaced.
    #[must_use]
    pub fn with_bump(self, bump: bump::Bump) -> Self {
        Self { bump, ..self }
    }

    /// These settings rotating the changelog `file` (relative to the repository root) on a bump.
    ///
    /// # Errors
    ///
    /// Returns [`ReleaseError::File`] when the path is blank, absolute or leaves the repository.
    pub fn with_changelog(self, file: impl Into<String>) -> Result<Self, ReleaseError> {
        let file = file.into();
        if !inside_repository(&file) {
            return Err(ReleaseError::File(file));
        }
        Ok(Self {
            changelog: Some(file),
            ..self
        })
    }

    /// These settings requiring these changelog sections of a release.
    ///
    /// # Errors
    ///
    /// Returns [`ReleaseError::RequiredSection`] when a heading is declared twice.
    pub fn with_required_sections(
        self,
        required: Vec<required::Required>,
    ) -> Result<Self, ReleaseError> {
        for (index, rule) in required.iter().enumerate() {
            if required[..index]
                .iter()
                .any(|earlier| earlier.heading() == rule.heading())
            {
                return Err(ReleaseError::RequiredSection(format!(
                    "heading `{}` is declared twice",
                    rule.heading()
                )));
            }
        }
        Ok(Self { required, ..self })
    }

    /// The changelog sections a release must hold, empty when none is required.
    #[must_use]
    pub fn required_sections(&self) -> &[required::Required] {
        &self.required
    }

    /// These settings with `[release.arch]` set.
    #[must_use]
    pub fn with_arch(self, arch: arch::Arch) -> Self {
        Self {
            arch: Some(arch),
            ..self
        }
    }

    /// These settings with `[release.image]` replaced.
    #[must_use]
    pub fn with_image(self, image: image::Image) -> Self {
        Self { image, ..self }
    }

    /// These settings with `[release.package]` set.
    #[must_use]
    pub fn with_package(self, package: package::Package) -> Self {
        Self {
            package: Some(package),
            ..self
        }
    }

    /// `[release.package]`, `None` when the table is absent.
    #[must_use]
    pub const fn package(&self) -> Option<&package::Package> {
        self.package.as_ref()
    }

    /// `[release.image]`, its defaults when the table is absent.
    #[must_use]
    pub const fn image(&self) -> &image::Image {
        &self.image
    }

    /// `[release.arch]`, `None` when the table is absent.
    #[must_use]
    pub const fn arch(&self) -> Option<&arch::Arch> {
        self.arch.as_ref()
    }

    /// `[release.bump]`, its defaults when the table is absent.
    #[must_use]
    pub const fn bump(&self) -> &bump::Bump {
        &self.bump
    }

    /// The changelog a bump rotates, `None` when it rotates none.
    #[must_use]
    pub fn changelog(&self) -> Option<&str> {
        self.changelog.as_deref()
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

    /// Whether `tag` is the release tag of `version`, a release version (see
    /// [`Version::release`]).
    ///
    /// # Errors
    ///
    /// Returns [`TagMismatch::NotTaggable`] when the version is not a release version (it is
    /// never tagged), and [`TagMismatch::Differs`] when `tag` is not its tag.
    pub fn check_tag(&self, version: &Version, tag: &str) -> Result<(), TagMismatch> {
        if !version.is_taggable() {
            return Err(TagMismatch::NotTaggable);
        }
        let expected = self.tag_for(version);
        if tag == expected {
            Ok(())
        } else {
            Err(TagMismatch::Differs { expected })
        }
    }

    /// The release version a tag names: `tag` is the prefix followed by a release version;
    /// `None` for any other tag.
    #[must_use]
    pub fn version_of_tag(&self, tag: &str) -> Option<Version> {
        let version = Version::new(tag.strip_prefix(&self.tag_prefix)?);
        version.is_taggable().then_some(version)
    }

    /// What `tools release tag push <before> <after>` does with a push: tag `after` only when
    /// the push changed the version, never when the tag already exists on the remote.
    ///
    /// `after` is the version at the pushed head (`None`: the manifest has none), `before` the
    /// version at the commit before the push. `existing` looks up the commit a tag points at on
    /// the remote; it is called once, only when the outcome depends on it.
    ///
    /// # Errors
    ///
    /// Returns the error of `existing`.
    pub fn decide_push<E>(
        &self,
        before: &Before,
        after: Option<&Version>,
        existing: impl FnOnce(&str) -> Result<Option<String>, E>,
    ) -> Result<PushOutcome, E> {
        let Some(version) = after else {
            return Ok(PushOutcome::NoVersion);
        };
        let tag = self.tag_for(version);
        let Before::Known(previous) = before else {
            return Ok(PushOutcome::CannotCompare { tag });
        };
        let existing = existing(&tag)?;
        if previous.as_ref() == Some(version) {
            return Ok(PushOutcome::Unchanged {
                tag_exists: existing.is_some(),
                tag,
            });
        }
        let Some(release) = version.release() else {
            return Ok(PushOutcome::NotTaggable);
        };
        if existing.is_some() {
            return Ok(PushOutcome::AlreadyTagged { tag });
        }
        Ok(PushOutcome::Tag {
            tag,
            prerelease: release.is_prerelease(),
        })
    }
}

/// The commit before a push, as `tools release tag push` sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Before {
    /// No commit to compare with: a new branch (all-zero SHA) or rewritten history.
    Unknown,
    /// The commit exists; its version, `None` when its manifest has none.
    Known(Option<Version>),
}

/// What a push to the release branch leads to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PushOutcome {
    /// The pushed head has no version: nothing to tag.
    NoVersion,
    /// The push cannot be compared with what came before, so it is never tagged.
    CannotCompare {
        /// The tag the head's version maps to.
        tag: String,
    },
    /// The push did not change the version.
    Unchanged {
        /// The tag the version maps to.
        tag: String,
        /// Whether the remote has that tag.
        tag_exists: bool,
    },
    /// The version changed to one that is never tagged.
    NotTaggable,
    /// The version changed, but its tag exists already; it is never moved.
    AlreadyTagged {
        /// The existing tag.
        tag: String,
    },
    /// Create the tag at the pushed head and release it.
    Tag {
        /// The tag to create.
        tag: String,
        /// Whether it is a release candidate, released as a pre-release.
        prerelease: bool,
    },
}

/// Why a tag is not the release tag of a version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TagMismatch {
    /// The version is not a release version, so no tag is its release tag.
    NotTaggable,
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

    /// The release version this is, `None` when it is not one and so is never tagged.
    ///
    /// A release version is `X.Y.Z` (a final release) or `X.Y.Z-rc.N` (a release candidate,
    /// released as a pre-release): `X`, `Y` and `Z` are decimal numbers and `N` is a decimal
    /// number of at least 1 without a leading zero. Any other pre-release (`-beta.1`, `-rc1`,
    /// `-rc.0`) or build metadata (`+build`) is not a release version.
    #[must_use]
    pub fn release(&self) -> Option<ReleaseVersion> {
        let (core, rc) = match self.0.split_once('-') {
            Some((core, suffix)) => (core, Some(candidate(suffix)?)),
            None => (self.0.as_str(), None),
        };
        let mut parts = core.split('.').map(decimal);
        let (Some(major), Some(minor), Some(patch), None) =
            (parts.next()?, parts.next()?, parts.next()?, parts.next())
        else {
            return None;
        };
        Some(ReleaseVersion {
            major,
            minor,
            patch,
            rc,
        })
    }

    /// Whether this is a release version (see [`Version::release`]), the only versions tagged.
    #[must_use]
    pub fn is_taggable(&self) -> bool {
        self.release().is_some()
    }
}

/// A decimal number made of ASCII digits only.
fn decimal(text: &str) -> Option<u64> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// The `N` of an `rc.N` pre-release suffix: at least 1, without a leading zero.
fn candidate(suffix: &str) -> Option<u64> {
    let number = suffix.strip_prefix("rc.")?;
    if number.starts_with('0') {
        return None;
    }
    decimal(number)
}

/// A version that is tagged and released: `X.Y.Z` or the release candidate `X.Y.Z-rc.N`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReleaseVersion {
    /// `X`.
    pub major: u64,
    /// `Y`.
    pub minor: u64,
    /// `Z`.
    pub patch: u64,
    /// `N` of a release candidate `X.Y.Z-rc.N`, `None` for a final release.
    pub rc: Option<u64>,
}

impl ReleaseVersion {
    /// Whether this is a release candidate, released as a pre-release.
    #[must_use]
    pub const fn is_prerelease(&self) -> bool {
        self.rc.is_some()
    }

    /// The Android-style integer version code of this version:
    /// `major * 1_000_000 + minor * 10_000 + patch * 100 + slot`, where the slot is the candidate
    /// number `N` (1 to 98) of `X.Y.Z-rc.N` and 99 for the final release, so every later version,
    /// candidate or final, gets a higher code.
    ///
    /// # Errors
    ///
    /// Returns [`ReleaseError::Code`] when `minor` or `patch` is above 99, the candidate number
    /// above 98, or the code does not fit in 2_100_000_000 (the Play Store limit): the code never
    /// wraps.
    pub fn code(&self) -> Result<u64, ReleaseError> {
        let fail = |reason: &'static str| ReleaseError::Code {
            version: self.to_string(),
            reason,
        };
        if self.minor > 99 || self.patch > 99 {
            return Err(fail("minor and patch must be at most 99"));
        }
        let slot = match self.rc {
            Some(rc) if rc > 98 => {
                return Err(fail("the release candidate number must be at most 98"));
            }
            Some(rc) => rc,
            None => 99,
        };
        let code = self
            .major
            .checked_mul(1_000_000)
            .map(|major| major + self.minor * 10_000 + self.patch * 100 + slot)
            .filter(|code| *code <= MAX_CODE)
            .ok_or_else(|| fail("the code would exceed 2100000000"))?;
        Ok(code)
    }
}

/// The highest version code Google Play accepts.
const MAX_CODE: u64 = 2_100_000_000;

impl fmt::Display for ReleaseVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        match self.rc {
            Some(rc) => write!(f, "-rc.{rc}"),
            None => Ok(()),
        }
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
    lock: Option<Lock>,
    pins: bool,
    mirrors: Vec<Target>,
    version_code: Option<Target>,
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
        lock: Option<Lock>,
    ) -> Result<Self, ReleaseError> {
        let file = file.into();
        if !inside_repository(&file) {
            return Err(ReleaseError::File(file));
        }
        if keys.is_empty() {
            return Err(ReleaseError::NoKey);
        }
        Ok(Self {
            file,
            format,
            keys,
            lock,
            pins: false,
            mirrors: Vec::new(),
            version_code: None,
        })
    }

    /// This source with `mirrors`, the other manifests a bump writes the same version into and
    /// `release check` verifies, and the optional `version_code` target holding the integer
    /// derived by [`ReleaseVersion::code`].
    ///
    /// # Errors
    ///
    /// Returns [`ReleaseError::Target`] when a target is the primary's own file, or two targets
    /// name the same key of the same file.
    pub fn with_targets(
        self,
        mirrors: Vec<Target>,
        version_code: Option<Target>,
    ) -> Result<Self, ReleaseError> {
        let all: Vec<&Target> = mirrors.iter().chain(version_code.iter()).collect();
        for (index, target) in all.iter().enumerate() {
            let place = || format!("{} ({})", target.file, target.key);
            if target.file == self.file {
                return Err(ReleaseError::Target(place(), "is the version file itself"));
            }
            if all[..index]
                .iter()
                .any(|other| other.file == target.file && other.key == target.key)
            {
                return Err(ReleaseError::Target(place(), "is declared twice"));
            }
        }
        Ok(Self {
            mirrors,
            version_code,
            ..self
        })
    }

    /// The manifests a bump writes the version into besides the primary one.
    #[must_use]
    pub fn mirrors(&self) -> &[Target] {
        &self.mirrors
    }

    /// Where the integer version code (see [`ReleaseVersion::code`]) is kept, when declared.
    #[must_use]
    pub const fn version_code(&self) -> Option<&Target> {
        self.version_code.as_ref()
    }

    /// This source rewriting the exact versions of the workspace path dependencies (`pins`) on a
    /// bump too.
    ///
    /// # Errors
    ///
    /// Returns [`ReleaseError::PinsFormat`] when `pins` is on and the manifest is not TOML.
    pub fn with_pins(self, pins: bool) -> Result<Self, ReleaseError> {
        if pins && self.format != Format::Toml {
            return Err(ReleaseError::PinsFormat);
        }
        Ok(Self { pins, ..self })
    }

    /// Whether a bump also rewrites the version of every workspace path dependency that pins the
    /// current release version (`path` plus `version`, in the Cargo manifests of the workspace).
    #[must_use]
    pub const fn pins(&self) -> bool {
        self.pins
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

    /// How the lockfile is synced after the version is written, if at all.
    #[must_use]
    pub const fn lock(&self) -> Option<&Lock> {
        self.lock.as_ref()
    }
}

/// One value in one manifest: a mirror of the version, or the version code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    file: String,
    format: Format,
    key: KeyPath,
}

impl Target {
    /// The value at `key` of `file`, relative to the repository root.
    ///
    /// # Errors
    ///
    /// Returns [`ReleaseError::File`] when `file` is empty, absolute or leaves the repository.
    pub fn new(
        file: impl Into<String>,
        format: Format,
        key: KeyPath,
    ) -> Result<Self, ReleaseError> {
        let file = file.into();
        if !inside_repository(&file) {
            return Err(ReleaseError::File(file));
        }
        Ok(Self { file, format, key })
    }

    /// The file, relative to the repository root.
    #[must_use]
    pub fn file(&self) -> &str {
        &self.file
    }

    /// The file's syntax.
    #[must_use]
    pub const fn format(&self) -> Format {
        self.format
    }

    /// The key path of the value.
    #[must_use]
    pub const fn key(&self) -> &KeyPath {
        &self.key
    }

    /// A [`VersionSource`] reading and writing just this value (no lock, no pins).
    #[must_use]
    pub fn source(&self) -> VersionSource {
        VersionSource {
            file: self.file.clone(),
            format: self.format,
            keys: vec![self.key.clone()],
            lock: None,
            pins: false,
            mirrors: Vec::new(),
            version_code: None,
        }
    }
}

/// Whether `file` is a non-blank relative path that stays inside the repository.
fn inside_repository(file: &str) -> bool {
    let escapes = file.starts_with('/')
        || file.starts_with('\\')
        || file.split(['/', '\\']).any(|part| part == "..")
        || file.get(1..2) == Some(":");
    !file.trim().is_empty() && !escapes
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

    /// The lockfile the lock command rewrites, `None` when there is no lock command.
    #[must_use]
    pub const fn lock_file(self) -> Option<&'static str> {
        match self {
            Self::Cargo => Some("Cargo.lock"),
            Self::Npm => Some("package-lock.json"),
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
    /// `lock = true`: only `false` or a table is allowed.
    #[error("`lock` is `false` (no lock sync) or a table with `command` and `file`")]
    LockTrue,
    /// `pins = true` on a manifest that is not TOML.
    #[error("`pins` rewrites Cargo manifests, so it needs `format = \"toml\"`")]
    PinsFormat,
    /// A version code cannot be derived from a release version.
    #[error("no version code for {version}: {reason}")]
    Code {
        /// The release version.
        version: String,
        /// Why.
        reason: &'static str,
    },
    /// A mirror or the version code target is unusable.
    #[error("the mirror or version code target {0} {1}")]
    Target(String, &'static str),
    /// A setting that must hold text is blank.
    #[error("`{0}` must not be blank")]
    Blank(&'static str),
    /// `[[release.changelog.required_sections]]` is unusable.
    #[error("[[release.changelog.required_sections]]: {0}")]
    RequiredSection(String),
    /// `[release.arch]` is unusable.
    #[error("[release.arch]: {0}")]
    Arch(String),
    /// `[release.package]` is unusable.
    #[error("[release.package]: {0}")]
    Package(String),
    /// A template names an unknown placeholder.
    #[error("`{setting}` uses the unknown placeholder {{{placeholder}}}; use {allowed}")]
    Placeholder {
        /// The template setting.
        setting: &'static str,
        /// The unknown placeholder name.
        placeholder: String,
        /// The placeholders that setting accepts, as a sentence part.
        allowed: &'static str,
    },
    /// `[release.issue]` is unusable.
    #[error("[release.issue]: {0}")]
    Issue(String),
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
            preset
                .lock()
                .map(|command| Lock::new(command, preset.lock_file().map(str::to_owned)).unwrap()),
        )
        .unwrap();
        Release::new("v", source).unwrap()
    }

    #[test]
    fn version_codes_rise_with_every_later_version() {
        let code = |text: &str| Version::new(text).release().unwrap().code().unwrap();
        let ordered = [
            "1.2.3-rc.1",
            "1.2.3-rc.2",
            "1.2.3-rc.98",
            "1.2.3",
            "1.2.4-rc.1",
            "1.2.4",
            "1.3.0-rc.1",
            "1.3.0",
            "2.0.0-rc.1",
            "2.0.0",
        ];
        let codes: Vec<u64> = ordered.iter().map(|text| code(text)).collect();
        assert!(codes.windows(2).all(|pair| pair[0] < pair[1]), "{codes:?}");
        assert_eq!(code("1.2.3-rc.1"), 1_020_301);
        assert_eq!(code("1.2.3"), 1_020_399);
        assert_eq!(code("0.5.0"), 50_099);
    }

    #[test]
    fn version_codes_refuse_instead_of_wrapping() {
        for text in ["1.100.0", "1.0.100", "1.0.0-rc.99", "2147.0.0"] {
            let version = Version::new(text).release().unwrap();
            assert!(version.code().is_err(), "{text}");
        }
        assert!(
            Version::new("1.99.99-rc.98")
                .release()
                .unwrap()
                .code()
                .is_ok()
        );
        assert!(Version::new("2099.99.99").release().unwrap().code().is_ok());
    }

    #[test]
    fn targets_reject_the_primary_file_and_duplicates() {
        let primary = || {
            VersionSource::new(
                "Cargo.toml",
                Format::Toml,
                vec![KeyPath::parse("package.version").unwrap()],
                None,
            )
            .unwrap()
        };
        let target = |file: &str, key: &str| {
            Target::new(file, Format::Toml, KeyPath::parse(key).unwrap()).unwrap()
        };
        assert!(
            primary()
                .with_targets(vec![target("Cargo.toml", "a")], None)
                .is_err()
        );
        assert!(
            primary()
                .with_targets(vec![target("a.toml", "x")], Some(target("a.toml", "x")))
                .is_err()
        );
        let both = primary()
            .with_targets(vec![target("a.toml", "x")], Some(target("a.toml", "y")))
            .unwrap();
        assert_eq!(both.mirrors().len(), 1);
        assert!(both.version_code().is_some());
    }

    #[test]
    fn a_release_version_is_x_y_z_or_a_release_candidate() {
        for (text, rc) in [
            ("0.3.0", None),
            ("1.20.300", None),
            ("10.0.0", None),
            ("0.4.0-rc.1", Some(1)),
            ("0.4.0-rc.10", Some(10)),
        ] {
            let release = Version::new(text).release();
            assert_eq!(release.map(|release| release.rc), Some(rc), "{text}");
            assert_eq!(
                release.map(|release| release.to_string()).as_deref(),
                Some(text)
            );
            assert_eq!(release.is_some_and(|r| r.is_prerelease()), rc.is_some());
        }
        for other in [
            "0.3.0-rc.0",
            "0.3.0-rc.01",
            "0.3.0-rc1",
            "0.3.0-rc.",
            "0.3.0-rc.1.2",
            "0.3.0-rc.1+b",
            "0.3.0-beta.1",
            "0.3.0-alpha.1",
            "0.3.0-",
            "0.3",
            "0.3.0.1",
            "v0.3.0",
            "0.3.0+b",
            "a.b.c",
            "",
            "1..2",
            "-rc.1",
            "99999999999999999999.0.0",
        ] {
            assert!(!Version::new(other).is_taggable(), "{other}");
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
            Ok(())
        );
        assert_eq!(
            release.check_tag(&Version::new("0.4.0-beta.1"), "v0.4.0-beta.1"),
            Err(TagMismatch::NotTaggable)
        );
    }

    #[test]
    fn a_tag_names_a_version_only_with_the_prefix_and_a_release_version() {
        let release = cargo();
        assert_eq!(
            release.version_of_tag("v0.4.0"),
            Some(Version::new("0.4.0"))
        );
        assert_eq!(
            release.version_of_tag("v0.4.0-rc.2"),
            Some(Version::new("0.4.0-rc.2"))
        );
        for bad in ["0.4.0", "v0.4", "v0.4.0-beta.1", "w0.4.0", "v", ""] {
            assert_eq!(release.version_of_tag(bad), None, "{bad}");
        }
    }

    fn push(before: &Before, after: Option<&str>, existing: Option<&str>) -> PushOutcome {
        let after = after.map(Version::new);
        let mut asked = 0;
        let outcome = cargo()
            .decide_push(before, after.as_ref(), |_| {
                asked += 1;
                Ok::<_, ()>(existing.map(str::to_owned))
            })
            .unwrap();
        assert!(asked <= 1);
        outcome
    }

    fn known(version: &str) -> Before {
        Before::Known(Some(Version::new(version)))
    }

    #[test]
    fn a_push_is_tagged_only_when_it_changes_to_a_release_version_without_a_tag() {
        let tag = |tag: &str, prerelease| PushOutcome::Tag {
            tag: tag.into(),
            prerelease,
        };
        assert_eq!(
            push(&known("0.3.0"), Some("0.4.0"), None),
            tag("v0.4.0", false)
        );
        assert_eq!(
            push(&known("0.3.0"), Some("0.4.0-rc.1"), None),
            tag("v0.4.0-rc.1", true)
        );
        assert_eq!(
            push(&known("0.4.0-rc.2"), Some("0.4.0"), None),
            tag("v0.4.0", false)
        );
        assert_eq!(
            push(&Before::Known(None), Some("0.4.0"), None),
            tag("v0.4.0", false)
        );
        assert_eq!(push(&known("0.3.0"), None, None), PushOutcome::NoVersion);
        assert_eq!(
            push(&Before::Unknown, Some("0.4.0"), None),
            PushOutcome::CannotCompare {
                tag: "v0.4.0".into()
            }
        );
        assert_eq!(
            push(&known("0.4.0"), Some("0.4.0"), None),
            PushOutcome::Unchanged {
                tag: "v0.4.0".into(),
                tag_exists: false
            }
        );
        assert_eq!(
            push(&known("0.3.0"), Some("0.4.0-beta.1"), None),
            PushOutcome::NotTaggable
        );
        assert_eq!(
            push(&known("0.3.0"), Some("0.4.0"), Some("abc")),
            PushOutcome::AlreadyTagged {
                tag: "v0.4.0".into()
            }
        );
    }

    #[test]
    fn a_push_asks_the_remote_only_when_it_can_compare() {
        let after = Version::new("0.4.0");
        let failing = |_: &str| Err::<Option<String>, _>("offline");
        assert_eq!(
            cargo().decide_push(&Before::Unknown, Some(&after), failing),
            Ok(PushOutcome::CannotCompare {
                tag: "v0.4.0".into()
            })
        );
        assert_eq!(
            cargo().decide_push(&known("0.4.0"), Some(&after), failing),
            Err("offline")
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
        assert_eq!(Preset::Npm.lock_file(), Some("package-lock.json"));
        assert_eq!(Preset::Pnpm.lock(), None);
        assert_eq!(Preset::Yarn.lock(), None);
        assert_eq!(Preset::Yarn.lock_file(), None);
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
    fn the_changelog_stays_inside_the_repository_and_bump_defaults_apply() {
        let release = cargo();
        assert_eq!(release.changelog(), None);
        assert_eq!(release.bump().base(), "main");
        let release = release.with_changelog("CHANGELOG.md").unwrap();
        assert_eq!(release.changelog(), Some("CHANGELOG.md"));
        assert_eq!(
            cargo().with_changelog("../CHANGELOG.md"),
            Err(ReleaseError::File("../CHANGELOG.md".into()))
        );
    }
}
