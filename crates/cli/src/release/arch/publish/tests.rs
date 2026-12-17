use std::cell::RefCell;
use std::path::Path;

use tools_core::config::load_from_str;

use super::*;

const KEY: &str = "-----BEGIN OPENSSH PRIVATE KEY-----\nsupersecretkeymaterial123\n-----END OPENSSH PRIVATE KEY-----\n";

const TOOLS: &str = r#"
[github.repository]
owner = "o"
name = "n"

[release.version]
source = "builtin:cargo"

[[release.arch.packages]]
file = "arch/app/PKGBUILD"
aur = "app"
files = ["app.install"]

[[release.arch.packages]]
file = "arch/app-bin/PKGBUILD"
aur = "app-bin"

[[release.arch.packages]]
file = "arch/app-git/PKGBUILD"
kind = "git"
aur = "app-git"

[[release.arch.packages]]
file = "arch/local/PKGBUILD"
"#;

const SHARED: &str = r#"
[github.repository]
owner = "o"
name = "n"

[release.version]
source = "builtin:cargo"

[[release.arch.packages]]
file = "arch/shared/PKGBUILD"
aur = "shared"

[[release.arch.packages]]
file = "arch/shared/PKGBUILD-bin"
aur = "shared-bin"
"#;

#[derive(Default)]
struct Fake {
    calls: RefCell<Vec<String>>,
    envs: RefCell<Vec<(String, String)>>,
    unchanged: bool,
    push_fails_for: Option<&'static str>,
    no_makepkg: bool,
    clone_fails: bool,
    /// The `.SRCINFO` found in each clone when it was staged, by package.
    staged: RefCell<Vec<(String, String)>>,
}

impl Runner for Fake {
    fn run(
        &self,
        program: &str,
        args: &[&str],
        dir: Option<&Path>,
        env: &[(String, String)],
    ) -> Result<String, String> {
        self.calls
            .borrow_mut()
            .push(format!("{program} {}", args.join(" ")));
        self.envs.borrow_mut().extend(env.iter().cloned());
        let dir_name = dir
            .and_then(|d| d.file_name())
            .map(|n| n.to_string_lossy().into_owned());
        match (program, args.first().copied()) {
            ("makepkg", _) if self.no_makepkg => Err("makepkg: command not found".into()),
            ("makepkg", _) => {
                // Like makepkg: the file named by `-p`, else `./PKGBUILD`, in the working directory.
                let file = args
                    .iter()
                    .position(|a| *a == "-p")
                    .and_then(|i| args.get(i + 1))
                    .copied()
                    .unwrap_or("PKGBUILD");
                let text = std::fs::read_to_string(dir.unwrap().join(file)).unwrap();
                let base = text
                    .lines()
                    .find_map(|l| l.strip_prefix("pkgbase="))
                    .unwrap_or("demo");
                Ok(format!("pkgbase = {base}\n"))
            }
            ("git", Some("add")) => {
                let dir = dir.unwrap();
                if let Ok(srcinfo) = std::fs::read_to_string(dir.join(".SRCINFO")) {
                    let name = dir.file_name().unwrap().to_string_lossy().into_owned();
                    self.staged.borrow_mut().push((name, srcinfo));
                }
                Ok(String::new())
            }
            ("git", Some("clone")) if self.clone_fails => Err(format!("clone failed with {KEY}")),
            ("git", Some("clone")) => {
                std::fs::create_dir_all(args.last().unwrap()).unwrap();
                Ok(String::new())
            }
            ("git", Some("status")) => Ok(if self.unchanged { "" } else { "M PKGBUILD\n" }.into()),
            ("git", Some("diff")) => Ok("+pkgver=1.2.3\n".into()),
            ("git", Some("config")) if args.len() == 2 => Ok("me@x\n".into()),
            ("git", Some("push"))
                if self.push_fails_for.is_some() && dir_name.as_deref() == self.push_fails_for =>
            {
                Err(format!("rejected, key was {KEY}"))
            }
            _ => Ok(String::new()),
        }
    }
}

struct Fixture {
    dir: std::path::PathBuf,
    release: Release,
}

