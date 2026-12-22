//! The `[release]` table of `tools.toml`: the tag prefix, where the version lives, how a bump
//! opens its pull request and which changelog it rotates.

use serde::Deserialize;

use crate::domain::release::arch::{
    Arch, Aur as ArchAur, DEFAULT_KEY_ENV, DEFAULT_MESSAGE, Kind as ArchKind,
    Package as ArchPackage, Source as ArchSource, Sum as ArchSum,
};
use crate::domain::release::bump::{
    Bump, DEFAULT_BODY, DEFAULT_BRANCH, DEFAULT_TITLE, Template, WorkflowPin,
};
use crate::domain::release::image::Image;
use crate::domain::release::issue::{
    Body as IssueBody, DEFAULT_TITLE as ISSUE_DEFAULT_TITLE, Issue, Template as IssueTemplate,
};
use crate::domain::release::package::{Extra as PackageExtra, Package, StaticCheck};
use crate::domain::release::required::Required;
use crate::domain::release::{
    Format, KeyPath, Lock, Preset, Release, ReleaseError, Target, VersionSource,
};

/// `[release]`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReleaseConfig {
    /// What every release tag starts with.
    #[serde(default = "default_tag_prefix")]
    tag_prefix: String,
    /// `[release.version]`, required.
    version: VersionConfig,
    /// `[release.bump]`, its defaults when absent.
    #[serde(default)]
    bump: Option<BumpConfig>,
    /// `[release.issue]`, no bump issue filing when absent.
    #[serde(default)]
    issue: Option<IssueConfig>,
    /// `[release.changelog]`, no rotation when absent.
    #[serde(default)]
    changelog: Option<ChangelogConfig>,
    /// `[release.arch]`, no Arch packages when absent.
    #[serde(default)]
    arch: Option<ArchConfig>,
    /// `[release.image]`, its defaults when absent.
    #[serde(default)]
    image: Option<ImageConfig>,
    /// `[release.package]`, no archive when absent.
    #[serde(default)]
    package: Option<PackageConfig>,
}

/// `[release.package]`: the release archive of one target.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackageConfig {
    /// The archive stem: `<name>-<tag>-<target>.tar.gz`.
    name: String,
    /// The binaries, relative to `tools.toml`; `{target}` stands for the target triple.
    binaries: Vec<String>,
    /// Extra paths: a path kept as it is, or `{ from, to }`.
    #[serde(default)]
    extra: Vec<ExtraConfig>,
    /// Whether each binary must be statically linked: `true` (default), `false`, or the target
    /// pattern(s) the check applies to.
    #[serde(default, rename = "static")]
    static_check: Option<StaticConfig>,
}

/// `static = true`, `false`, `"*-linux-musl"` or `["*-linux-musl", ...]`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum StaticConfig {
    /// Every target or none.
    Flag(bool),
    /// One target pattern.
    One(String),
    /// Several target patterns.
    Many(Vec<String>),
}

/// `"LICENSE"` or `{ from = "result/share", to = "share" }`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum ExtraConfig {
    /// The same path in the archive.
    Same(String),
    /// A path stored under another one.
    Moved {
        /// The path in the repository.
        from: String,
        /// The path in the archive.
        to: String,
    },
}

/// `[release.image]`: how the container image tags are derived.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImageConfig {
    /// Whether a final release also gets `X.Y` and `latest` (default true).
    #[serde(default)]
    floating: Option<bool>,
}

/// `[release.arch]`: the PKGBUILDs that follow the release.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArchConfig {
    /// `[[release.arch.packages]]`.
    #[serde(default)]
    packages: Vec<ArchPackageConfig>,
    /// `[release.arch.aur]`, its defaults when absent.
    #[serde(default)]
    aur: Option<ArchAurConfig>,
}

/// `[release.arch.aur]`: how the packages are published to the AUR.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArchAurConfig {
    /// The environment variable holding the SSH private key (`AUR_SSH_KEY`).
    #[serde(default)]
    ssh_key_env: Option<String>,
    /// The commit message template (`Update to {version}`).
    #[serde(default)]
    message: Option<String>,
}

/// `[[release.arch.packages]]`: one PKGBUILD.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArchPackageConfig {
    /// The PKGBUILD, relative to `tools.toml`.
    file: String,
    /// `release` (the default) or `git`.
    #[serde(default)]
    kind: Option<ArchKindConfig>,
    /// Checksum array name to its source.
    #[serde(default)]
    sums: std::collections::BTreeMap<String, ArchSourceConfig>,
    /// The AUR package this is published as; not published when absent.
    #[serde(default)]
    aur: Option<String>,
    /// Extra files published with the PKGBUILD, relative to its directory.
    #[serde(default)]
    files: Vec<String>,
}

