use std::collections::HashMap;

use tools_core::adapters::download::{Download, sha256_hex};
use tools_core::config::load_from_str;

use super::*;

struct Fake(HashMap<String, Vec<u8>>);

impl Download for Fake {
    fn get(&self, url: &str) -> Result<Vec<u8>, String> {
        self.0.get(url).cloned().ok_or_else(|| format!("404 {url}"))
    }
}

const TOOLS: &str = r#"
[github.repository]
owner = "o"
name = "n"

[release.version]
source = "builtin:cargo"

[[release.arch.packages]]
file = "arch/app/PKGBUILD"
[release.arch.packages.sums]
sha256sums = { url = "https://h/{repo}/archive/{tag}/app-{version}.tar.gz" }

[[release.arch.packages]]
file = "arch/app-bin/PKGBUILD"
[release.arch.packages.sums]
sha256sums = { url = "https://h/{repo}/archive/{tag}/app-{version}.tar.gz" }
sha256sums_x86_64 = { checksum_url = "https://h/{repo}/dl/{tag}/app-x86_64.sha256" }

[[release.arch.packages]]
file = "arch/app-git/PKGBUILD"
kind = "git"
"#;

fn pkgbuild(extra: &str) -> String {
    format!("pkgname=app\npkgver=1.0.0\npkgrel=4\n{extra}sha256sums=('SKIP')\n")
}

struct Fixture {
    dir: std::path::PathBuf,
    release: Release,
}

