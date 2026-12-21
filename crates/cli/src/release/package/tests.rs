use std::io::Read;
use std::path::{Path, PathBuf};

use tools_core::config::load_from_str;

use super::elf::fixture::{PT_DYNAMIC, PT_LOAD, elf};
use super::*;

const TOOLS: &str = r#"
[github.repository]
owner = "o"
name = "n"

[release.version]
source = "builtin:cargo"

[release.package]
name = "app"
binaries = ["bin/{target}/app", "bin/{target}/app-agent"]
extra = ["LICENSE", { from = "res/share", to = "share" }]
"#;

fn static_elf() -> Vec<u8> {
    elf(PT_LOAD, &[])
}

fn dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("tools-package-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(root: &Path, path: &str, bytes: &[u8]) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

/// A checkout with both binaries for `t`, a LICENSE and a share tree.
fn fixture(name: &str) -> PathBuf {
    let root = dir(name);
    write(&root, "bin/t/app", &static_elf());
    write(&root, "bin/t/app-agent", &static_elf());
    write(&root, "LICENSE", b"license");
    write(&root, "res/share/man/app.1", b"man");
    write(&root, "res/share/completions/app.bash", b"complete");
    root
}

fn run(root: &Path, tools: &str, tag: &str, target: &str) -> Result<Exit, Exit> {
    let release = load_from_str(tools).unwrap().release().unwrap().unwrap();
    let package = release.package().unwrap();
    let stem = package.stem(tag, target);
    let invocation = || -> Result<(), Exit> {
        if release.version_of_tag(tag).is_none() {
            return Err(Exit::new("tag", 1));
        }
        collect(package, root, target, &stem)
            .map_err(|stop| stop_exit(stop, &Reporter::new(false, None)))?;
        Ok(())
    };
    invocation().map(|()| Exit::new("", 0))
}

fn archive(root: &Path, tag: &str) -> Vec<(String, Vec<u8>, u32)> {
    let release = load_from_str(TOOLS).unwrap().release().unwrap().unwrap();
    let package = release.package().unwrap();
    let stem = package.stem(tag, "t");
    let entries = collect(package, root, "t", &stem).ok().unwrap();
    let bytes = pack(&entries).ok().unwrap();
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(bytes.as_slice()));
    tar.entries()
        .unwrap()
        .map(|entry| {
            let mut entry = entry.unwrap();
            let path = entry.path().unwrap().to_string_lossy().into_owned();
            let mode = entry.header().mode().unwrap();
            assert_eq!(entry.header().mtime().unwrap(), 0);
            assert_eq!(entry.header().uid().unwrap(), 0);
            let mut content = Vec::new();
            entry.read_to_end(&mut content).unwrap();
            (path, content, mode)
        })
        .collect()
}

#[test]
fn the_archive_holds_the_binaries_and_extras_under_one_directory() {
    let root = fixture("layout");
    let entries = archive(&root, "v1.2.3");
    let paths: Vec<&str> = entries.iter().map(|(p, ..)| p.as_str()).collect();
    let top = "app-v1.2.3-t";
    assert_eq!(
        paths,
        [
            format!("{top}/"),
            format!("{top}/LICENSE"),
            format!("{top}/app"),
            format!("{top}/app-agent"),
            format!("{top}/share/"),
            format!("{top}/share/completions/"),
            format!("{top}/share/completions/app.bash"),
            format!("{top}/share/man/"),
            format!("{top}/share/man/app.1"),
        ]
    );
    let find = |name: &str| entries.iter().find(|(p, ..)| p.ends_with(name)).unwrap();
    assert_eq!(find("/app").2, 0o755);
    assert_eq!(find("/LICENSE").1, b"license");
    assert_eq!(find("/LICENSE").2, 0o644);
}

#[test]
fn the_archive_is_reproducible() {
    let root = fixture("repro");
    let release = load_from_str(TOOLS).unwrap().release().unwrap().unwrap();
    let package = release.package().unwrap();
    let build = || {
        let entries = collect(package, &root, "t", "app-v1.0.0-t").ok().unwrap();
        pack(&entries).ok().unwrap()
    };
    assert_eq!(build(), build());
}

#[test]
fn a_missing_binary_is_a_refusal_naming_it() {
    let root = fixture("missing");
    std::fs::remove_file(root.join("bin/t/app-agent")).unwrap();
    let exit = run(&root, TOOLS, "v1.0.0", "t").unwrap_err();
    assert_eq!(exit.code, 1);
    assert!(exit.text.contains("bin/t/app-agent"), "{}", exit.text);
}

#[test]
fn a_missing_extra_is_a_refusal() {
    let root = fixture("extra");
    std::fs::remove_dir_all(root.join("res")).unwrap();
    let exit = run(&root, TOOLS, "v1.0.0", "t").unwrap_err();
    assert_eq!(exit.code, 1);
    assert!(exit.text.contains("res/share"));
}

#[test]
fn a_dynamic_or_non_elf_binary_is_refused_unless_the_check_is_off() {
    for bad in [elf(PT_DYNAMIC, &[(1, 1)]), b"#!/bin/sh\n".to_vec()] {
        let root = fixture("dynamic");
        write(&root, "bin/t/app", &bad);
        let exit = run(&root, TOOLS, "v1.0.0", "t").unwrap_err();
        assert_eq!(exit.code, 1);
        assert!(exit.text.contains("bin/t/app"), "{}", exit.text);
        let off = TOOLS.replace("extra =", "static = false\nextra =");
        assert_eq!(run(&root, &off, "v1.0.0", "t").unwrap().code, 0);
    }
}

#[test]
fn the_static_check_only_applies_to_the_targets_it_names() {
    let root = fixture("per-target");
    write(&root, "bin/t/app", b"\xcf\xfa\xed\xfe not an elf");
    let limited = TOOLS.replace("extra =", "static = [\"*-linux-musl\"]\nextra =");
    // `t` does not match: archived without the ELF check.
    assert_eq!(run(&root, &limited, "v1.0.0", "t").unwrap().code, 0);
    // A matching target is checked: the same bytes are refused.
    write(
        &root,
        "bin/x86_64-unknown-linux-musl/app",
        b"\xcf\xfa\xed\xfe not an elf",
    );
    write(
        &root,
        "bin/x86_64-unknown-linux-musl/app-agent",
        &static_elf(),
    );
    let exit = run(&root, &limited, "v1.0.0", "x86_64-unknown-linux-musl").unwrap_err();
    assert_eq!(exit.code, 1);
    assert!(
        exit.text.contains("bin/x86_64-unknown-linux-musl/app"),
        "{}",
        exit.text
    );
}

#[test]
fn a_tag_that_is_not_a_release_tag_is_refused() {
    let root = fixture("tag");
    for tag in ["1.0.0", "v1.0", "vx"] {
        assert_eq!(run(&root, TOOLS, tag, "t").unwrap_err().code, 1, "{tag}");
    }
}
