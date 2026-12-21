//! `[release.package]`: the release archive of one target.
//!
//! An archive `<name>-<tag>-<target>.tar.gz` holds one top-level directory of the same name with
//! the declared binaries and extra paths. Binary and extra paths may use `{target}`.

use super::{ReleaseError, inside_repository};
use crate::domain::architecture::Glob;

/// What `{target}` stands for in a path.
pub const TARGET_PLACEHOLDER: &str = "{target}";

/// One extra path of the archive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Extra {
    from: String,
    to: String,
}

impl Extra {
    /// The path `from` (relative to the repository) stored as `to` in the archive.
    ///
    /// # Errors
    ///
    /// Returns [`ReleaseError::Package`] when either path is blank, absolute or leaves its root.
    pub fn new(from: impl Into<String>, to: impl Into<String>) -> Result<Self, ReleaseError> {
        let (from, to) = (from.into(), to.into());
        for path in [&from, &to] {
            if !inside_repository(path) {
                return Err(ReleaseError::Package(format!(
                    "`{path}` must be a relative path that stays inside its root"
                )));
            }
        }
        Ok(Self { from, to })
    }

    /// The source path, relative to the repository.
    #[must_use]
    pub fn from(&self) -> &str {
        &self.from
    }

    /// The path inside the archive's top-level directory.
    #[must_use]
    pub fn to(&self) -> &str {
        &self.to
    }
}

/// How the release archive of a target is built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    name: String,
    binaries: Vec<String>,
    extra: Vec<Extra>,
    static_check: StaticCheck,
}

/// Which targets must have statically linked binaries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StaticCheck {
    /// Every target.
    All,
    /// No target.
    None,
    /// The targets matching one of these globs (`*` and `?`, on the whole target triple).
    Targets(Vec<Glob>),
}

impl StaticCheck {
    /// Target patterns; no pattern checks no target.
    #[must_use]
    pub fn targets<I, S>(patterns: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        Self::Targets(
            patterns
                .into_iter()
                .map(|p| Glob::new(p.as_ref()))
                .collect(),
        )
    }

    /// Whether the check applies to `target`.
    #[must_use]
    pub fn applies_to(&self, target: &str) -> bool {
        match self {
            Self::All => true,
            Self::None => false,
            Self::Targets(globs) => globs.iter().any(|glob| glob.matches(target)),
        }
    }
}

impl From<bool> for StaticCheck {
    fn from(on: bool) -> Self {
        if on { Self::All } else { Self::None }
    }
}

impl Package {
    /// A package named `name` (the archive stem) with these binaries and extra paths.
    ///
    /// # Errors
    ///
    /// Returns [`ReleaseError::Package`] when the name is not letters, digits, `.`, `_` or `-`,
    /// no binary is declared, a binary path is unusable or has no file name, or two entries land
    /// on the same path in the archive.
    pub fn new(
        name: impl Into<String>,
        binaries: Vec<String>,
        extra: Vec<Extra>,
    ) -> Result<Self, ReleaseError> {
        let name = name.into();
        if !is_component(&name) {
            return Err(ReleaseError::Package(format!(
                "`name` '{name}' must be letters, digits, '.', '_' or '-'"
            )));
        }
        if binaries.is_empty() {
            return Err(ReleaseError::Package(
                "`binaries` must name at least one binary".to_owned(),
            ));
        }
        let mut seen: Vec<String> = Vec::new();
        let mut claim = |path: String| {
            if seen.contains(&path) {
                return Err(ReleaseError::Package(format!(
                    "`{path}` is in the archive twice"
                )));
            }
            seen.push(path);
            Ok(())
        };
        for binary in &binaries {
            if !inside_repository(binary) || file_name(binary).is_none() {
                return Err(ReleaseError::Package(format!(
                    "binary `{binary}` must be a relative path to a file inside the repository"
                )));
            }
            claim(file_name(binary).unwrap_or_default().to_owned())?;
        }
        for extra in &extra {
            claim(extra.to.trim_matches('/').to_owned())?;
        }
        Ok(Self {
            name,
            binaries,
            extra,
            static_check: StaticCheck::All,
        })
    }

