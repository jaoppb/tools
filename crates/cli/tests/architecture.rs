//! `tools architecture check`: the command line and a run over a scratch repository.
#![cfg(feature = "architecture")]

use std::path::{Path, PathBuf};

use tools::cli::{Invocation, parse};

const CONFIG: &str = "[github.repository]\nowner = \"o\"\nname = \"n\"\n\n[architecture]\n";

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str, config: &str, source: &str) -> Self {
        let root = std::env::temp_dir().join(format!("tools-arch-{name}-{}", std::process::id()));
        let src = root.join("crates/app/src");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(root.join("tools.toml"), config).unwrap();
        std::fs::write(root.join("Cargo.toml"), "[workspace]\n").unwrap();
        std::fs::write(src.join("lib.rs"), source).unwrap();
        Self(root)
    }

    fn config(&self) -> String {
        self.0.join("tools.toml").to_str().unwrap().to_owned()
    }

    fn run(&self) -> Result<tools::Exit, tools::Exit> {
        let words = ["tools", "--config", &self.config(), "architecture", "check"];
        match parse(words.map(str::to_owned)).unwrap() {
            Invocation::Architecture(arguments) => tools::architecture::run(&arguments),
            _ => unreachable!("an architecture command line parses to the architecture group"),
        }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(Path::new(&self.0));
    }
}

#[test]
fn check_is_the_only_verb_and_takes_the_global_config() {
    let words = ["tools", "--config", "x.toml", "architecture", "check"];
    let Ok(Invocation::Architecture(arguments)) = parse(words.map(str::to_owned)) else {
        unreachable!("parses");
    };
    assert_eq!(arguments.config(), Some(Path::new("x.toml")));
    assert!(parse(["tools", "architecture"].map(str::to_owned)).is_err());
    assert!(parse(["tools", "architecture", "sync"].map(str::to_owned)).is_err());
}

#[test]
fn a_clean_repository_exits_zero() {
    let scratch = Scratch::new("clean", CONFIG, "pub struct Check { id: Id }\n");
    let exit = scratch.run().unwrap();
    assert_eq!(exit.code, 0, "{}", exit.text);
}

#[test]
fn a_violation_exits_one_and_names_file_line_and_rule() {
    let scratch = Scratch::new("dirty", CONFIG, "pub struct CheckArgs { id: Id }\n");
    let exit = scratch.run().unwrap();
    assert_eq!(exit.code, 1);
    assert!(
        exit.text
            .contains("crates/app/src/lib.rs:1 [bag-name] struct CheckArgs"),
        "{}",
        exit.text
    );
}

#[test]
fn a_file_that_does_not_parse_exits_two() {
    let scratch = Scratch::new("broken", CONFIG, "pub struct {{{");
    let failure = scratch.run().unwrap_err();
    assert_eq!(failure.code, 2);
    assert!(failure.text.contains("lib.rs"), "{}", failure.text);
}

#[test]
fn a_config_without_the_table_exits_two() {
    let scratch = Scratch::new("none", &CONFIG.replace("[architecture]\n", ""), "");
    let failure = scratch.run().unwrap_err();
    assert_eq!(failure.code, 2);
    assert!(failure.text.contains("[architecture]"), "{}", failure.text);
}
