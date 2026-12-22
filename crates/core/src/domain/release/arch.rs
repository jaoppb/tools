//! The Arch packages of a release, declared under `[[release.arch.packages]]`: which PKGBUILDs
//! follow the release version and where their checksums come from.
//!
//! [`Package::rewrite`] points one PKGBUILD at a version: only `pkgver`, `pkgrel` and the
//! declared checksum arrays change, every other byte stays. [`Package::problems`] is the offline
//! check of one PKGBUILD's text. Fetching the checksums is the caller's job; this layer imports
//! only `std`.

use super::{ReleaseError, inside_repository};

/// What a package follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A package built from a release: its `pkgver` and checksums follow the release.
    Release,
    /// A `-git` package that follows the branch: checked, never updated.
    Git,
}

/// Where the digest of one checksum array comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// Download this URL and hash it.
    Url(String),
    /// Read the digest from this published `.sha256` file.
    Checksum(String),
}

/// One checksum array of a PKGBUILD (`sha256sums`, `sha256sums_x86_64`, ...) and its source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sum {
    array: String,
    source: Source,
}

impl Sum {
    /// The array `array` filled from `source`, whose URL may use `{version}`, `{tag}` and
    /// `{repo}`.
    ///
    /// # Errors
    ///
    /// Returns [`ReleaseError::Arch`] when `array` is not `sha256sums` or `sha256sums_<arch>`, or
    /// the URL is blank or uses another placeholder.
    pub fn new(array: impl Into<String>, source: Source) -> Result<Self, ReleaseError> {
        let array = array.into();
        let valid = array == "sha256sums"
            || array.strip_prefix("sha256sums_").is_some_and(|arch| {
                !arch.is_empty() && arch.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            });
        if !valid {
            return Err(ReleaseError::Arch(format!(
                "`{array}` is not a checksum array: use sha256sums or sha256sums_<arch>"
            )));
        }
        let (Source::Url(url) | Source::Checksum(url)) = &source;
        if url.trim().is_empty() {
            return Err(ReleaseError::Arch(format!("`{array}` has a blank URL")));
        }
        expand(url, "0.0.0", "v0.0.0", "o/r")
            .map_err(|name| ReleaseError::Arch(format!("`{array}` uses the unknown placeholder {{{name}}}; use {{version}}, {{tag}} or {{repo}}")))?;
        Ok(Self { array, source })
    }

    /// The array name.
    #[must_use]
    pub fn array(&self) -> &str {
        &self.array
    }

    /// Where the digest comes from, with its URL as declared.
    #[must_use]
    pub const fn source(&self) -> &Source {
        &self.source
    }

    /// The URL of the source for this release.
    #[must_use]
    pub fn url(&self, version: &str, tag: &str, repo: &str) -> String {
        let (Source::Url(url) | Source::Checksum(url)) = &self.source;
        expand(url, version, tag, repo).unwrap_or_else(|_| url.clone())
    }
}