/// `kind = "release"` or `kind = "git"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ArchKindConfig {
    /// Follows the release.
    Release,
    /// Follows the branch.
    Git,
}

/// `{ url = "..." }` or `{ checksum_url = "..." }`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArchSourceConfig {
    /// A download to hash.
    #[serde(default)]
    url: Option<String>,
    /// A published `.sha256` file to read.
    #[serde(default)]
    checksum_url: Option<String>,
}

/// `[release.bump]`: every key is optional.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BumpConfig {
    /// The branch a bump starts from and its pull request targets.
    #[serde(default)]
    base: Option<String>,
    /// The bump branch template.
    #[serde(default)]
    branch: Option<String>,
    /// The commit and pull request title template.
    #[serde(default)]
    title: Option<String>,
    /// The pull request body template, also the commit body.
    #[serde(default)]
    body: Option<String>,
    /// Shell commands run on the bump commit before the push.
    #[serde(default)]
    verify: Vec<String>,
    /// `[[release.bump.pins]]`: workflow files whose action version pins follow the release.
    #[serde(default)]
    pins: Vec<PinConfig>,
}

/// `[release.issue]`: the bump issue `tools release issue` files.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IssueConfig {
    /// The labels the issue gets (required, at least one).
    #[serde(default)]
    labels: Vec<String>,
    /// The title template.
    #[serde(default)]
    title: Option<String>,
    /// The body template.
    #[serde(default)]
    body: Option<String>,
    /// A file with the body template, relative to `tools.toml`.
    #[serde(default)]
    body_file: Option<String>,
    /// The issue it becomes a sub-issue of.
    #[serde(default)]
    parent: Option<u64>,
}

impl ReleaseConfig {
    /// The `[release.issue]` table, when declared.
    #[must_use]
    pub const fn issue(&self) -> Option<&IssueConfig> {
        self.issue.as_ref()
    }
}

impl IssueConfig {
    /// The labels the issue gets.
    #[must_use]
    pub fn labels(&self) -> &[String] {
        &self.labels
    }
}

/// `[[release.bump.pins]]`: the steps of one workflow that run `uses` get the new release tag
/// as their `with.version`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PinConfig {
    /// The workflow file, relative to `tools.toml`.
    file: String,
    /// The `uses` values of the steps to pin (for example `./actions/release-tag`).
    uses: Vec<String>,
}

/// `[release.changelog]`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangelogConfig {
    /// The Keep a Changelog file a bump rotates, relative to `tools.toml`.
    file: String,
    /// `[[release.changelog.required_sections]]`.
    #[serde(default)]
    required_sections: Vec<RequiredSectionConfig>,
}

/// `[[release.changelog.required_sections]]`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RequiredSectionConfig {
    /// The heading text a release's section must hold.
    heading: String,
    /// Only versions below this `X.Y.Z` need it.
    #[serde(default)]
    until: Option<String>,
    /// Whether release candidates need it too, `true` when absent.
    #[serde(default)]
    prereleases: Option<bool>,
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
    /// The lockfile sync: a table overriding the preset's fields, or `false` to turn it off.
    #[serde(default)]
    lock: Option<LockConfig>,
    /// Whether a bump also rewrites the versions of workspace path dependencies; on for
    /// `builtin:cargo`, off otherwise.
    #[serde(default)]
    pins: Option<bool>,
    /// Other manifests the bump writes the same version into and `release check` verifies.
    #[serde(default)]
    mirrors: Vec<TargetConfig>,
    /// Where the integer version code is kept.
    #[serde(default)]
    version_code: Option<TargetConfig>,
}

/// `{ file = "...", format = "toml", key = "a.b" }`: one value in one manifest.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TargetConfig {
    /// The manifest file, relative to `tools.toml`.
    file: String,
    /// The manifest syntax.
    format: FormatConfig,
    /// One dotted key path.
    key: String,
}

impl TryFrom<TargetConfig> for Target {
    type Error = ReleaseError;

    fn try_from(config: TargetConfig) -> Result<Self, Self::Error> {
        let format = match config.format {
            FormatConfig::Toml => Format::Toml,
            FormatConfig::Json => Format::Json,
        };
        Self::new(config.file, format, KeyPath::parse(&config.key)?)
    }
}

/// `lock = { command = "...", file = "..." }` or `lock = false`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum LockConfig {
    /// `false` turns the preset's lock off; `true` is rejected.
    Off(bool),
    /// The command and the lockfile, each overriding the preset's.
    Table(LockTable),
}

