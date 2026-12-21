//! `tools release package`: the command line, and runs of the binary against a throwaway
//! checkout.
#![cfg(feature = "release")]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use tools::cli::{Invocation, parse};

#[test]
fn package_takes_a_tag_a_target_and_a_directory() {
    let line = [
        "tools",
        "release",
        "package",
        "v1.0.0",
        "x86_64-unknown-linux-musl",
        "dist",
    ]
    .map(str::to_owned);
    match parse(line).expect("parses") {
        Invocation::Release(tools::release::cli::Arguments::Package(arguments)) => {
            assert_eq!(arguments.tag(), "v1.0.0");
            assert_eq!(arguments.target(), "x86_64-unknown-linux-musl");
            assert_eq!(arguments.out(), Path::new("dist"));
        }
        #[allow(unreachable_patterns)]
        _ => unreachable!("a package command line parses to the package verb"),
    }
}

fn checkout(name: &str, release: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let root = std::env::temp_dir().join(format!(
        "tools-package-it-{}-{}-{name}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    if root.exists() {
        std::fs::remove_dir_all(&root).expect("clean");
    }
    std::fs::create_dir_all(root.join("bin")).expect("dir");
    std::fs::write(root.join("bin/app"), b"not an elf").expect("binary");
    std::fs::write(root.join("LICENSE"), b"license").expect("license");
    std::fs::write(
        root.join("tools.toml"),
        format!("[github.repository]\nowner = \"o\"\nname = \"n\"\n\n[release.version]\nsource = \"builtin:cargo\"\n{release}"),
    )
    .expect("tools.toml");
    root
}

fn package(root: &Path, tag: &str, github_output: Option<&Path>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_tools"));
    command
        .current_dir(root)
        .env_remove("GITHUB_ACTIONS")
        .env_remove("GITHUB_OUTPUT")
        .args([
            "release",
            "package",
            tag,
            "x86_64-unknown-linux-musl",
            "dist",
        ]);
    if let Some(file) = github_output {
        command
            .env("GITHUB_ACTIONS", "true")
            .env("GITHUB_OUTPUT", file);
    }
    command.output().expect("runs")
}

const PACKAGE: &str = "[release.package]\nname = \"app\"\nbinaries = [\"bin/app\"]\nextra = [\"LICENSE\"]\nstatic = false\n";

#[test]
fn it_writes_the_archive_its_checksum_and_the_outputs() {
    let root = checkout("ok", PACKAGE);
    let outputs = root.join("outputs");
    let output = package(&root, "v1.0.0", Some(&outputs));
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let name = "app-v1.0.0-x86_64-unknown-linux-musl.tar.gz";
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).trim(),
        Path::new("dist").join(name).display().to_string()
    );
    let checksum = std::fs::read_to_string(root.join("dist").join(format!("{name}.sha256")))
        .expect("checksum");
    let (digest, file) = checksum
        .trim_end()
        .split_once("  ")
        .expect("sha256sum format");
    assert_eq!(file, name);
    assert_eq!(digest.len(), 64);
    let outputs = std::fs::read_to_string(outputs).expect("outputs");
    assert!(outputs.contains(&format!("sha256={digest}\n")), "{outputs}");
    assert!(
        outputs.contains("name=app-v1.0.0-x86_64-unknown-linux-musl\n"),
        "{outputs}"
    );
}

#[test]
fn a_binary_that_is_not_static_exits_1_and_writes_nothing() {
    let root = checkout("static", &PACKAGE.replace("static = false\n", ""));
    let output = package(&root, "v1.0.0", None);
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("bin/app"));
    assert!(!root.join("dist").exists());
}

#[test]
fn static_patterns_limit_the_check_to_matching_targets() {
    let matching = PACKAGE.replace("static = false", "static = [\"*-linux-musl\"]");
    let root = checkout("static-match", &matching);
    assert_eq!(package(&root, "v1.0.0", None).status.code(), Some(1));
    assert!(!root.join("dist").exists());
    let other = PACKAGE.replace("static = false", "static = [\"*-apple-darwin\"]");
    let root = checkout("static-other", &other);
    assert_eq!(package(&root, "v1.0.0", None).status.code(), Some(0));
}

#[test]
fn a_tag_that_is_not_a_release_tag_exits_1() {
    let root = checkout("tag", PACKAGE);
    assert_eq!(package(&root, "1.0.0", None).status.code(), Some(1));
}

#[test]
fn a_missing_package_table_exits_2() {
    let root = checkout("none", "");
    assert_eq!(package(&root, "v1.0.0", None).status.code(), Some(2));
}