/// `template` with `{version}`, `{tag}` and `{repo}` filled in; the name of an unknown
/// placeholder otherwise.
fn expand(template: &str, version: &str, tag: &str, repo: &str) -> Result<String, String> {
    let mut out = String::new();
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let Some(end) = after.find('}') else {
            out.push_str(&rest[start..]);
            return Ok(out);
        };
        match &after[..end] {
            "version" => out.push_str(version),
            "tag" => out.push_str(tag),
            "repo" => out.push_str(repo),
            other => return Err(other.to_owned()),
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

/// One PKGBUILD that follows the release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    file: String,
    kind: Kind,
    sums: Vec<Sum>,
    aur: Option<String>,
    files: Vec<String>,
}

impl Package {
    /// The PKGBUILD `file` (relative to `tools.toml`) of this kind with these checksum arrays.
    ///
    /// # Errors
    ///
    /// Returns [`ReleaseError::File`] when the path leaves the repository, and
    /// [`ReleaseError::Arch`] for a `-git` package with checksum sources or an array declared
    /// twice.
    pub fn new(file: impl Into<String>, kind: Kind, sums: Vec<Sum>) -> Result<Self, ReleaseError> {
        let file = file.into();
        if !inside_repository(&file) {
            return Err(ReleaseError::File(file));
        }
        if kind == Kind::Git && !sums.is_empty() {
            return Err(ReleaseError::Arch(format!(
                "{file} is kind = \"git\", which has nothing to checksum: drop its sums"
            )));
        }
        for (index, sum) in sums.iter().enumerate() {
            if sums[..index].iter().any(|other| other.array == sum.array) {
                return Err(ReleaseError::Arch(format!(
                    "{file} declares `{}` twice",
                    sum.array
                )));
            }
        }
        Ok(Self {
            file,
            kind,
            sums,
            aur: None,
            files: Vec::new(),
        })
    }

    /// This package published to the AUR repository `name`, with `files` (relative to the
    /// PKGBUILD's directory) copied next to the PKGBUILD.
    ///
    /// # Errors
    ///
    /// Returns [`ReleaseError::Arch`] when `name` is not a valid AUR package name, or a file
    /// leaves the PKGBUILD's directory or is repeated; `files` without a name is refused too.
    pub fn with_aur(
        mut self,
        name: Option<String>,
        files: Vec<String>,
    ) -> Result<Self, ReleaseError> {
        let Some(name) = name else {
            if files.is_empty() {
                return Ok(self);
            }
            return Err(ReleaseError::Arch(format!(
                "{} lists `files` without an `aur` name",
                self.file
            )));
        };
        let valid = !name.is_empty()
            && !name.starts_with(['-', '.'])
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '+' | '@'));
        if !valid {
            return Err(ReleaseError::Arch(format!(
                "{}: `{name}` is not an AUR package name",
                self.file
            )));
        }
        for (index, file) in files.iter().enumerate() {
            if !inside_repository(file) || files[..index].contains(file) {
                return Err(ReleaseError::Arch(format!(
                    "{}: `{file}` is not a distinct path inside the package directory",
                    self.file
                )));
            }
        }
        self.aur = Some(name);
        self.files = files;
        Ok(self)
    }

    /// The AUR package this is published as, when it is.
    #[must_use]
    pub fn aur(&self) -> Option<&str> {
        self.aur.as_deref()
    }

    /// The extra files published with the PKGBUILD, relative to its directory.
    #[must_use]
    pub fn files(&self) -> &[String] {
        &self.files
    }

    /// The PKGBUILD, relative to `tools.toml`.
    #[must_use]
    pub fn file(&self) -> &str {
        &self.file
    }

    /// What the package follows.
    #[must_use]
    pub const fn kind(&self) -> Kind {
        self.kind
    }

    /// The checksum arrays to fill.
    #[must_use]
    pub fn sums(&self) -> &[Sum] {
        &self.sums
    }

    /// `text` pointed at `version`: `pkgver=version`, `pkgrel=1` and each `(array, digest)` of
    /// `digests` written as `array=('digest')`. Every other byte is kept.
    ///
    /// # Errors
    ///
    /// Returns a message naming the assignment when `text` has none, or more than one, of the
    /// lines to rewrite.
    pub fn rewrite(
        &self,
        text: &str,
        version: &str,
        digests: &[(&str, &str)],
    ) -> Result<String, String> {
        let mut changes = vec![
            ("pkgver".to_owned(), version.to_owned()),
            ("pkgrel".to_owned(), "1".to_owned()),
        ];
        changes.extend(
            digests
                .iter()
                .map(|(array, digest)| ((*array).to_owned(), format!("('{digest}')"))),
        );
        let mut out = text.to_owned();
        for (name, value) in &changes {
            out = replace_assignment(&out, name, value)
                .map_err(|problem| format!("{}: {problem}", self.file))?;
        }
        Ok(out)
    }

    /// `text` with `pkgver=version` and `pkgrel=1` and nothing else changed: what a version bump
    /// writes, before there is a release to checksum.
    ///
    /// # Errors
    ///
    /// Returns a message naming the assignment when `text` has none, or more than one, of the
    /// lines to rewrite.
    pub fn retarget(&self, text: &str, version: &str) -> Result<String, String> {
        self.rewrite(text, version, &[])
    }

    /// What is wrong with the PKGBUILD `text`, offline: a missing `pkgver`, `pkgrel` or declared
    /// checksum array, and (for a release package given a `version`) a `pkgver` that differs.
    #[must_use]
    pub fn problems(&self, text: &str, version: Option<&str>) -> Vec<String> {
        let mut found = Vec::new();
        let mut names = vec!["pkgver", "pkgrel"];
        names.extend(self.sums.iter().map(Sum::array));
        for name in names {
            if assignments(text, name).is_empty() {
                found.push(format!("{}: no `{name}=` line", self.file));
            }
        }
        found.extend(self.uncovered(text));
        if let (Kind::Release, Some(version)) = (self.kind, version)
            && let Some(current) = assignments(text, "pkgver").first().map(|(_, v)| v.clone())
            && current.trim_matches(['\'', '"']) != version
        {
            found.push(format!(
                "{}: pkgver is {current} but the release version is {version}",
                self.file
            ));
        }
        found
    }
}

