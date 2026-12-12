//! Rewriting the exact versions of workspace path dependencies.
//!
//! A crate published to crates.io needs `version = "=X.Y.Z"` next to the `path` of every
//! workspace dependency, and that number has to follow the release version. [`rewrite_pins`]
//! walks one Cargo manifest and moves each `path` + `version` entry that holds the old release
//! version to the new one, keeping the operator, the comments and the layout (`toml_edit`).
//! A pin on any other number is left alone and reported, so a crate with its own version line is
//! never clobbered. [`workspace_members`] lists where the other manifests of the workspace are.

use toml_edit::{DocumentMut, Item, TableLike, Value};

use super::ManifestError;
use crate::domain::release::Format;

/// The outcome of [`rewrite_pins`] on one manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pins {
    /// The manifest text with the pins moved to the new version.
    pub text: String,
    /// The dependencies rewritten, as `[table] name` (for example `workspace.dependencies core`).
    pub rewritten: Vec<String>,
    /// The `path` + `version` dependencies left as they were, each with its version requirement.
    pub skipped: Vec<String>,
}

/// The member patterns of `[workspace]`, as written.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Members {
    /// `members`.
    pub members: Vec<String>,
    /// `exclude`.
    pub exclude: Vec<String>,
}

fn syntax(file: &str, reason: impl ToString) -> ManifestError {
    ManifestError::Syntax {
        file: file.to_owned(),
        format: Format::Toml,
        reason: reason.to_string(),
    }
}

