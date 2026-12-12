//! `tools release image tags`: the command line, and runs of the binary against a throwaway
//! checkout.
#![cfg(feature = "release")]

use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use tools::cli::{Invocation, parse};

#[test]
fn image_tags_takes_a_tag() {
    let line = ["tools", "release", "image", "tags", "v1.0.0"].map(str::to_owned);
    match parse(line).expect("parses") {
        Invocation::Release(tools::release::cli::Arguments::Image(arguments)) => {
            assert_eq!(arguments.tag(), "v1.0.0");
        }
        #[allow(unreachable_patterns)]
        _ => unreachable!("an image tags command line parses to the image verb"),
    }
}

/// A fresh checkout directory per case.
fn checkout(name: &str, release: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let root = std::env::temp_dir().join(format!(
        "tools-image-{}-{}-{name}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    if root.exists() {
        std::fs::remove_dir_all(&root).expect("clean");
    }
    std::fs::create_dir_all(&root).expect("dir");
    std::fs::write(
        root.join("tools.toml"),
        format!("[github.repository]\nowner = \"o\"\nname = \"n\"\n\n[release.version]\nsource = \"builtin:cargo\"\n{release}"),
    )
    .expect("tools.toml");
    root
}

fn tags(root: &PathBuf, tag: &str, github_output: Option<&PathBuf>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_tools"));
    command
        .current_dir(root)
        .env_remove("GITHUB_ACTIONS")
        .env_remove("GITHUB_OUTPUT")
        .args(["release", "image", "tags", tag]);
    if let Some(file) = github_output {
        command
            .env("GITHUB_ACTIONS", "true")
            .env("GITHUB_OUTPUT", file);
    }
    command.output().expect("runs")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn a_final_release_prints_the_exact_minor_and_latest_tags() {
    let root = checkout("final", "");
    let output = tags(&root, "v1.2.3", None);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(stdout(&output), "1.2.3\n1.2\nlatest\n");
}

#[test]
fn a_release_candidate_never_moves_a_floating_tag() {
    let root = checkout("rc", "");
    let output = tags(&root, "v1.2.3-rc.4", None);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(stdout(&output), "1.2.3-rc.4\n");
}

#[test]
fn floating_false_keeps_only_the_exact_tag() {
    let root = checkout("fixed", "[release.image]\nfloating = false\n");
    let output = tags(&root, "v1.2.3", None);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(stdout(&output), "1.2.3\n");
}

#[test]
fn the_tag_prefix_comes_from_the_release_table() {
    let root = checkout("prefix", "");
    std::fs::write(
        root.join("tools.toml"),
        "[github.repository]\nowner = \"o\"\nname = \"n\"\n[release]\ntag_prefix = \"app-v\"\n[release.version]\nsource = \"builtin:cargo\"\n",
    )
    .expect("tools.toml");
    assert_eq!(
        stdout(&tags(&root, "app-v2.0.0", None)),
        "2.0.0\n2.0\nlatest\n"
    );
    assert_eq!(tags(&root, "v2.0.0", None).status.code(), Some(1));
}

#[test]
fn a_tag_that_is_not_a_release_tag_is_a_refusal_and_prints_nothing() {
    let root = checkout("bad", "");
    for tag in ["1.2.3", "v1.2", "v1.2.3-beta.1", "v1.2.3-rc.0", "v1.2.3+b"] {
        let output = tags(&root, tag, None);
        assert_eq!(output.status.code(), Some(1), "{tag}");
        assert_eq!(stdout(&output), "", "{tag}");
        assert!(stderr(&output).contains("not a release tag"), "{tag}");
    }
}

#[test]
fn github_actions_gets_outputs_and_stdout_keeps_only_the_tags() {
    let root = checkout("actions", "");
    let file = root.join("out");
    let output = tags(&root, "v1.2.3", Some(&file));
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(stdout(&output), "1.2.3\n1.2\nlatest\n");
    assert_eq!(
        std::fs::read_to_string(&file).expect("outputs"),
        "tags=1.2.3,1.2,latest\nversion=1.2.3\nprerelease=false\n"
    );
    let rc = root.join("rc-out");
    tags(&root, "v1.2.3-rc.1", Some(&rc));
    assert_eq!(
        std::fs::read_to_string(&rc).expect("outputs"),
        "tags=1.2.3-rc.1\nversion=1.2.3-rc.1\nprerelease=true\n"
    );
}

#[test]
fn without_a_release_table_the_run_cannot_complete() {
    let root = checkout("none", "");
    std::fs::write(
        root.join("tools.toml"),
        "[github.repository]\nowner = \"o\"\nname = \"n\"\n",
    )
    .expect("tools.toml");
    assert_eq!(tags(&root, "v1.2.3", None).status.code(), Some(2));
}