impl Package {
    /// The checksum arrays (`sha256sums`, `sha256sums_<arch>`) of a release package's PKGBUILD
    /// `text` that hold a digest but that no `sums` entry covers: `update` would leave them at the
    /// previous release's value. An array of `SKIP` entries only has nothing to go stale.
    #[must_use]
    pub fn uncovered(&self, text: &str) -> Vec<String> {
        if self.kind != Kind::Release {
            return Vec::new();
        }
        let mut found = Vec::new();
        let mut start = 0;
        for line in text.split_inclusive('\n') {
            let at = start;
            start += line.len();
            let Some((name, _)) = line.split_once('=') else {
                continue;
            };
            let covered = self.sums.iter().any(|sum| sum.array == name);
            if covered || Sum::new(name, Source::Url("x".into())).is_err() {
                continue;
            }
            let rest = &text[at + name.len() + 1..];
            let body = rest
                .strip_prefix('(')
                .map_or("", |r| r.split(')').next().unwrap_or(r));
            let pinned = body
                .split_whitespace()
                .map(|entry| entry.trim_matches(['\'', '"']))
                .any(|entry| !entry.is_empty() && entry != "SKIP");
            if pinned {
                found.push(format!(
                    "{}: `{name}` holds digests but no `sums` entry covers it, so `update` would keep the previous release's: declare `{name}` under `sums`, or set it to 'SKIP'",
                    self.file
                ));
            }
        }
        found
    }
}

/// The `(byte range of the line without its ending, value)` of each line `name=value`.
fn assignments(text: &str, name: &str) -> Vec<(std::ops::Range<usize>, String)> {
    let prefix = format!("{name}=");
    let mut found = Vec::new();
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        let body = line.trim_end_matches(['\n', '\r']);
        if let Some(value) = body.strip_prefix(&prefix) {
            found.push((start..start + body.len(), value.to_owned()));
        }
        start += line.len();
    }
    found
}

fn replace_assignment(text: &str, name: &str, value: &str) -> Result<String, String> {
    let found = assignments(text, name);
    match found.as_slice() {
        [] => Err(format!("no `{name}=` line to rewrite")),
        [(range, _)] => Ok(format!(
            "{}{name}={value}{}",
            &text[..range.start],
            &text[range.end..]
        )),
        _ => Err(format!("more than one `{name}=` line")),
    }
}

/// The digest in a published `.sha256` file: its first word, 64 lowercase hex digits.
///
/// # Errors
///
/// Returns a message when the first word is not such a digest.
pub fn parse_digest(text: &str) -> Result<String, String> {
    let word = text.split_whitespace().next().unwrap_or_default();
    if is_digest(word) {
        Ok(word.to_owned())
    } else {
        Err(format!("`{word}` is not a sha256 digest"))
    }
}

/// Whether `word` is 64 lowercase hex digits.
#[must_use]
pub fn is_digest(word: &str) -> bool {
    word.len() == 64 && word.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'))
}

/// The default AUR commit message.
pub const DEFAULT_MESSAGE: &str = "Update to {version}";

/// The default environment variable holding the AUR SSH private key.
pub const DEFAULT_KEY_ENV: &str = "AUR_SSH_KEY";

/// `[release.arch.aur]`: how packages are published to the AUR.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Aur {
    key_env: String,
    message: String,
}

impl Aur {
    /// Reads the key from the environment variable `key_env` and commits with `message`, which
    /// may use `{version}`, `{tag}` and `{pkg}`.
    ///
    /// # Errors
    ///
    /// Returns [`ReleaseError::Arch`] when `key_env` is not a variable name or the message is
    /// blank or uses another placeholder.
    pub fn new(
        key_env: impl Into<String>,
        message: impl Into<String>,
    ) -> Result<Self, ReleaseError> {
        let key_env = key_env.into();
        let message = message.into();
        if key_env.is_empty()
            || key_env.starts_with(|c: char| c.is_ascii_digit())
            || !key_env
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            return Err(ReleaseError::Arch(format!(
                "`{key_env}` is not an environment variable name"
            )));
        }
        if message.trim().is_empty() {
            return Err(ReleaseError::Arch(
                "the AUR commit message is blank".to_owned(),
            ));
        }
        self_check(&message)?;
        Ok(Self { key_env, message })
    }

    /// The environment variable that holds the private key.
    #[must_use]
    pub fn key_env(&self) -> &str {
        &self.key_env
    }

    /// The commit message for `package` at `version`.
    #[must_use]
    pub fn message(&self, version: &str, tag: &str, package: &str) -> String {
        let mut out = String::new();
        let mut rest = self.message.as_str();
        while let Some(start) = rest.find('{') {
            out.push_str(&rest[..start]);
            let after = &rest[start + 1..];
            let Some(end) = after.find('}') else {
                out.push_str(&rest[start..]);
                return out;
            };
            match &after[..end] {
                "version" => out.push_str(version),
                "tag" => out.push_str(tag),
                "pkg" => out.push_str(package),
                other => {
                    out.push('{');
                    out.push_str(other);
                    out.push('}');
                }
            }
            rest = &after[end + 1..];
        }
        out.push_str(rest);
        out
    }
}

