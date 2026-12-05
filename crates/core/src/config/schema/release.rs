//! The `[release]` table of `tools.toml`: the tag prefix and where the version lives.

use serde::Deserialize;

use crate::domain::release::{Format, KeyPath, Preset, Release, ReleaseError, VersionSource};

/// `[release]`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReleaseConfig {
    /// What every release tag starts with.
    #[serde(default = "default_tag_prefix")]
    tag_prefix: String,
    /// `[release.version]`, required.
    version: VersionConfig,
}

fn default_tag_prefix() -> String {
    "v".to_owned()
}

/// `[release.version]`: a `builtin:` preset, any of whose fields can be overridden, or a source
/// declared field by field.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VersionConfig {
    /// `builtin:cargo`, `builtin:npm`, `builtin:pnpm` or `builtin:yarn`.
    #[serde(default)]
    source: Option<String>,
    /// The manifest file, relative to `tools.toml`.
    #[serde(default)]
    file: Option<String>,
    /// The manifest syntax.
    #[serde(default)]
    format: Option<FormatConfig>,
    /// One dotted key path, or candidates tried in order.
    #[serde(default)]
    key: Option<KeyConfig>,
    /// The lockfile sync command; an empty string turns a preset's off.
    #[serde(default)]
    lock: Option<String>,
}

/// The manifest syntax, as spelled in `tools.toml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FormatConfig {
    /// TOML.
    Toml,
    /// JSON.
    Json,
}

/// `key = "a.b"` or `key = ["a.b", "c"]`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum KeyConfig {
    /// One key path.
    One(String),
    /// Candidate key paths, the first present wins.
    Many(Vec<String>),
}

impl TryFrom<ReleaseConfig> for Release {
    type Error = ReleaseError;

    fn try_from(config: ReleaseConfig) -> Result<Self, Self::Error> {
        Self::new(config.tag_prefix, VersionSource::try_from(config.version)?)
    }
}

impl TryFrom<VersionConfig> for VersionSource {
    type Error = ReleaseError;

    fn try_from(config: VersionConfig) -> Result<Self, Self::Error> {
        let preset = config.source.as_deref().map(Preset::parse).transpose()?;
        let file = match (config.file, preset) {
            (Some(file), _) => file,
            (None, Some(preset)) => preset.file().to_owned(),
            (None, None) => return Err(ReleaseError::Missing("file")),
        };
        let format = match (config.format, preset) {
            (Some(FormatConfig::Toml), _) => Format::Toml,
            (Some(FormatConfig::Json), _) => Format::Json,
            (None, Some(preset)) => preset.format(),
            (None, None) => return Err(ReleaseError::Missing("format")),
        };
        let keys = match (config.key, preset) {
            (Some(KeyConfig::One(key)), _) => vec![KeyPath::parse(&key)?],
            (Some(KeyConfig::Many(keys)), _) => keys
                .iter()
                .map(|key| KeyPath::parse(key))
                .collect::<Result<_, _>>()?,
            (None, Some(preset)) => preset.keys(),
            (None, None) => return Err(ReleaseError::Missing("key")),
        };
        let lock = config
            .lock
            .or_else(|| preset.and_then(Preset::lock).map(str::to_owned));
        Self::new(file, format, keys, lock)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(text: &str) -> Result<Release, ReleaseError> {
        let config: ReleaseConfig = toml::from_str(text).expect("parses");
        Release::try_from(config)
    }

    #[test]
    fn a_preset_alone_gives_its_fields_and_the_v_prefix() {
        let release = release("[version]\nsource = \"builtin:cargo\"\n").unwrap();
        assert_eq!(release.tag_prefix(), "v");
        let source = release.source();
        assert_eq!(source.file(), "Cargo.toml");
        assert_eq!(source.format(), Format::Toml);
        assert_eq!(source.keys(), Preset::Cargo.keys());
        assert_eq!(source.lock(), Some("cargo update --workspace"));
    }

    #[test]
    fn every_preset_field_can_be_overridden() {
        let release = release(
            "tag_prefix = \"app-v\"\n[version]\nsource = \"builtin:npm\"\nfile = \"web/package.json\"\nkey = [\"meta.version\", \"version\"]\nlock = \"\"\n",
        )
        .unwrap();
        assert_eq!(release.tag_prefix(), "app-v");
        let source = release.source();
        assert_eq!(source.file(), "web/package.json");
        assert_eq!(source.format(), Format::Json);
        let keys: Vec<String> = source.keys().iter().map(ToString::to_string).collect();
        assert_eq!(keys, ["meta.version", "version"]);
        assert_eq!(source.lock(), None, "an empty lock turns the preset's off");
    }

    #[test]
    fn a_source_can_be_declared_without_a_preset() {
        let release = release(
            "[version]\nfile = \"pyproject.toml\"\nformat = \"toml\"\nkey = \"project.version\"\nlock = \"uv lock\"\n",
        )
        .unwrap();
        let source = release.source();
        assert_eq!(source.file(), "pyproject.toml");
        assert_eq!(source.keys(), [KeyPath::parse("project.version").unwrap()]);
        assert_eq!(source.lock(), Some("uv lock"));
    }

    #[test]
    fn without_a_preset_file_format_and_key_are_required() {
        assert_eq!(
            release("[version]\nformat = \"json\"\nkey = \"v\"\n"),
            Err(ReleaseError::Missing("file"))
        );
        assert_eq!(
            release("[version]\nfile = \"a\"\nkey = \"v\"\n"),
            Err(ReleaseError::Missing("format"))
        );
        assert_eq!(
            release("[version]\nfile = \"a\"\nformat = \"json\"\n"),
            Err(ReleaseError::Missing("key"))
        );
    }

    #[test]
    fn an_unknown_preset_or_bad_key_is_rejected() {
        assert_eq!(
            release("[version]\nsource = \"builtin:bun\"\n"),
            Err(ReleaseError::UnknownPreset("builtin:bun".into()))
        );
        assert_eq!(
            release("[version]\nsource = \"builtin:npm\"\nkey = \"a..b\"\n"),
            Err(ReleaseError::Key("a..b".into()))
        );
        assert_eq!(
            release("[version]\nsource = \"builtin:npm\"\nkey = []\n"),
            Err(ReleaseError::NoKey)
        );
    }

    #[test]
    fn the_version_table_is_required_and_unknown_keys_are_rejected() {
        assert!(toml::from_str::<ReleaseConfig>("tag_prefix = \"v\"\n").is_err());
        assert!(
            toml::from_str::<ReleaseConfig>("[version]\nsource = \"builtin:npm\"\nfiles = \"x\"\n")
                .is_err()
        );
        assert!(
            toml::from_str::<ReleaseConfig>("bump = 1\n[version]\nsource = \"builtin:npm\"\n")
                .is_err()
        );
    }
}