fn fixture(name: &str) -> Fixture {
    let dir = std::env::temp_dir().join(format!("tools-arch-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (path, text) in [
        ("app", pkgbuild("")),
        ("app-bin", pkgbuild("sha256sums_x86_64=('SKIP')\n")),
        (
            "app-git",
            "pkgname=app-git\npkgver=r1\npkgrel=1\n".to_owned(),
        ),
    ] {
        std::fs::create_dir_all(dir.join("arch").join(path)).unwrap();
        std::fs::write(dir.join("arch").join(path).join("PKGBUILD"), text).unwrap();
    }
    let release = load_from_str(TOOLS).unwrap().release().unwrap().unwrap();
    Fixture { dir, release }
}

fn read(fixture: &Fixture, path: &str) -> String {
    std::fs::read_to_string(fixture.dir.join(path)).unwrap()
}

fn fake(ok: bool) -> (Fake, String, String) {
    let tarball = b"tarball".to_vec();
    let digest = "d".repeat(64);
    let mut map = HashMap::new();
    map.insert(
        "https://h/o/r/archive/v1.2.3/app-1.2.3.tar.gz".to_owned(),
        tarball.clone(),
    );
    let published = if ok {
        format!("{digest}  app.tar.gz\n")
    } else {
        "<html>".to_owned()
    };
    map.insert(
        "https://h/o/r/dl/v1.2.3/app-x86_64.sha256".to_owned(),
        published.into_bytes(),
    );
    (Fake(map), sha256_hex(&tarball), digest)
}

fn run(f: &Fixture, version: &str, dry: bool, d: &Fake) -> Result<Exit, Exit> {
    let reporter = Reporter::new(false, None);
    update(
        &f.release,
        f.release.arch().unwrap(),
        &f.dir,
        version,
        "o/r",
        dry,
        d,
        &reporter,
    )
}

#[test]
fn update_rewrites_release_packages_and_leaves_git_alone() {
    let f = fixture("ok");
    let (d, source, bin) = fake(true);
    let exit = run(&f, "1.2.3", false, &d).unwrap();
    assert_eq!(exit.code, 0);
    assert_eq!(
        read(&f, "arch/app/PKGBUILD"),
        format!("pkgname=app\npkgver=1.2.3\npkgrel=1\nsha256sums=('{source}')\n")
    );
    assert_eq!(
        read(&f, "arch/app-bin/PKGBUILD"),
        format!(
            "pkgname=app\npkgver=1.2.3\npkgrel=1\nsha256sums_x86_64=('{bin}')\nsha256sums=('{source}')\n"
        )
    );
    assert_eq!(
        read(&f, "arch/app-git/PKGBUILD"),
        "pkgname=app-git\npkgver=r1\npkgrel=1\n"
    );
}

#[test]
fn dry_run_writes_nothing() {
    let f = fixture("dry");
    let (d, ..) = fake(true);
    let before = read(&f, "arch/app/PKGBUILD");
    assert_eq!(run(&f, "1.2.3", true, &d).unwrap().code, 0);
    assert_eq!(read(&f, "arch/app/PKGBUILD"), before);
}

#[test]
fn a_release_candidate_is_refused() {
    let f = fixture("rc");
    let (d, ..) = fake(true);
    for version in ["1.2.3-rc.1", "1.2", "v1.2.3"] {
        assert_eq!(
            run(&f, version, false, &d).unwrap_err().code,
            1,
            "{version}"
        );
    }
    assert!(read(&f, "arch/app/PKGBUILD").contains("pkgver=1.0.0"));
}

#[test]
fn a_bad_digest_or_failed_fetch_writes_nothing() {
    let f = fixture("bad");
    let (d, ..) = fake(false);
    let error = run(&f, "1.2.3", false, &d).unwrap_err();
    assert_eq!(error.code, 1);
    assert!(error.text.contains("not a sha256 digest"));
    assert!(read(&f, "arch/app/PKGBUILD").contains("pkgver=1.0.0"));
    assert!(read(&f, "arch/app-bin/PKGBUILD").contains("pkgver=1.0.0"));
    let error = run(&f, "1.2.4", false, &d).unwrap_err();
    assert_eq!(error.code, 1);
    assert!(error.text.contains("404"));
}

#[test]
fn a_pkgbuild_missing_a_line_is_refused_before_any_write() {
    let f = fixture("missing");
    std::fs::write(
        f.dir.join("arch/app-bin/PKGBUILD"),
        "pkgname=app\npkgver=1.0.0\n",
    )
    .unwrap();
    let (d, ..) = fake(true);
    let error = run(&f, "1.2.3", false, &d).unwrap_err();
    assert_eq!(error.code, 1);
    assert!(error.text.contains("no `pkgrel=`"));
    assert!(read(&f, "arch/app/PKGBUILD").contains("pkgver=1.0.0"));
}

#[test]
fn check_reports_drift_and_missing_lines() {
    let f = fixture("check");
    let reporter = Reporter::new(false, None);
    let arch = f.release.arch().unwrap();
    assert_eq!(check(arch, &f.dir, None, &reporter).unwrap().code, 0);
    let error = check(arch, &f.dir, Some("2.0.0"), &reporter).unwrap_err();
    assert_eq!(error.code, 1);
    assert!(
        error
            .text
            .contains("pkgver is 1.0.0 but the release version is 2.0.0")
    );
    std::fs::write(f.dir.join("arch/app/PKGBUILD"), "pkgname=app\n").unwrap();
    assert_eq!(check(arch, &f.dir, None, &reporter).unwrap_err().code, 1);
}

#[test]
fn check_rejects_bash_syntax_errors() {
    let f = fixture("syntax");
    std::fs::write(f.dir.join("arch/app/PKGBUILD"), pkgbuild("if then\n")).unwrap();
    let reporter = Reporter::new(false, None);
    let error = check(f.release.arch().unwrap(), &f.dir, None, &reporter).unwrap_err();
    assert!(error.text.contains("bash -n failed"));
}

#[test]
fn lint_reads_the_declared_file_not_the_directorys_pkgbuild() {
    if !on_path("makepkg") {
        return;
    }
    let f = fixture("lint");
    let dir = f.dir.join("arch/app");
    // `PKGBUILD` is valid; `PKGBUILD-bin` has no pkgname, which makepkg rejects.
    std::fs::write(dir.join("PKGBUILD-bin"), "pkgver=1.0.0\npkgrel=1\n").unwrap();
    assert!(lint(&dir.join("PKGBUILD"), true).is_ok());
    let error = lint(&dir.join("PKGBUILD-bin"), true).unwrap_err();
    assert!(error.contains("makepkg --printsrcinfo failed"), "{error}");
}

const NO_SUMS: &str = r#"
[github.repository]
owner = "o"
name = "n"

[release.version]
source = "builtin:cargo"

[[release.arch.packages]]
file = "arch/app/PKGBUILD"
"#;

fn without_sums(name: &str, text: &str) -> Fixture {
    let f = fixture(name);
    std::fs::write(f.dir.join("arch/app/PKGBUILD"), text).unwrap();
    let release = load_from_str(NO_SUMS).unwrap().release().unwrap().unwrap();
    Fixture { release, ..f }
}

const STALE: &str = "pkgname=app\npkgver=1.0.0\npkgrel=4\nsource=(\"a-$pkgver.tar.gz\")\nsha256sums=('aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa')\n";

#[test]
fn update_refuses_a_digest_array_no_sums_entry_covers() {
    let f = without_sums("nosums", STALE);
    let (d, ..) = fake(true);
    let error = run(&f, "1.2.3", false, &d).unwrap_err();
    assert_eq!(error.code, 1);
    assert!(
        error.text.contains("`sha256sums` holds digests"),
        "{}",
        error.text
    );
    assert_eq!(read(&f, "arch/app/PKGBUILD"), STALE);
}

#[test]
fn update_accepts_an_uncovered_skip_only_array() {
    let f = without_sums("skip", &pkgbuild(""));
    let (d, ..) = fake(true);
    assert_eq!(run(&f, "1.2.3", false, &d).unwrap().code, 0);
    assert!(read(&f, "arch/app/PKGBUILD").contains("pkgver=1.2.3"));
}

#[test]
fn check_flags_a_digest_array_no_sums_entry_covers() {
    let f = without_sums("checknosums", STALE);
    let reporter = Reporter::new(false, None);
    let error = check(f.release.arch().unwrap(), &f.dir, None, &reporter).unwrap_err();
    assert_eq!(error.code, 1);
    assert!(
        error.text.contains("no `sums` entry covers it"),
        "{}",
        error.text
    );
}

#[test]
fn check_manifest_compares_with_the_manifest_version_and_skips_a_candidate() {
    let f = fixture("manifest");
    let reporter = Reporter::new(false, None);
    let arch = f.release.arch().unwrap();
    let manifest = |version: &str| {
        std::fs::write(
            f.dir.join("Cargo.toml"),
            format!("[package]\nname = \"app\"\nversion = \"{version}\"\n"),
        )
        .unwrap();
    };
    manifest("2.0.0");
    let (version, notes) = manifest_version(&f.release, &f.dir, &reporter).unwrap();
    assert_eq!((version.as_deref(), notes.len()), (Some("2.0.0"), 0));
    let error = check_with(arch, &f.dir, version.as_deref(), &notes, &reporter).unwrap_err();
    assert_eq!(error.code, 1);
    assert!(
        error
            .text
            .contains("pkgver is 1.0.0 but the release version is 2.0.0"),
        "{}",
        error.text
    );
    manifest("1.0.0");
    let (version, notes) = manifest_version(&f.release, &f.dir, &reporter).unwrap();
    assert_eq!(
        check_with(arch, &f.dir, version.as_deref(), &notes, &reporter)
            .unwrap()
            .code,
        0
    );
    manifest("2.0.0-rc.1");
    let (version, notes) = manifest_version(&f.release, &f.dir, &reporter).unwrap();
    assert_eq!(version, None);
    assert!(notes[0].contains("release candidate"), "{notes:?}");
    assert_eq!(
        check_with(arch, &f.dir, version.as_deref(), &notes, &reporter)
            .unwrap()
            .code,
        0,
        "a candidate is not compared"
    );
    manifest("2.0.0-beta.1");
    assert_eq!(
        manifest_version(&f.release, &f.dir, &reporter)
            .unwrap_err()
            .code,
        1
    );
}

#[test]
fn manifest_is_a_check_flag_that_excludes_a_version() {
    let parse = |words: &[&str]| {
        cli::command().try_get_matches_from(std::iter::once("arch").chain(words.iter().copied()))
    };
    let matches = parse(&["check", "--manifest"]).unwrap();
    let check = matches.subcommand_matches("check").unwrap();
    assert!(check.get_flag("manifest"));
    assert_eq!(check.get_one::<String>("version"), None);
    assert!(parse(&["check", "--manifest", "1.2.3"]).is_err());
    assert!(parse(&["update", "--manifest", "1.2.3"]).is_err());
}