impl Default for Aur {
    fn default() -> Self {
        Self {
            key_env: DEFAULT_KEY_ENV.to_owned(),
            message: DEFAULT_MESSAGE.to_owned(),
        }
    }
}

fn self_check(message: &str) -> Result<(), ReleaseError> {
    let mut rest = message;
    while let Some(start) = rest.find('{') {
        let after = &rest[start + 1..];
        let Some(end) = after.find('}') else { break };
        let name = &after[..end];
        if !matches!(name, "version" | "tag" | "pkg") {
            return Err(ReleaseError::Arch(format!(
                "the AUR commit message uses the unknown placeholder {{{name}}}; use {{version}}, {{tag}} or {{pkg}}"
            )));
        }
        rest = &after[end + 1..];
    }
    Ok(())
}

/// The `[release.arch]` settings: the packages that follow the release.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Arch {
    packages: Vec<Package>,
    aur: Aur,
}

impl Arch {
    /// These packages.
    ///
    /// # Errors
    ///
    /// Returns [`ReleaseError::Arch`] when none is declared or two share a file.
    pub fn new(packages: Vec<Package>) -> Result<Self, ReleaseError> {
        if packages.is_empty() {
            return Err(ReleaseError::Arch(
                "declare at least one [[release.arch.packages]]".to_owned(),
            ));
        }
        for (index, package) in packages.iter().enumerate() {
            if packages[..index].iter().any(|p| p.file == package.file) {
                return Err(ReleaseError::Arch(format!(
                    "{} is declared twice",
                    package.file
                )));
            }
        }
        Ok(Self {
            packages,
            aur: Aur::default(),
        })
    }

    /// These settings with the AUR publishing settings `aur`.
    #[must_use]
    pub fn with_aur(mut self, aur: Aur) -> Self {
        self.aur = aur;
        self
    }

    /// How packages are published to the AUR.
    #[must_use]
    pub const fn aur(&self) -> &Aur {
        &self.aur
    }