/// The fields of a `lock` table.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LockTable {
    /// The shell command that syncs the lockfile.
    #[serde(default)]
    command: Option<String>,
    /// The lockfile it rewrites; an empty string turns the preset's off.
    #[serde(default)]
    file: Option<String>,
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
        let release = Self::new(config.tag_prefix, VersionSource::try_from(config.version)?)?;
        let release = match config.issue {
            Some(issue) => release.with_issue(Issue::try_from(issue)?),
            None => release,
        };
        let release = match config.bump {
            Some(bump) => release.with_bump(Bump::try_from(bump)?),
            None => release,
        };
        let release = match config.arch {
            Some(arch) => release.with_arch(Arch::try_from(arch)?),
            None => release,
        };
        let release = match config.image {
            Some(image) => {
                release.with_image(Image::default().with_floating(image.floating.unwrap_or(true)))
            }
            None => release,
        };
        let release = match config.package {
            Some(package) => release.with_package(Package::try_from(package)?),
            None => release,
        };
        match config.changelog {
            Some(changelog) => {
                let required = changelog
                    .required_sections
                    .into_iter()
                    .map(|rule| {
                        Required::new(
                            rule.heading,
                            rule.until.as_deref(),
                            rule.prereleases.unwrap_or(true),
                        )
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                release
                    .with_changelog(changelog.file)?
                    .with_required_sections(required)
            }
            None => Ok(release),
        }
    }
}

impl TryFrom<PackageConfig> for Package {
    type Error = ReleaseError;