    /// This package with the static-link check turned on, off or limited to some targets.
    #[must_use]
    pub fn with_static_check(self, static_check: impl Into<StaticCheck>) -> Self {
        Self {
            static_check: static_check.into(),
            ..self
        }
    }

    /// The archive stem.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The binary paths, as declared (they may use `{target}`).
    #[must_use]
    pub fn binaries(&self) -> &[String] {
        &self.binaries
    }

    /// The extra paths, as declared.
    #[must_use]
    pub fn extra(&self) -> &[Extra] {
        &self.extra
    }

    /// Whether each binary must be statically linked for `target` (on for every target by default).
    #[must_use]
    pub fn static_check(&self, target: &str) -> bool {
        self.static_check.applies_to(target)
    }

    /// The declared static-link rule.
    #[must_use]
    pub const fn static_rule(&self) -> &StaticCheck {
        &self.static_check
    }

    /// `<name>-<tag>-<target>`: the top-level directory of the archive, and its stem.
    #[must_use]
    pub fn stem(&self, tag: &str, target: &str) -> String {
        format!("{}-{tag}-{target}", self.name)
    }
}

/// The last component of a binary path: the name it has in the archive.
#[must_use]
pub fn file_name(path: &str) -> Option<&str> {
    path.rsplit('/')
        .next()
        .filter(|name| !name.is_empty() && *name != ".")
}

/// `path` with `{target}` replaced by `target`.
#[must_use]
pub fn resolve(path: &str, target: &str) -> String {
    path.replace(TARGET_PLACEHOLDER, target)
}

/// Whether `value` is a safe file name part: letters, digits, `.`, `_` and `-`.
#[must_use]
pub fn is_component(value: &str) -> bool {
    !value.is_empty()
        && value != "."
        && value != ".."
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn package(binaries: &[&str], extra: Vec<Extra>) -> Result<Package, ReleaseError> {
        Package::new(
            "app",
            binaries.iter().map(|b| (*b).to_owned()).collect(),
            extra,
        )
    }

    #[test]
    fn a_package_needs_a_binary_and_a_safe_name() {
        assert!(package(&["target/{target}/app"], vec![]).is_ok());
        assert!(package(&[], vec![]).is_err());
        assert!(Package::new("a/b", vec!["x".into()], vec![]).is_err());
        assert!(Package::new("", vec!["x".into()], vec![]).is_err());
    }

    #[test]
    fn paths_must_stay_inside_the_repository() {
        assert!(package(&["/bin/app"], vec![]).is_err());
        assert!(package(&["../app"], vec![]).is_err());
        assert!(package(&["dir/"], vec![]).is_err());
        assert!(Extra::new("../x", "x").is_err());
        assert!(Extra::new("x", "/x").is_err());
    }

    #[test]
    fn two_entries_cannot_share_an_archive_path() {
        assert!(package(&["a/app", "b/app"], vec![]).is_err());
        let share = Extra::new("a/share", "share").unwrap();
        assert!(package(&["app"], vec![share.clone(), share]).is_err());
        assert!(package(&["share"], vec![Extra::new("s", "share").unwrap()]).is_err());
    }

    #[test]
    fn the_target_replaces_its_placeholder() {
        assert_eq!(resolve("t/{target}/app", "x86"), "t/x86/app");
        assert_eq!(
            package(&["app"], vec![]).unwrap().stem("v1.0.0", "x86"),
            "app-v1.0.0-x86"
        );
    }

    #[test]
    fn the_static_check_is_on_unless_turned_off() {
        let package = package(&["app"], vec![]).unwrap();
        assert!(package.static_check("any"));
        assert!(!package.with_static_check(false).static_check("any"));
    }

    #[test]
    fn the_static_check_can_be_limited_to_target_patterns() {
        let package = package(&["app"], vec![])
            .unwrap()
            .with_static_check(StaticCheck::targets(["*-linux-musl", "wasm32-*"]));
        assert!(package.static_check("x86_64-unknown-linux-musl"));
        assert!(package.static_check("wasm32-wasip1"));
        assert!(!package.static_check("aarch64-apple-darwin"));
        assert!(!package.static_check("x86_64-unknown-linux-musl-x"));
    }
}