/// The `[workspace]` `members` and `exclude` of the manifest `text` (`file` names it in errors).
///
/// # Errors
///
/// Returns [`ManifestError::Syntax`] when the text is not TOML.
pub fn workspace_members(file: &str, text: &str) -> Result<Members, ManifestError> {
    let document = text
        .parse::<DocumentMut>()
        .map_err(|error| syntax(file, error))?;
    let list = |key: &str| -> Vec<String> {
        document
            .get("workspace")
            .and_then(|workspace| workspace.get(key))
            .and_then(Item::as_array)
            .map(|array| {
                array
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default()
    };
    Ok(Members {
        members: list("members"),
        exclude: list("exclude"),
    })
}

/// Moves every dependency of the manifest `text` that has a `path` and pins `old` to `new`,
/// in `[workspace.dependencies]` and in `dependencies`, `dev-dependencies` and
/// `build-dependencies`, top level or under `target.<cfg>`.
///
/// The pin keeps its operator: `=0.4.0`, `^0.4.0`, `~0.4.0` and a bare `0.4.0` become the same
/// operator on `new`. A requirement on any other number or form (`0.3`, `>=0.4, <0.6`) is
/// listed in [`Pins::skipped`] untouched.
///
/// # Errors
///
/// Returns [`ManifestError::Syntax`] when the text is not TOML.
pub fn rewrite_pins(file: &str, text: &str, old: &str, new: &str) -> Result<Pins, ManifestError> {
    let mut document = text
        .parse::<DocumentMut>()
        .map_err(|error| syntax(file, error))?;
    let mut rewritten = Vec::new();
    let mut skipped = Vec::new();
    for_each_table(&mut document, &mut |label, table| {
        let names: Vec<String> = table.iter().map(|(name, _)| name.to_owned()).collect();
        for name in names {
            let Some(entry) = table.get_mut(&name).and_then(Item::as_table_like_mut) else {
                continue;
            };
            if entry.get("path").is_none() {
                continue;
            }
            let Some(requirement) = entry
                .get("version")
                .and_then(Item::as_str)
                .map(str::to_owned)
            else {
                continue;
            };
            let here = format!("{label} {name}");
            match repin(&requirement, old, new) {
                Some(updated) => {
                    if let Some(value) = entry.get_mut("version").and_then(Item::as_value_mut) {
                        let decor = value.decor().clone();
                        *value = Value::from(updated);
                        *value.decor_mut() = decor;
                    }
                    rewritten.push(here);
                }
                None => skipped.push(format!("{here} \"{requirement}\"")),
            }
        }
    });
    Ok(Pins {
        text: document.to_string(),
        rewritten,
        skipped,
    })
}

/// `requirement` with `old` replaced by `new`, when it is one comparator (`=`, `^`, `~` or none)
/// on exactly `old`.
fn repin(requirement: &str, old: &str, new: &str) -> Option<String> {
    let trimmed = requirement.trim();
    let number = trimmed.trim_start_matches(['=', '^', '~']);
    let operator = &trimmed[..trimmed.len() - number.len()];
    if operator.len() > 1 || number.trim() != old {
        return None;
    }
    let spaces = &number[..number.len() - number.trim_start().len()];
    Some(format!("{operator}{spaces}{new}"))
}

type Visit<'a> = dyn FnMut(&str, &mut dyn TableLike) + 'a;

/// Calls `visit` with each dependency table of the manifest and a label for it.
fn for_each_table(document: &mut DocumentMut, visit: &mut Visit<'_>) {
    let root = document.as_table_mut();
    dependency_tables(root, "", visit);
    if let Some(workspace) = root.get_mut("workspace").and_then(Item::as_table_like_mut) {
        dependency_tables(workspace, "workspace.", visit);
    }
    if let Some(target) = root.get_mut("target").and_then(Item::as_table_like_mut) {
        for (cfg, item) in target.iter_mut() {
            if let Some(table) = item.as_table_like_mut() {
                dependency_tables(table, &format!("target.{cfg}."), visit);
            }
        }
    }
}

fn dependency_tables(parent: &mut dyn TableLike, prefix: &str, visit: &mut Visit<'_>) {
    for key in ["dependencies", "dev-dependencies", "build-dependencies"] {
        if let Some(table) = parent.get_mut(key).and_then(Item::as_table_like_mut) {
            visit(&format!("{prefix}{key}"), table);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOT: &str = r#"[workspace]
members = ["crates/*", "tools/one"]
exclude = ["crates/skip"]

[workspace.package]
version = "0.4.0"

[workspace.dependencies]
core = { path = "crates/core", version = "=0.4.0" } # exact
serde = { version = "1.0.0" }
local = { path = "crates/local" }
caret = { path = "crates/caret", version = "^0.4.0" }
bare = { path = "crates/bare", version = "0.4.0" }
loose = { path = "crates/loose", version = "0.3" }
range = { path = "crates/range", version = ">=0.4.0, <0.6" }
other = { path = "crates/other", version = "=1.2.0" }

[dependencies.dotted]
path = "crates/dotted"
version = "= 0.4.0"

[dev-dependencies]
spaced = { path = "../spaced", version = "~0.4.0" }

[target.'cfg(unix)'.build-dependencies]
unix = { path = "crates/unix", version = "=0.4.0" }
"#;

    #[test]
    fn exact_pins_follow_the_version_and_keep_their_operator_and_layout() {
        let pins = rewrite_pins("Cargo.toml", ROOT, "0.4.0", "0.5.0").unwrap();
        for line in [
            "core = { path = \"crates/core\", version = \"=0.5.0\" } # exact",
            "caret = { path = \"crates/caret\", version = \"^0.5.0\" }",
            "bare = { path = \"crates/bare\", version = \"0.5.0\" }",
            "version = \"= 0.5.0\"",
            "spaced = { path = \"../spaced\", version = \"~0.5.0\" }",
            "unix = { path = \"crates/unix\", version = \"=0.5.0\" }",
            "[workspace.package]\nversion = \"0.4.0\"",
            "serde = { version = \"1.0.0\" }",
        ] {
            assert!(pins.text.contains(line), "{line}\n{}", pins.text);
        }
        assert_eq!(
            pins.rewritten,
            [
                "dependencies dotted",
                "dev-dependencies spaced",
                "workspace.dependencies core",
                "workspace.dependencies caret",
                "workspace.dependencies bare",
                "target.'cfg(unix)'.build-dependencies unix",
            ]
        );
    }

    #[test]
    fn other_requirements_are_reported_and_left_alone() {
        let pins = rewrite_pins("Cargo.toml", ROOT, "0.4.0", "0.5.0").unwrap();
        assert_eq!(
            pins.skipped,
            [
                "workspace.dependencies loose \"0.3\"",
                "workspace.dependencies range \">=0.4.0, <0.6\"",
                "workspace.dependencies other \"=1.2.0\"",
            ]
        );
        assert!(pins.text.contains("version = \"=1.2.0\""));
        assert!(pins.text.contains("version = \"0.3\""));
        assert!(pins.text.contains("version = \">=0.4.0, <0.6\""));
    }

    #[test]
    fn a_second_pass_finds_nothing_left_to_rewrite() {
        let once = rewrite_pins("Cargo.toml", ROOT, "0.4.0", "0.5.0").unwrap();
        let again = rewrite_pins("Cargo.toml", &once.text, "0.4.0", "0.5.0").unwrap();
        assert!(again.rewritten.is_empty(), "{again:?}");
        assert_eq!(again.text, once.text);
    }

    #[test]
    fn a_manifest_without_pins_is_unchanged_and_bad_toml_is_an_error() {
        let text = "[package]\nname = \"x\"\n\n[dependencies]\nserde = \"1\"\n";
        let pins = rewrite_pins("Cargo.toml", text, "0.4.0", "0.5.0").unwrap();
        assert_eq!(pins.text, text);
        assert!(rewrite_pins("a/Cargo.toml", "= nope", "0.4.0", "0.5.0").is_err());
    }

    #[test]
    fn the_workspace_members_and_excludes_are_listed() {
        let members = workspace_members("Cargo.toml", ROOT).unwrap();
        assert_eq!(members.members, ["crates/*", "tools/one"]);
        assert_eq!(members.exclude, ["crates/skip"]);
        let none = workspace_members("Cargo.toml", "[package]\nname = \"x\"\n").unwrap();
        assert_eq!(none, Members::default());
    }
}
