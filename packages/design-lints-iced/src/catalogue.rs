//! The rule catalogue (`tools design rules --format json`), read from the checked-in copy that
//! `tools design check` keeps current (`[design.adapters].rules_copies`). The lints never run the
//! `tools` binary.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::Deserialize;

/// The catalogue version this crate understands.
const VERSION: u32 = 1;
/// The catalogue path when `dylint.toml` does not name one.
const DEFAULT_RULES: &str = "design/rules.json";

/// `[design_iced]` in `dylint.toml`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// The catalogue, relative to the project root; `design/rules.json` when absent.
    pub rules: Option<String>,
    /// The project root the catalogue's layer paths are relative to. By default the nearest
    /// ancestor of the crate being linted that contains the catalogue.
    pub root: Option<String>,
}

/// How serious a finding is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

/// One rule of the catalogue.
#[derive(Debug, Clone)]
pub struct Rule {
    pub severity: Severity,
    params: serde_json::Value,
}

impl Rule {
    /// A list of texts parameter; empty when absent.
    pub fn list(&self, name: &str) -> Vec<String> {
        self.params[name]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// A text parameter.
    pub fn text(&self, name: &str) -> Option<String> {
        self.params[name].as_str().map(str::to_owned)
    }

    /// A whole number parameter.
    pub fn number(&self, name: &str) -> Option<f64> {
        self.params[name].as_f64()
    }
}

/// The catalogue and the project root its paths are relative to.
#[derive(Debug, Clone)]
pub struct Catalogue {
    pub root: PathBuf,
    rules: BTreeMap<String, Rule>,
}

impl Catalogue {
    /// The rule `id`, when the catalogue has it (a rule that is off is not listed).
    pub fn rule(&self, id: &str) -> Option<&Rule> {
        self.rules.get(id)
    }

    /// The hex values of every color token, lowercase.
    pub fn allowed_colors(&self) -> BTreeSet<String> {
        self.rule("design/no-raw-color")
            .map(|rule| {
                rule.list("allowed_colors")
                    .into_iter()
                    .map(|c| c.to_lowercase())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Reads the catalogue `config` names, relative to the crate at `manifest_dir`.
    ///
    /// # Errors
    ///
    /// Returns what is wrong, ready to print: a catalogue that is missing or has a version this
    /// crate does not know is never a silent pass.
    pub fn load(config: &Config, manifest_dir: &Path) -> Result<Self, String> {
        let rules = config.rules.as_deref().unwrap_or(DEFAULT_RULES);
        let root = match &config.root {
            Some(root) => manifest_dir.join(root),
            None => manifest_dir
                .ancestors()
                .find(|dir| dir.join(rules).is_file())
                .map(Path::to_path_buf)
                .ok_or_else(|| missing(rules, manifest_dir))?,
        };
        let root = root.canonicalize().unwrap_or(root);
        let path = root.join(rules);
        let text = std::fs::read_to_string(&path).map_err(|_| missing(rules, &root))?;
        Self::parse(&text, root).map_err(|error| format!("{}: {error}", path.display()))
    }

    /// Parses the catalogue JSON.
    ///
    /// # Errors
    ///
    /// Returns what is wrong with the text.
    pub fn parse(text: &str, root: PathBuf) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct File {
            version: u32,
            rules: Vec<Entry>,
        }
        #[derive(Deserialize)]
        struct Entry {
            id: String,
            severity: String,
            #[serde(default)]
            params: serde_json::Value,
        }
        let file: File =
            serde_json::from_str(text).map_err(|error| format!("not a rule catalogue: {error}"))?;
        if file.version != VERSION {
            return Err(format!(
                "catalogue version {} is not supported (this design_iced reads version {VERSION}); update design_iced or run `tools design rules --format json`",
                file.version
            ));
        }
        let rules = file
            .rules
            .into_iter()
            .map(|entry| {
                let severity = if entry.severity == "warning" {
                    Severity::Warning
                } else {
                    Severity::Error
                };
                (
                    entry.id,
                    Rule {
                        severity,
                        params: entry.params,
                    },
                )
            })
            .collect();
        Ok(Self { root, rules })
    }

    /// Whether `file` is one of `layers` (a file) or below one (a directory), relative to the root.
    pub fn in_layer(&self, file: &Path, layers: &[String]) -> bool {
        let Ok(relative) = file.strip_prefix(&self.root) else {
            return false;
        };
        let relative = relative.to_string_lossy().replace('\\', "/");
        layers.iter().any(|layer| {
            let entry = layer.trim_start_matches("./").trim_end_matches('/');
            relative == entry || relative.starts_with(&format!("{entry}/"))
        })
    }
}

fn missing(rules: &str, from: &Path) -> String {
    format!(
        "the rule catalogue {rules} does not exist under {}: write it with `tools design rules --format json > {rules}` or name it in dylint.toml under [design_iced] rules = \"...\"",
        from.display()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = r##"{"version":1,"rules":[
        {"id":"design/no-raw-color","severity":"error","params":{"allowed_colors":["#0A0A0A"],"theme_layer":["src/theme.rs"]}},
        {"id":"design/atoms-location","severity":"warning","params":{"atoms_dir":"src/atoms"}}]}"##;

    #[test]
    fn rules_carry_severity_and_parameters() {
        let catalogue = Catalogue::parse(TEXT, PathBuf::from("/p")).expect("parses");
        let color = catalogue.rule("design/no-raw-color").expect("rule");
        assert_eq!(color.severity, Severity::Error);
        assert_eq!(color.list("theme_layer"), vec!["src/theme.rs"]);
        assert!(catalogue.allowed_colors().contains("#0a0a0a"));
        let atoms = catalogue.rule("design/atoms-location").expect("rule");
        assert_eq!(atoms.severity, Severity::Warning);
        assert_eq!(atoms.text("atoms_dir").as_deref(), Some("src/atoms"));
        assert!(catalogue.rule("design/tap-target-min").is_none());
    }

    #[test]
    fn a_missing_catalogue_names_the_command_that_writes_it() {
        let dir = std::env::temp_dir().join("design_iced_no_catalogue");
        std::fs::create_dir_all(&dir).expect("creates the directory");
        let error = Catalogue::load(
            &Config {
                rules: Some("nope/rules.json".to_owned()),
                root: Some(".".to_owned()),
            },
            &dir,
        )
        .expect_err("fails");
        assert!(
            error.contains("tools design rules --format json > nope/rules.json"),
            "{error}"
        );
    }

    #[test]
    fn an_unknown_version_is_an_error() {
        let error =
            Catalogue::parse(r#"{"version":2,"rules":[]}"#, PathBuf::new()).expect_err("fails");
        assert!(error.contains("version 2"), "{error}");
    }

    #[test]
    fn layers_match_files_and_directories_under_the_root() {
        let catalogue = Catalogue::parse(TEXT, PathBuf::from("/p")).expect("parses");
        let layers = vec!["src/theme.rs".to_owned(), "src/atoms/".to_owned()];
        assert!(catalogue.in_layer(Path::new("/p/src/theme.rs"), &layers));
        assert!(catalogue.in_layer(Path::new("/p/src/atoms/button.rs"), &layers));
        assert!(!catalogue.in_layer(Path::new("/p/src/atoms_x/button.rs"), &layers));
        assert!(!catalogue.in_layer(Path::new("/elsewhere/src/theme.rs"), &layers));
    }
}