    /// The packages, in declaration order.
    #[must_use]
    pub fn packages(&self) -> &[Package] {
        &self.packages
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PKGBUILD: &str = "# Maintainer: x\r\npkgname=demo\npkgver=1.0.0\npkgrel=3\nsource=(\"a-$pkgver.tar.gz\")\nsha256sums=('SKIP')\nsha256sums_x86_64=('SKIP')\nbuild() {\n  pkgver=ignored\n}\n";

    fn url(array: &str) -> Sum {
        Sum::new(
            array,
            Source::Url("https://h/{repo}/{tag}/{version}".into()),
        )
        .unwrap()
    }

    fn package() -> Package {
        Package::new(
            "contrib/arch/demo/PKGBUILD",
            Kind::Release,
            vec![url("sha256sums"), url("sha256sums_x86_64")],
        )
        .unwrap()
    }

    #[test]
    fn rewrite_changes_only_the_declared_lines() {
        let a = "a".repeat(64);
        let b = "b".repeat(64);
        let out = package()
            .rewrite(
                PKGBUILD,
                "1.2.3",
                &[("sha256sums", &a), ("sha256sums_x86_64", &b)],
            )
            .unwrap();
        let want = PKGBUILD
            .replace("pkgver=1.0.0", "pkgver=1.2.3")
            .replace("pkgrel=3", "pkgrel=1")
            .replace("sha256sums=('SKIP')", &format!("sha256sums=('{a}')"))
            .replace(
                "sha256sums_x86_64=('SKIP')",
                &format!("sha256sums_x86_64=('{b}')"),
            );
        assert_eq!(out, want);
    }

    #[test]
    fn retarget_writes_pkgver_and_pkgrel_and_keeps_the_checksums() {
        let out = package().retarget(PKGBUILD, "1.2.3").unwrap();
        assert_eq!(
            out,
            PKGBUILD
                .replace("pkgver=1.0.0", "pkgver=1.2.3")
                .replace("pkgrel=3", "pkgrel=1")
        );
        let missing = PKGBUILD.replace("pkgver=1.0.0\n", "");
        assert!(
            package()
                .retarget(&missing, "1.2.3")
                .unwrap_err()
                .contains("no `pkgver=`")
        );
    }

    #[test]
    fn rewrite_refuses_a_missing_or_repeated_line() {
        let missing = PKGBUILD.replace("pkgrel=3\n", "");
        assert!(
            package()
                .rewrite(&missing, "1.2.3", &[])
                .unwrap_err()
                .contains("no `pkgrel=`")
        );
        let twice = format!("{PKGBUILD}pkgver=2\n");
        assert!(
            package()
                .rewrite(&twice, "1.2.3", &[])
                .unwrap_err()
                .contains("more than one")
        );
        let digest = "c".repeat(64);
        assert!(
            package()
                .rewrite(PKGBUILD, "1.2.3", &[("sha256sums_aarch64", &digest)])
                .is_err()
        );
    }

    #[test]
    fn problems_flag_drift_and_missing_lines() {
        assert!(package().problems(PKGBUILD, None).is_empty());
        assert_eq!(
            package().problems(PKGBUILD, Some("1.0.0")),
            Vec::<String>::new()
        );
        assert!(package().problems(PKGBUILD, Some("2.0.0"))[0].contains("pkgver is 1.0.0"));
        let bare = "pkgname=x\n";
        assert_eq!(package().problems(bare, None).len(), 4);
        let git = Package::new("g/PKGBUILD", Kind::Git, vec![]).unwrap();
        assert!(git.problems(PKGBUILD, Some("9.9.9")).is_empty());
    }

    #[test]
    fn declarations_are_validated() {
        assert!(Sum::new("md5sums", Source::Url("x".into())).is_err());
        assert!(Sum::new("sha256sums", Source::Url(" ".into())).is_err());
        let error = Sum::new("sha256sums", Source::Url("{nope}".into())).unwrap_err();
        assert!(error.to_string().contains("{nope}"));
        assert!(Package::new("../PKGBUILD", Kind::Release, vec![]).is_err());
        assert!(Package::new("g/PKGBUILD", Kind::Git, vec![url("sha256sums")]).is_err());
        assert!(
            Package::new(
                "p",
                Kind::Release,
                vec![url("sha256sums"), url("sha256sums")]
            )
            .is_err()
        );
        assert!(Arch::new(vec![]).is_err());
        assert!(Arch::new(vec![package(), package()]).is_err());
    }

    #[test]
    fn aur_names_files_and_messages_are_validated() {
        let package = |name: Option<&str>, files: &[&str]| {
            package().with_aur(
                name.map(str::to_owned),
                files.iter().map(|f| (*f).to_owned()).collect(),
            )
        };
        let ok = package(Some("demo-bin"), &["demo.install", "patches/a.patch"]).unwrap();
        assert_eq!(ok.aur(), Some("demo-bin"));
        assert_eq!(ok.files(), ["demo.install", "patches/a.patch"]);
        assert_eq!(package(None, &[]).unwrap().aur(), None);
        assert!(package(None, &["x"]).is_err(), "files need a name");
        for bad in ["", "-x", "a b", "a/b"] {
            assert!(package(Some(bad), &[]).is_err(), "{bad}");
        }
        assert!(package(Some("d"), &["../x"]).is_err());
        assert!(package(Some("d"), &["/x"]).is_err());
        assert!(package(Some("d"), &["x", "x"]).is_err());
    }

    #[test]
    fn the_aur_settings_default_and_fill_the_message() {
        let aur = Aur::default();
        assert_eq!(aur.key_env(), "AUR_SSH_KEY");
        assert_eq!(aur.message("1.2.3", "v1.2.3", "demo"), "Update to 1.2.3");
        let custom = Aur::new("MY_KEY", "{pkg} {tag}").unwrap();
        assert_eq!(custom.message("1.2.3", "v1.2.3", "demo"), "demo v1.2.3");
        assert!(Aur::new("", "m").is_err());
        assert!(Aur::new("1A", "m").is_err());
        assert!(Aur::new("A-B", "m").is_err());
        assert!(Aur::new("K", " ").is_err());
        assert!(Aur::new("K", "{nope}").is_err());
    }

    #[test]
    fn urls_and_digests() {
        assert_eq!(
            url("sha256sums").url("1.2.3", "v1.2.3", "o/r"),
            "https://h/o/r/v1.2.3/1.2.3"
        );
        let digest = "0123456789abcdef".repeat(4);
        assert_eq!(
            parse_digest(&format!("{digest}  file.tar.gz\n")),
            Ok(digest)
        );
        assert!(parse_digest("<html>").is_err());
        assert!(parse_digest(&"A".repeat(64)).is_err());
    }
}