    fn try_from(config: PackageConfig) -> Result<Self, Self::Error> {
        let extra = config
            .extra
            .into_iter()
            .map(|extra| match extra {
                ExtraConfig::Same(path) => PackageExtra::new(path.clone(), path),
                ExtraConfig::Moved { from, to } => PackageExtra::new(from, to),
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(
            Self::new(config.name, config.binaries, extra)?.with_static_check(
                match config.static_check {
                    None | Some(StaticConfig::Flag(true)) => StaticCheck::All,
                    Some(StaticConfig::Flag(false)) => StaticCheck::None,
                    Some(StaticConfig::One(pattern)) => StaticCheck::targets([pattern]),
                    Some(StaticConfig::Many(patterns)) => StaticCheck::targets(patterns),
                },
            ),
        )
    }
}

impl TryFrom<ArchConfig> for Arch {
    type Error = ReleaseError;

    fn try_from(config: ArchConfig) -> Result<Self, Self::Error> {
        let packages = config
            .packages
            .into_iter()
            .map(|package| {
                let kind = match package.kind {
                    Some(ArchKindConfig::Git) => ArchKind::Git,
                    Some(ArchKindConfig::Release) | None => ArchKind::Release,
                };
                let sums = package
                    .sums
                    .into_iter()
                    .map(|(array, source)| {
                        let source = match (source.url, source.checksum_url) {
                            (Some(url), None) => ArchSource::Url(url),
                            (None, Some(url)) => ArchSource::Checksum(url),
                            _ => {
                                return Err(ReleaseError::Arch(format!(
                                    "`{array}` takes exactly one of `url` and `checksum_url`"
                                )));
                            }
                        };
                        ArchSum::new(array, source)
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                ArchPackage::new(package.file, kind, sums)?.with_aur(package.aur, package.files)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let aur = match config.aur {
            Some(aur) => ArchAur::new(
                aur.ssh_key_env
                    .unwrap_or_else(|| DEFAULT_KEY_ENV.to_owned()),
                aur.message.unwrap_or_else(|| DEFAULT_MESSAGE.to_owned()),
            )?,
            None => ArchAur::default(),
        };
        Ok(Self::new(packages)?.with_aur(aur))
    }
}

impl TryFrom<IssueConfig> for Issue {
    type Error = ReleaseError;

    fn try_from(config: IssueConfig) -> Result<Self, Self::Error> {
        let body = match (config.body, config.body_file) {
            (Some(_), Some(_)) => {
                return Err(ReleaseError::Issue(
                    "`body` and `body_file` are exclusive: declare one".to_owned(),
                ));
            }
            (Some(text), None) => IssueBody::Inline(IssueTemplate::new("issue.body", text)?),
            (None, Some(file)) => IssueBody::File(file),
            (None, None) => IssueBody::Default,
        };
        Self::new(
            config.labels,
            IssueTemplate::new(
                "issue.title",
                config
                    .title
                    .unwrap_or_else(|| ISSUE_DEFAULT_TITLE.to_owned()),
            )?,
            body,
            config.parent,
        )
    }
}

impl TryFrom<BumpConfig> for Bump {
    type Error = ReleaseError;

    fn try_from(config: BumpConfig) -> Result<Self, Self::Error> {
        let template = |name, text: Option<String>, default: &str| {
            Template::new(name, text.unwrap_or_else(|| default.to_owned()))
        };
        let pins = config
            .pins
            .into_iter()
            .map(|pin| WorkflowPin::new(pin.file, pin.uses))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self::new(
            config.base.unwrap_or_else(|| "main".to_owned()),
            template("bump.branch", config.branch, DEFAULT_BRANCH)?,
            template("bump.title", config.title, DEFAULT_TITLE)?,
            template("bump.body", config.body, DEFAULT_BODY)?,
            config.verify,
        )?
        .with_pins(pins))
    }
}

/// The lock of a source: the preset's, with each field of a `lock` table overriding it.
fn lock(config: Option<LockConfig>, preset: Option<Preset>) -> Result<Option<Lock>, ReleaseError> {
    let preset_command = preset.and_then(Preset::lock).map(str::to_owned);
    let preset_file = preset.and_then(Preset::lock_file).map(str::to_owned);
    let (command, file) = match config {
        Some(LockConfig::Off(false)) => return Ok(None),
        Some(LockConfig::Off(true)) => return Err(ReleaseError::LockTrue),
        None => (preset_command, preset_file),
        Some(LockConfig::Table(table)) => {
            let file = match table.file {
                Some(file) if file.is_empty() => None,
                Some(file) => Some(file),
                None => preset_file,
            };
            (table.command.or(preset_command), file)
        }
    };
    match command {
        Some(command) => Lock::new(command, file).map(Some),
        None if file.is_some() => Err(ReleaseError::Missing("lock.command")),
        None => Ok(None),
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
        let pins = config.pins.unwrap_or(preset == Some(Preset::Cargo));
        let mirrors = config
            .mirrors
            .into_iter()
            .map(Target::try_from)
            .collect::<Result<Vec<_>, _>>()?;
        let version_code = config.version_code.map(Target::try_from).transpose()?;
        Self::new(file, format, keys, lock(config.lock, preset)?)?
            .with_pins(pins)?
            .with_targets(mirrors, version_code)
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
    fn pins_are_on_for_cargo_only_unless_set() {
        let pins = |text: &str| release(text).unwrap().source().pins();
        assert!(pins("[version]\nsource = \"builtin:cargo\"\n"));
        assert!(!pins(
            "[version]\nsource = \"builtin:cargo\"\npins = false\n"
        ));
        assert!(!pins("[version]\nsource = \"builtin:npm\"\n"));
        assert!(pins(
            "[version]\nfile = \"x.toml\"\nformat = \"toml\"\nkey = \"a\"\npins = true\n"
        ));
        assert_eq!(
            release("[version]\nsource = \"builtin:npm\"\npins = true\n"),
            Err(ReleaseError::PinsFormat)
        );
    }

    #[test]
    fn workflow_pins_are_declared_per_file_with_their_actions() {
        let declared = release(
            "[version]\nsource = \"builtin:cargo\"\n[[bump.pins]]\nfile = \"a.yml\"\nuses = [\"./\", \"./x\"]\n",
        )
        .unwrap();
        let pins = declared.bump().pins();
        assert_eq!(pins.len(), 1);
        assert_eq!(pins[0].file(), "a.yml");
        assert_eq!(pins[0].uses(), ["./", "./x"]);
        for bad in [
            "[[bump.pins]]\nfile = \"a.yml\"\nuses = []\n",
            "[[bump.pins]]\nfile = \" \"\nuses = [\"./\"]\n",
        ] {
            let text = format!("[version]\nsource = \"builtin:cargo\"\n{bad}");
            assert!(release(&text).is_err(), "{bad}");
        }
    }

    #[test]
    fn mirrors_and_the_version_code_are_declared_as_targets() {
        let release = release(
            "[version]\nsource = \"builtin:cargo\"\nversion_code = { file = \"app/libs.versions.toml\", format = \"toml\", key = \"versions.code\" }\n[[version.mirrors]]\nfile = \"app/libs.versions.toml\"\nformat = \"toml\"\nkey = \"versions.app\"\n[[version.mirrors]]\nfile = \"app/package.json\"\nformat = \"json\"\nkey = \"meta.version\"\n",
        )
        .unwrap();
        let source = release.source();
        let files: Vec<&str> = source.mirrors().iter().map(Target::file).collect();
        assert_eq!(files, ["app/libs.versions.toml", "app/package.json"]);
        assert_eq!(source.mirrors()[1].format(), Format::Json);
        assert_eq!(
            source.version_code().unwrap().key().to_string(),
            "versions.code"
        );
    }

    #[test]
    fn a_mirror_needs_file_format_and_one_key_and_not_the_primary_file() {
        for text in [
            "[version]\nsource = \"builtin:cargo\"\n[[version.mirrors]]\nfile = \"a.toml\"\nkey = \"v\"\n",
            "[version]\nsource = \"builtin:cargo\"\n[[version.mirrors]]\nfile = \"a.toml\"\nformat = \"toml\"\nkey = [\"v\", \"w\"]\n",
        ] {
            assert!(toml::from_str::<ReleaseConfig>(text).is_err(), "{text}");
        }
        assert!(
            release(
                "[version]\nsource = \"builtin:cargo\"\n[[version.mirrors]]\nfile = \"Cargo.toml\"\nformat = \"toml\"\nkey = \"v\"\n"
            )
            .is_err()
        );
    }

    #[test]
    fn a_preset_alone_gives_its_fields_and_the_v_prefix() {
        let release = release("[version]\nsource = \"builtin:cargo\"\n").unwrap();
        assert_eq!(release.tag_prefix(), "v");
        let source = release.source();
        assert_eq!(source.file(), "Cargo.toml");
        assert_eq!(source.format(), Format::Toml);
        assert_eq!(source.keys(), Preset::Cargo.keys());
        let lock = source.lock().unwrap();
        assert_eq!(lock.command(), "cargo update --workspace");
        assert_eq!(lock.file(), Some("Cargo.lock"));
        assert_eq!(release.changelog(), None);
        assert_eq!(release.bump(), &Bump::default());
    }

    #[test]
    fn every_preset_field_can_be_overridden() {
        let release = release(
            "tag_prefix = \"app-v\"\n[version]\nsource = \"builtin:npm\"\nfile = \"web/package.json\"\nkey = [\"meta.version\", \"version\"]\nlock = false\n",
        )
        .unwrap();
        assert_eq!(release.tag_prefix(), "app-v");
        let source = release.source();
        assert_eq!(source.file(), "web/package.json");
        assert_eq!(source.format(), Format::Json);
        let keys: Vec<String> = source.keys().iter().map(ToString::to_string).collect();
        assert_eq!(keys, ["meta.version", "version"]);
        assert_eq!(source.lock(), None, "lock = false turns the preset's off");
    }

    #[test]
    fn a_source_can_be_declared_without_a_preset() {
        let release = release(
            "[version]\nfile = \"pyproject.toml\"\nformat = \"toml\"\nkey = \"project.version\"\nlock = { command = \"uv lock\", file = \"uv.lock\" }\n",
        )
        .unwrap();
        let source = release.source();
        assert_eq!(source.file(), "pyproject.toml");
        assert_eq!(source.keys(), [KeyPath::parse("project.version").unwrap()]);
        let lock = source.lock().unwrap();
        assert_eq!((lock.command(), lock.file()), ("uv lock", Some("uv.lock")));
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
            toml::from_str::<ReleaseConfig>("bumps = 1\n[version]\nsource = \"builtin:npm\"\n")
                .is_err()
        );
    }

    #[test]
    fn each_lock_field_overrides_the_preset() {
        let lock = |table: &str| {
            release(&format!("[version]\nsource = \"builtin:cargo\"\n{table}"))
                .map(|release| release.source().lock().cloned())
        };
        let file_only = lock("[version.lock]\nfile = \"crates/Cargo.lock\"\n")
            .unwrap()
            .unwrap();
        assert_eq!(file_only.command(), "cargo update --workspace");
        assert_eq!(file_only.file(), Some("crates/Cargo.lock"));
        let command_only = lock("lock = { command = \"cargo generate-lockfile\" }\n")
            .unwrap()
            .unwrap();
        assert_eq!(command_only.file(), Some("Cargo.lock"));
        let no_file = lock("lock = { file = \"\" }\n").unwrap().unwrap();
        assert_eq!(no_file.file(), None, "an empty file turns the preset's off");
        assert_eq!(lock("lock = true\n"), Err(ReleaseError::LockTrue));
        assert_eq!(
            release("[version]\nsource = \"builtin:pnpm\"\nlock = { file = \"pnpm-lock.yaml\" }\n"),
            Err(ReleaseError::Missing("lock.command")),
            "a lockfile without a command"
        );
        assert!(
            toml::from_str::<ReleaseConfig>(
                "[version]\nsource = \"builtin:npm\"\nlock = \"npm i\"\n"
            )
            .is_err(),
            "the string form is gone"
        );
        assert!(
            toml::from_str::<ReleaseConfig>(
                "[version]\nsource = \"builtin:npm\"\nlock = { cmd = \"npm i\" }\n"
            )
            .is_err()
        );
    }

    #[test]
    fn required_changelog_sections_are_read_and_validated() {
        let base = "[version]\nsource = \"builtin:cargo\"\n[changelog]\nfile = \"CHANGELOG.md\"\n";
        let release = release(&format!(
            "{base}[[changelog.required_sections]]\nheading = \"Security status\"\nuntil = \"1.0.0\"\nprereleases = false\n[[changelog.required_sections]]\nheading = \"Notes\"\n"
        ))
        .unwrap();
        let rules = release.required_sections();
        assert_eq!(rules.len(), 2);
        assert_eq!(rules[0].heading(), "Security status");
        for bad in [
            "heading = \" \"\n",
            "heading = \"A\"\nuntil = \"1.0\"\n",
            "heading = \"A\"\nsince = \"1.0.0\"\n",
        ] {
            assert!(
                release_result(&format!("{base}[[changelog.required_sections]]\n{bad}")),
                "{bad}"
            );
        }
        assert!(release_result(&format!(
            "{base}[[changelog.required_sections]]\nheading = \"A\"\n[[changelog.required_sections]]\nheading = \"A\"\n"
        )));
    }

    /// Whether the text does not make a valid `[release]`.
    fn release_result(text: &str) -> bool {
        toml::from_str::<ReleaseConfig>(text)
            .map_err(|_| ())
            .and_then(|config| Release::try_from(config).map_err(|_| ()))
            .is_err()
    }

    #[test]
    fn the_bump_and_changelog_tables_are_read_and_validated() {
        let release = release(
            "[version]\nsource = \"builtin:cargo\"\n[bump]\nbase = \"trunk\"\nbranch = \"release/{version}\"\ntitle = \"Release {version}\"\nverify = [\"just check\"]\n[changelog]\nfile = \"CHANGELOG.md\"\n",
        )
        .unwrap();
        let bump = release.bump();
        assert_eq!(bump.base(), "trunk");
        assert_eq!(bump.branch().as_str(), "release/{version}");
        assert_eq!(bump.body().as_str(), DEFAULT_BODY);
        assert_eq!(bump.verify(), ["just check"]);
        assert!(bump.needs_issue(), "the default body still uses {{issue}}");
        assert_eq!(release.changelog(), Some("CHANGELOG.md"));
        assert_eq!(
            super::tests::release(
                "[version]\nsource = \"builtin:cargo\"\n[bump]\ntitle = \"bump {versoin}\"\n"
            ),
            Err(ReleaseError::Placeholder {
                setting: "bump.title",
                placeholder: "versoin".into(),
                allowed: crate::domain::release::bump::PLACEHOLDER_LIST,
            })
        );
        assert_eq!(
            super::tests::release(
                "[version]\nsource = \"builtin:cargo\"\n[bump]\nverify = [\"\"]\n"
            ),
            Err(ReleaseError::Blank("bump.verify"))
        );
        assert_eq!(
            super::tests::release(
                "[version]\nsource = \"builtin:cargo\"\n[changelog]\nfile = \"/c.md\"\n"
            ),
            Err(ReleaseError::File("/c.md".into()))
        );
        assert!(
            toml::from_str::<ReleaseConfig>("[version]\nsource = \"builtin:cargo\"\n[changelog]\n")
                .is_err(),
            "a changelog table names its file"
        );
    }

    #[test]
    fn the_issue_table_is_read_with_its_defaults() {
        let release = release(
            "[version]\nsource = \"builtin:cargo\"\n[issue]\nlabels = [\"type:chore\", \"area:tooling\"]\nbody_file = \".github/r.md\"\nparent = 12\n",
        )
        .unwrap();
        let issue = release.issue().expect("declared");
        assert_eq!(issue.labels(), ["type:chore", "area:tooling"]);
        assert_eq!(issue.title().as_str(), "chore: bump version to {version}");
        assert_eq!(issue.body(), &IssueBody::File(".github/r.md".into()));
        assert_eq!(issue.parent(), Some(12));
        let bare = super::tests::release(
            "[version]\nsource = \"builtin:cargo\"\n[issue]\nlabels = [\"a\"]\n",
        )
        .unwrap();
        assert_eq!(bare.issue().unwrap().body(), &IssueBody::Default);
        assert!(
            super::tests::release("[version]\nsource = \"builtin:cargo\"\n")
                .unwrap()
                .issue()
                .is_none()
        );
    }

    #[test]
    fn a_bad_issue_table_is_refused() {
        let load = |issue: &str| {
            super::tests::release(&format!(
                "[version]\nsource = \"builtin:cargo\"\n[issue]\n{issue}"
            ))
        };
        for bad in [
            "",
            "labels = []\n",
            "labels = [\"a\", \"a\"]\n",
            "labels = [\" \"]\n",
            "labels = [\"a\"]\nbody = \"x\"\nbody_file = \"y\"\n",
            "labels = [\"a\"]\nbody_file = \" \"\n",
            "labels = [\"a\"]\nparent = 0\n",
        ] {
            assert!(
                matches!(
                    load(bad),
                    Err(ReleaseError::Issue(_) | ReleaseError::Blank(_))
                ),
                "{bad}"
            );
        }
        assert_eq!(
            load("labels = [\"a\"]\ntitle = \"bump {issue}\"\n"),
            Err(ReleaseError::Placeholder {
                setting: "issue.title",
                placeholder: "issue".into(),
                allowed: crate::domain::release::issue::PLACEHOLDER_LIST,
            })
        );
        assert_eq!(
            load("labels = [\"a\"]\nbody = \"{closes}\"\n"),
            Err(ReleaseError::Placeholder {
                setting: "issue.body",
                placeholder: "closes".into(),
                allowed: crate::domain::release::issue::PLACEHOLDER_LIST,
            })
        );
        assert!(
            toml::from_str::<ReleaseConfig>(
                "[version]\nsource = \"builtin:cargo\"\n[issue]\nlabels = [\"a\"]\nlabel = \"b\"\n"
            )
            .is_err(),
            "unknown keys are refused"
        );
    }
}

#[cfg(test)]
mod arch_tests {
    use super::*;

    fn release(text: &str) -> Result<Release, ReleaseError> {
        let config: ReleaseConfig =
            toml::from_str(&format!("[version]\nsource = \"builtin:cargo\"\n{text}")).unwrap();
        Release::try_from(config)
    }

    #[test]
    fn arch_packages_load() {
        let release = release(
            "[[arch.packages]]\nfile = \"a/PKGBUILD\"\nsums = { sha256sums = { url = \"u\" }, sha256sums_x86_64 = { checksum_url = \"c\" } }\n[[arch.packages]]\nfile = \"g/PKGBUILD\"\nkind = \"git\"\n",
        )
        .unwrap();
        let packages = release.arch().unwrap().packages();
        assert_eq!(packages.len(), 2);
        assert_eq!(packages[0].sums().len(), 2);
        assert_eq!(packages[1].kind(), ArchKind::Git);
    }

    #[test]
    fn aur_keys_load_with_their_defaults() {
        let release = release(
            "[[arch.packages]]\nfile = \"a/PKGBUILD\"\naur = \"demo\"\nfiles = [\"demo.install\"]\n[arch.aur]\nssh_key_env = \"K\"\nmessage = \"{pkg} {version}\"\n[[arch.packages]]\nfile = \"b/PKGBUILD\"\n",
        )
        .unwrap();
        let arch = release.arch().unwrap();
        assert_eq!(arch.packages()[0].aur(), Some("demo"));
        assert_eq!(arch.packages()[0].files(), ["demo.install"]);
        assert_eq!(arch.packages()[1].aur(), None);
        assert_eq!(arch.aur().key_env(), "K");
        let plain = release_default();
        assert_eq!(plain.key_env(), "AUR_SSH_KEY");
    }

    fn release_default() -> ArchAur {
        let release = release("[[arch.packages]]\nfile = \"a/PKGBUILD\"\n").unwrap();
        release.arch().unwrap().aur().clone()
    }

    #[test]
    fn invalid_arch_tables_are_refused() {
        for text in [
            "[arch]\n",
            "[[arch.packages]]\nfile = \"a\"\nsums = { sha256sums = {} }\n",
            "[[arch.packages]]\nfile = \"a\"\nsums = { sha256sums = { url = \"u\", checksum_url = \"c\" } }\n",
            "[[arch.packages]]\nfile = \"a\"\nkind = \"git\"\nsums = { sha256sums = { url = \"u\" } }\n",
            "[[arch.packages]]\nfile = \"/etc/x\"\n",
            "[[arch.packages]]\nfile = \"a\"\nfiles = [\"x\"]\n",
            "[[arch.packages]]\nfile = \"a\"\naur = \"a b\"\n",
            "[[arch.packages]]\nfile = \"a\"\n[arch.aur]\nmessage = \"{x}\"\n",
            "[[arch.packages]]\nfile = \"a\"\n[arch.aur]\nssh_key_env = \"A-B\"\n",
        ] {
            assert!(release(text).is_err(), "{text}");
        }
        assert!(
            toml::from_str::<ReleaseConfig>(
                "[version]\nsource = \"builtin:cargo\"\n[arch]\nbogus = 1\n"
            )
            .is_err()
        );
    }
}

#[cfg(test)]
mod image_tests {
    use super::*;

    fn release(text: &str) -> Result<Release, ReleaseError> {
        let config: ReleaseConfig =
            toml::from_str(&format!("[version]\nsource = \"builtin:cargo\"\n{text}")).unwrap();
        Release::try_from(config)
    }

    #[test]
    fn floating_tags_are_on_by_default() {
        assert!(release("").unwrap().image().floating());
        assert!(release("[image]\n").unwrap().image().floating());
    }

    #[test]
    fn floating_can_be_turned_off() {
        let release = release("[image]\nfloating = false\n").unwrap();
        assert!(!release.image().floating());
    }

    #[test]
    fn unknown_image_keys_are_refused() {
        assert!(
            toml::from_str::<ReleaseConfig>(
                "[version]\nsource = \"builtin:cargo\"\n[image]\nlatest = false\n"
            )
            .is_err()
        );
    }
}

#[cfg(test)]
mod package_tests {
    use super::*;

    fn release(text: &str) -> Result<Release, ReleaseError> {
        let config: ReleaseConfig =
            toml::from_str(&format!("[version]\nsource = \"builtin:cargo\"\n{text}")).unwrap();
        Release::try_from(config)
    }

    #[test]
    fn the_package_table_is_optional() {
        assert!(release("").unwrap().package().is_none());
    }

    #[test]
    fn a_package_reads_binaries_extras_and_the_static_flag() {
        let release = release(
            "[package]\nname = \"app\"\nbinaries = [\"r/{target}/app\"]\nstatic = false\nextra = [\"LICENSE\", { from = \"r/share\", to = \"share\" }]\n",
        )
        .unwrap();
        let package = release.package().unwrap();
        assert_eq!(package.name(), "app");
        assert_eq!(package.binaries(), ["r/{target}/app"]);
        assert!(!package.static_check("any"));
        assert_eq!(package.extra()[0].to(), "LICENSE");
        assert_eq!(package.extra()[1].from(), "r/share");
        assert_eq!(package.extra()[1].to(), "share");
    }

    #[test]
    fn the_static_check_defaults_on() {
        let release = release("[package]\nname = \"a\"\nbinaries = [\"a\"]\n").unwrap();
        assert!(release.package().unwrap().static_check("any"));
    }

    #[test]
    fn the_static_check_can_name_target_patterns() {
        for value in [
            "\"*-linux-musl\"",
            "[\"x86_64-*-linux-musl\", \"*-linux-musl\"]",
        ] {
            let release = release(&format!(
                "[package]\nname = \"a\"\nbinaries = [\"a\"]\nstatic = {value}\n"
            ))
            .unwrap();
            let package = release.package().unwrap();
            assert!(package.static_check("aarch64-unknown-linux-musl"));
            assert!(!package.static_check("aarch64-apple-darwin"));
        }
        let none = release("[package]\nname = \"a\"\nbinaries = [\"a\"]\nstatic = []\n").unwrap();
        assert!(!none.package().unwrap().static_check("x-linux-musl"));
    }

    #[test]
    fn a_static_value_that_is_neither_a_flag_nor_patterns_is_refused() {
        assert!(
            toml::from_str::<ReleaseConfig>(
                "[package]\nname = \"a\"\nbinaries = [\"a\"]\nstatic = 3\n"
            )
            .is_err()
        );
    }

    #[test]
    fn invalid_package_tables_are_refused() {
        for text in [
            "[package]\nname = \"a\"\nbinaries = []\n",
            "[package]\nname = \"a b\"\nbinaries = [\"a\"]\n",
            "[package]\nname = \"a\"\nbinaries = [\"/a\"]\n",
            "[package]\nname = \"a\"\nbinaries = [\"a\"]\nextra = [\"../x\"]\n",
        ] {
            assert!(release(text).is_err(), "{text}");
        }
        assert!(
            toml::from_str::<ReleaseConfig>(
                "[version]\nsource = \"builtin:cargo\"\n[package]\nname = \"a\"\nbinaries = [\"a\"]\nbogus = 1\n"
            )
            .is_err()
        );
    }
}