fn fixture(name: &str) -> Fixture {
    let dir = std::env::temp_dir().join(format!("tools-publish-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for pkg in ["app", "app-bin", "app-git", "local", "shared"] {
        std::fs::create_dir_all(dir.join("arch").join(pkg)).unwrap();
        std::fs::write(
            dir.join("arch").join(pkg).join("PKGBUILD"),
            "pkgname=x\npkgver=1.2.3\npkgrel=1\n",
        )
        .unwrap();
    }
    std::fs::write(
        dir.join("arch/shared/PKGBUILD"),
        "pkgbase=shared\npkgname=shared\npkgver=1.2.3\npkgrel=1\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("arch/shared/PKGBUILD-bin"),
        "pkgbase=shared-bin\npkgname=shared-bin\npkgver=1.2.3\npkgrel=1\n",
    )
    .unwrap();
    std::fs::write(dir.join("arch/app/app.install"), "post_install() {}\n").unwrap();
    let release = load_from_str(TOOLS).unwrap().release().unwrap().unwrap();
    Fixture { dir, release }
}

fn run(
    f: &Fixture,
    version: &str,
    dry: bool,
    key: Option<&str>,
    fake: &Fake,
) -> Result<Exit, Exit> {
    publish(
        &f.release,
        f.release.arch().unwrap(),
        &f.dir,
        version,
        dry,
        key,
        fake,
        &Reporter::new(false, None),
    )
}

fn pushes(fake: &Fake) -> usize {
    fake.calls
        .borrow()
        .iter()
        .filter(|c| c.starts_with("git push"))
        .count()
}

#[test]
fn a_real_run_commits_and_pushes_each_aur_package_and_skips_the_rest() {
    let f = fixture("real");
    let fake = Fake::default();
    let exit = run(&f, "1.2.3", false, None, &fake).unwrap();
    assert_eq!(exit.code, 0);
    let calls = fake.calls.borrow().join("\n");
    assert!(calls.contains("ssh://aur@aur.archlinux.org/app.git"));
    assert!(calls.contains("ssh://aur@aur.archlinux.org/app-bin.git"));
    assert!(
        !calls.contains("app-git"),
        "a -git package is never published"
    );
    assert!(
        !calls.contains("local"),
        "a package without `aur` is not published"
    );
    assert!(calls.contains("git commit --quiet -m Update to 1.2.3"));
    assert!(calls.contains("git push --quiet origin HEAD:master"));
    assert!(!calls.contains("--force") && !calls.contains("--amend"));
    assert_eq!(pushes(&fake), 2);
    assert!(exit.text.contains("app-git follows the branch"));
    assert!(exit.text.contains("app: published 1.2.3"));
}

#[test]
fn files_and_srcinfo_are_staged_into_the_clone() {
    let f = fixture("stage");
    let fake = Fake::default();
    run(&f, "1.2.3", true, None, &fake).unwrap();
    // The clone lives in a scratch directory removed after the run; check what was asked of git.
    let calls = fake.calls.borrow().join("\n");
    assert!(calls.contains("git add --all"));
    assert!(calls.contains("makepkg --printsrcinfo"));
}

#[test]
fn two_packages_in_one_directory_each_get_their_own_srcinfo() {
    let mut f = fixture("shared");
    f.release = load_from_str(SHARED).unwrap().release().unwrap().unwrap();
    let fake = Fake::default();
    run(&f, "1.2.3", true, None, &fake).unwrap();
    let staged = fake.staged.borrow();
    let srcinfo = |name: &str| {
        staged
            .iter()
            .find(|(n, _)| n == name)
            .unwrap_or_else(|| panic!("{name} was not staged"))
            .1
            .clone()
    };
    assert_eq!(srcinfo("shared"), "pkgbase = shared\n");
    assert_eq!(srcinfo("shared-bin"), "pkgbase = shared-bin\n");
    let calls = fake.calls.borrow().join("\n");
    assert!(calls.contains("makepkg --printsrcinfo -p PKGBUILD-bin"));
}

#[test]
fn a_dry_run_clones_over_https_without_a_key_and_never_pushes() {
    let f = fixture("dry");
    let fake = Fake::default();
    let exit = run(&f, "1.2.3", true, Some(KEY), &fake).unwrap();
    let calls = fake.calls.borrow().join("\n");
    assert!(calls.contains("https://aur.archlinux.org/app.git"));
    assert!(!calls.contains("ssh://"));
    assert!(!calls.contains("git push") && !calls.contains("git commit"));
    assert!(fake.envs.borrow().is_empty(), "a dry run passes no key");
    assert!(exit.text.contains("app: would publish 1.2.3"));
    assert!(exit.text.contains("+pkgver=1.2.3"));
}

#[test]
fn an_unchanged_package_is_not_pushed() {
    let f = fixture("same");
    let fake = Fake {
        unchanged: true,
        ..Fake::default()
    };
    let exit = run(&f, "1.2.3", false, None, &fake).unwrap();
    assert_eq!(pushes(&fake), 0);
    assert!(exit.text.contains("app: up to date"));
}

#[test]
fn a_release_candidate_or_a_pkgver_mismatch_is_refused_before_any_clone() {
    let f = fixture("refuse");
    let fake = Fake::default();
    assert_eq!(
        run(&f, "1.2.3-rc.1", false, None, &fake).unwrap_err().code,
        1
    );
    let error = run(&f, "2.0.0", false, None, &fake).unwrap_err();
    assert_eq!(error.code, 1);
    assert!(
        error
            .text
            .contains("pkgver is 1.2.3 but the release version is 2.0.0")
    );
    assert!(fake.calls.borrow().iter().all(|c| !c.starts_with("git")));
}

#[test]
fn a_missing_extra_file_or_makepkg_refuses_before_any_clone() {
    let f = fixture("missing");
    std::fs::remove_file(f.dir.join("arch/app/app.install")).unwrap();
    let fake = Fake::default();
    let error = run(&f, "1.2.3", false, None, &fake).unwrap_err();
    assert!(error.text.contains("`app.install` is not a file"));
    let f = fixture("nomakepkg");
    let fake = Fake {
        no_makepkg: true,
        ..Fake::default()
    };
    let error = run(&f, "1.2.3", false, None, &fake).unwrap_err();
    assert_eq!(error.code, 1);
    assert!(error.text.contains("cannot generate .SRCINFO"));
    assert!(fake.calls.borrow().iter().all(|c| !c.starts_with("git")));
}

#[test]
fn a_failed_clone_pushes_nothing() {
    let f = fixture("clone");
    let fake = Fake {
        clone_fails: true,
        ..Fake::default()
    };
    let error = run(&f, "1.2.3", false, Some(KEY), &fake).unwrap_err();
    assert_eq!(error.code, 1);
    assert_eq!(pushes(&fake), 0);
}

#[test]
fn a_push_failure_reports_what_was_already_published() {
    let f = fixture("partial");
    let fake = Fake {
        push_fails_for: Some("app-bin"),
        ..Fake::default()
    };
    let error = run(&f, "1.2.3", false, None, &fake).unwrap_err();
    assert_eq!(error.code, 1);
    assert!(error.text.contains("app-bin"));
    assert!(error.text.contains("already published: app"));
}

#[test]
fn the_key_goes_to_a_private_file_and_never_into_the_output() {
    let f = fixture("secret");
    let fake = Fake {
        push_fails_for: Some("app"),
        ..Fake::default()
    };
    let error = run(&f, "1.2.3", false, Some(KEY), &fake).unwrap_err();
    assert!(!error.text.contains("supersecretkeymaterial123"));
    assert!(error.text.contains("***"));
    let fake = Fake {
        clone_fails: true,
        ..Fake::default()
    };
    let error = run(&f, "1.2.3", false, Some(KEY), &fake).unwrap_err();
    assert!(!error.text.contains("supersecretkeymaterial123"));
    let fake = Fake::default();
    let ok = run(&f, "1.2.3", false, Some(KEY), &fake).unwrap();
    assert!(!ok.text.contains("supersecretkeymaterial123"));
    let envs = fake.envs.borrow();
    let ssh = &envs.iter().find(|(n, _)| n == "GIT_SSH_COMMAND").unwrap().1;
    assert!(ssh.contains("IdentitiesOnly=yes") && ssh.contains("accept-new"));
    assert!(
        !ssh.contains("supersecretkeymaterial123"),
        "the command names the file, not the key"
    );
    let calls = fake.calls.borrow().join("\n");
    assert!(!calls.contains("supersecretkeymaterial123"));
}

#[test]
fn the_key_file_is_private_and_removed_afterwards() {
    let scratch = Scratch::new().unwrap();
    let command = ssh_command(&scratch.0, KEY).unwrap();
    let file = scratch.0.join("id");
    assert!(command.contains(&file.display().to_string()));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), KEY);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&file).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(
            std::fs::metadata(&scratch.0).unwrap().permissions().mode() & 0o777,
            0o700
        );
    }
    let path = scratch.0.clone();
    drop(scratch);
    assert!(!path.exists());
}

#[test]
fn scrub_hides_every_key_line() {
    let text = format!("boom {KEY}");
    let out = scrub(&text, Some(KEY));
    assert!(!out.contains("supersecretkeymaterial123"));
    assert_eq!(scrub("plain", None), "plain");
}

#[test]
fn nothing_declaring_aur_is_refused() {
    let f = fixture("none");
    let tools = TOOLS
        .replace("aur = \"app\"\nfiles = [\"app.install\"]\n", "")
        .replace("aur = \"app-bin\"\n", "");
    let release = load_from_str(&tools).unwrap().release().unwrap().unwrap();
    let error = publish(
        &release,
        release.arch().unwrap(),
        &f.dir,
        "1.2.3",
        true,
        None,
        &Fake::default(),
        &Reporter::new(false, None),
    )
    .unwrap_err();
    assert_eq!(error.code, 1);
    assert!(error.text.contains("no release package declares `aur`"));
}
