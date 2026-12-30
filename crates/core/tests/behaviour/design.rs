//! `tools design check` over the vendored Gatuno snapshot (the parity oracle: the findings of
//! `check_design_tokens.py`) and over a minimal web project.

use std::fs;
use std::path::{Path, PathBuf};

use tools_core::adapters::design::{self, migrate, report};
use tools_core::config::load_from_str;
use tools_core::domain::design::{Design, Finding, Severity};

const GATUNO: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/design/gatuno");

/// A copy of a fixture directory that the test may mutate.
struct Copy(PathBuf);

impl Copy {
    fn of(source: &str, name: &str) -> Self {
        let target =
            std::env::temp_dir().join(format!("tools-design-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&target);
        copy_dir(Path::new(source), &target);
        Self(target)
    }

    /// Stops comparing adapter copies, so a test that changes a token sees only its own finding.
    fn without_copies(self) -> Self {
        self.replace(
            "tools.toml",
            "rules_copies = [\"rules.json\"]",
            "rules_copies = []",
        );
        self
    }

    fn path(&self, relative: &str) -> PathBuf {
        self.0.join(relative)
    }

    fn replace(&self, relative: &str, from: &str, to: &str) {
        let text = fs::read_to_string(self.path(relative)).expect("read");
        assert!(text.contains(from), "{relative} lacks {from:?}");
        fs::write(self.path(relative), text.replacen(from, to, 1)).expect("write");
    }

    fn design(&self) -> Design {
        let text = fs::read_to_string(self.path("tools.toml")).expect("tools.toml");
        load_from_str(&text)
            .expect("loads")
            .design()
            .expect("valid")
            .expect("has [design]")
    }

    fn findings(&self) -> Vec<Finding> {
        design::check(&self.0, &self.design())
            .expect("check")
            .findings
    }

    fn ids(&self) -> Vec<&'static str> {
        let mut ids: Vec<&str> = self.findings().iter().map(|finding| finding.id).collect();
        ids.dedup();
        ids
    }
}

impl Drop for Copy {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("mkdir");
    for entry in fs::read_dir(from).expect("read dir").flatten() {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).expect("copy");
        }
    }
}

#[test]
fn the_pristine_gatuno_snapshot_has_no_finding() {
    let copy = Copy::of(GATUNO, "pristine");
    assert_eq!(copy.findings(), vec![]);
}

#[test]
fn migrating_the_legacy_file_gives_the_checked_in_tokens() {
    let legacy = fs::read_to_string(format!("{GATUNO}/design.legacy.json")).expect("legacy");
    let tokens = fs::read_to_string(format!("{GATUNO}/tokens.json")).expect("tokens");
    assert_eq!(migrate::migrate(&legacy).expect("migrates").tokens, tokens);
}

#[test]
fn a_color_that_is_not_hex_names_its_token_theme_and_line() {
    let copy = Copy::of(GATUNO, "bad-hex");
    copy.replace("tokens.json", "\"Dark\": \"#000212\"", "\"Dark\": \"red\"");
    let findings = copy.findings();
    let finding = findings.first().expect("a finding");
    assert_eq!(finding.id, "design/token-color-value");
    assert!(finding.message.contains("color/app-background"));
    assert!(finding.message.contains("Dark"));
    assert_eq!(finding.file, "tokens.json");
    assert!(finding.line > 1);
}

#[test]
fn a_design_name_that_differs_from_the_key_is_an_error() {
    let copy = Copy::of(GATUNO, "name");
    copy.replace(
        "tokens.json",
        "\"name\": \"color/app-background\"",
        "\"name\": \"color/bg\"",
    );
    assert_eq!(copy.ids(), vec!["design/token-name-mismatch"]);
}

#[test]
fn the_name_rule_can_be_turned_off() {
    let copy = Copy::of(GATUNO, "name-off");
    copy.replace(
        "tokens.json",
        "\"name\": \"color/app-background\"",
        "\"name\": \"color/bg\"",
    );
    copy.replace(
        "tools.toml",
        "[design]\n",
        "[design]\nname_matches_key = false\n",
    );
    assert_eq!(copy.findings(), vec![]);
}

#[test]
fn a_text_style_without_a_field_is_an_error() {
    let copy = Copy::of(GATUNO, "typography");
    copy.replace("tokens.json", "\"fontSize\": 48,", "");
    assert_eq!(copy.ids(), vec!["design/token-typography-field"]);
}

#[test]
fn a_mapping_needs_a_known_status_and_a_target_unless_missing() {
    let copy = Copy::of(GATUNO, "mapping");
    copy.replace(
        "tokens.json",
        "\"status\": \"match\"",
        "\"status\": \"bogus\"",
    );
    assert_eq!(copy.ids(), vec!["design/platform-status"]);
    let copy = Copy::of(GATUNO, "target");
    copy.replace(
        "tokens.json",
        "\"target\": \"--app-background-color\"",
        "\"x\": 1",
    );
    assert_eq!(copy.ids(), vec!["design/platform-target-missing"]);
}

#[test]
fn a_size_must_be_a_positive_number_in_its_collection_and_the_required_ones_exist() {
    let copy = Copy::of(GATUNO, "sizes");
    copy.replace(
        "tokens.json",
        "\"$value\": \"80px\"",
        "\"$value\": \"-1px\"",
    );
    assert_eq!(copy.ids(), vec!["design/token-number-value"]);
    let copy = Copy::of(GATUNO, "collection");
    copy.replace(
        "tokens.json",
        "\"collection\": \"Gatuno / Tamanhos\"",
        "\"collection\": \"Other\"",
    );
    assert_eq!(copy.ids(), vec!["design/token-collection-mismatch"]);
    let copy = Copy::of(GATUNO, "required");
    copy.replace("tools.toml", "\"size/rail\"", "\"size/rail\", \"size/new\"");
    assert_eq!(copy.ids(), vec!["design/token-required-missing"]);
}

#[test]
fn an_empty_gap_list_is_an_error_unless_waived() {
    let copy = Copy::of(GATUNO, "gaps");
    let text = fs::read_to_string(copy.path("tokens.json")).expect("read");
    let start = text.find("\"gaps\": [").expect("gaps") + "\"gaps\": ".len();
    let end = text.find("\n      ]").expect("end") + "\n      ]".len();
    fs::write(
        copy.path("tokens.json"),
        format!("{}[]{}", &text[..start], &text[end..]),
    )
    .expect("write");
    let ids = copy.ids();
    assert_eq!(ids[0], "design/gaps-empty");
    copy.replace(
        "tools.toml",
        "[design]\n",
        "[design]\nrequire_gaps = false\n",
    );
    assert!(!copy.ids().contains(&"design/gaps-empty"));
}

#[test]
fn the_docs_must_mention_every_token_gap_and_color_value() {
    let copy = Copy::of(GATUNO, "docs-token");
    let text = fs::read_to_string(copy.path("DESIGN.md")).expect("read");
    fs::write(
        copy.path("DESIGN.md"),
        text.replace("`color/primary`", "color/primary"),
    )
    .expect("write");
    assert!(copy.ids().contains(&"design/docs-token-missing"));
    let copy = Copy::of(GATUNO, "docs-gap");
    copy.replace("DESIGN.md", "**figma-contrast**", "figma-contrast");
    assert_eq!(copy.ids(), vec!["design/docs-gap-missing"]);
    let copy = Copy::of(GATUNO, "docs-color");
    let text = fs::read_to_string(copy.path("DESIGN.md")).expect("read");
    fs::write(copy.path("DESIGN.md"), text.replace("#282a36", "#282a37")).expect("write");
    assert!(copy.ids().contains(&"design/docs-color-missing"));
}

#[test]
fn the_product_file_must_exist_and_a_missing_file_stops_the_run() {
    let copy = Copy::of(GATUNO, "product");
    fs::remove_file(copy.path("PRODUCT.md")).expect("remove");
    let findings = copy.findings();
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].id, "design/file-missing");
    assert!(findings[0].message.contains("PRODUCT.md"));
}

#[test]
fn surfaces_need_their_file_sections_known_tokens_and_no_strangers() {
    let copy = Copy::of(GATUNO, "surface-file");
    fs::remove_file(copy.path("surfaces/home.md")).expect("remove");
    assert_eq!(copy.ids(), vec!["design/surface-missing"]);
    let copy = Copy::of(GATUNO, "surface-section");
    copy.replace("surfaces/home.md", "## Gaps", "## Other");
    assert_eq!(copy.ids(), vec!["design/surface-section-missing"]);
    let copy = Copy::of(GATUNO, "surface-token");
    let text = fs::read_to_string(copy.path("surfaces/home.md")).expect("read");
    let heading = text.find("## Tokens used").expect("section");
    let line = text[..heading].matches('\n').count() + 2;
    copy.replace(
        "surfaces/home.md",
        "## Tokens used\n",
        "## Tokens used\n- `color/nope`\n",
    );
    let findings = copy.findings();
    assert_eq!(findings[0].id, "design/surface-unknown-token");
    assert_eq!(findings[0].file, "surfaces/home.md");
    assert_eq!(findings[0].line, line);
    let copy = Copy::of(GATUNO, "surface-extra");
    fs::write(copy.path("surfaces/extra.md"), "x").expect("write");
    assert_eq!(copy.ids(), vec!["design/surface-unexpected"]);
}

#[test]
fn a_surface_that_lists_no_token_must_say_it_is_not_designed() {
    let copy = Copy::of(GATUNO, "surface-empty");
    let text = fs::read_to_string(copy.path("surfaces/home.md")).expect("read");
    let start = text.find("## Tokens used").expect("section");
    let end = start + text[start..].find("\n## ").expect("next");
    fs::write(
        copy.path("surfaces/home.md"),
        format!("{}## Tokens used\nnothing{}", &text[..start], &text[end..]),
    )
    .expect("write");
    assert_eq!(copy.ids(), vec!["design/surface-no-tokens"]);
}

#[test]
fn a_severity_override_turns_an_error_into_a_warning() {
    let copy = Copy::of(GATUNO, "severity");
    copy.replace("DESIGN.md", "**figma-contrast**", "figma-contrast");
    copy.replace(
        "tools.toml",
        "[design.platforms.web]",
        "[design.severity]\n\"design/docs-gap-missing\" = \"warning\"\n\n[design.platforms.web]",
    );
    let findings = copy.findings();
    assert_eq!(findings[0].severity, Severity::Warning);
    assert_eq!(report::errors(&findings), 0);
}

const WEB: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/design/web");

#[test]
fn the_minimal_web_fixture_is_clean() {
    assert_eq!(Copy::of(WEB, "web").findings(), vec![]);
}

#[test]
fn a_quoted_code_value_must_exist_in_the_css_and_differ_from_the_design() {
    let copy = Copy::of(WEB, "web-code").without_copies();
    copy.replace("src/tokens.css", "#c25400", "#c25401");
    assert_eq!(copy.ids(), vec!["design/platform-code-unknown"]);
    let copy = Copy::of(WEB, "web-equal").without_copies();
    copy.replace(
        "tokens.json",
        "\"Light\": \"#c25400\"",
        "\"Light\": \"#b65400\"",
    );
    copy.replace("src/tokens.css", "#c25400", "#b65400");
    assert_eq!(copy.ids(), vec!["design/platform-code-equal"]);
    let copy = Copy::of(WEB, "web-bad").without_copies();
    copy.replace(
        "tokens.json",
        "\"Light\": \"#c25400\"",
        "\"Light\": \"orange\"",
    );
    assert_eq!(copy.ids(), vec!["design/platform-code-hex"]);
}

#[test]
fn the_rules_catalogue_carries_the_parameters_and_the_allowed_colors() {
    let copy = Copy::of(WEB, "web-rules");
    let json: serde_json::Value =
        serde_json::from_str(&design::rules_json(&copy.0, &copy.design())).expect("json");
    assert_eq!(json["version"], 1);
    let rules = json["rules"].as_array().expect("rules");
    let ids: Vec<&str> = rules
        .iter()
        .filter_map(|rule| rule["id"].as_str())
        .collect();
    assert_eq!(
        ids,
        vec![
            "design/no-raw-color",
            "design/tap-target-min",
            "design/no-inline-text-style",
            "design/missing-semantics",
            "design/atoms-location",
            "design/no-gradient-text",
            "design/no-side-stripe-border",
            "design/no-bounce-easing",
            "design/no-pure-surface",
            "design/min-body-font-size",
        ]
    );
    assert_eq!(rules[1]["params"]["min"], 48);
    assert_eq!(rules[0]["params"]["allowed_colors"][0], "#0a0a0a");
    assert_eq!(rules[2]["params"]["typography_layer"][0], "src/tokens.css");
    assert_eq!(rules[4]["severity"], "warning");
    assert_eq!(rules[9]["params"]["min"], 16);
}

#[test]
fn the_anti_pattern_rules_are_off_until_the_preset_is_on() {
    let copy = Copy::of(WEB, "web-no-preset").without_copies();
    copy.replace(
        "tools.toml",
        "presets = [\"anti-patterns\"]",
        "presets = []",
    );
    let json: serde_json::Value =
        serde_json::from_str(&design::rules_json(&copy.0, &copy.design())).expect("json");
    let ids: Vec<&str> = json["rules"]
        .as_array()
        .expect("rules")
        .iter()
        .filter_map(|rule| rule["id"].as_str())
        .collect();
    assert_eq!(ids.len(), 5);
    assert!(!ids.contains(&"design/no-gradient-text"));
}

#[test]
fn an_unknown_rule_preset_is_a_configuration_error() {
    let toml = "[github.repository]\nowner = \"a\"\nname = \"b\"\n[design]\ntokens = \"t.json\"\nthemes = [\"Dark\"]\n[design.rules]\npresets = [\"nope\"]\n";
    let err = load_from_str(toml).expect_err("rejected");
    assert!(err.to_string().contains("nope"), "{err}");
}

#[test]
fn a_stale_or_missing_adapter_copy_of_the_catalogue_is_an_error() {
    let copy = Copy::of(WEB, "web-stale");
    let current = design::rules_json(&copy.0, &copy.design());
    fs::write(copy.path("rules.json"), &current).expect("write");
    assert_eq!(copy.findings(), vec![]);
    fs::write(copy.path("rules.json"), current.replace("48", "44")).expect("write");
    let findings = copy.findings();
    assert_eq!(findings[0].id, "design/rules-copy-stale");
    assert!(
        findings[0]
            .hint
            .contains("tools design rules --format json > rules.json")
    );
    fs::remove_file(copy.path("rules.json")).expect("remove");
    assert!(copy.findings()[0].message.contains("does not exist"));
}

#[test]
fn an_unreadable_token_file_is_reported_with_its_path() {
    let copy = Copy::of(WEB, "web-broken");
    fs::write(copy.path("tokens.json"), "{").expect("write");
    let findings = copy.findings();
    assert_eq!(findings[0].id, "design/tokens-unreadable");
    assert_eq!(findings[0].file, "tokens.json");
}

#[test]
fn a_design_table_needs_tokens_and_themes_and_no_builtin_group() {
    let load = |design: &str| {
        let text = format!("[github.repository]\nowner = \"o\"\nname = \"n\"\n{design}");
        load_from_str(&text)
            .map(|_| ())
            .map_err(|error| error.to_string())
    };
    assert!(load("[design]\ntokens = \"t.json\"\nthemes = []\n").is_err());
    assert!(
        load("[design]\ntokens = \"t.json\"\nthemes = [\"a\"]\n[design.groups.color]\nkind = \"color\"\n")
            .is_err()
    );
    assert!(load("[design]\ntokens = \"t.json\"\nthemes = [\"a\"]\n").is_ok());
}

const ICED: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/design/iced");

#[test]
fn the_iced_fixture_is_clean_and_its_tokens_need_no_platform_mapping() {
    assert_eq!(Copy::of(ICED, "iced").findings(), vec![]);
}

#[test]
fn a_platform_with_only_rust_files_is_checked_by_its_lint_adapter_not_by_a_mapping() {
    // The same tokens under a platform that has css_files must map every token.
    let copy = Copy::of(ICED, "iced-css").without_copies();
    copy.replace(
        "tools.toml",
        "[design.platforms.iced]\nrust_files = [\"ui\"]",
        "[design.platforms.iced]\nrust_files = [\"ui\"]\ncss_files = []\n\n[design.platforms.web]\ncss_files = [\"ui/theme.rs\"]",
    );
    assert_eq!(copy.ids(), vec!["design/platform-status"]);
}

#[test]
fn a_missing_rust_file_of_a_platform_is_reported() {
    let copy = Copy::of(ICED, "iced-missing").without_copies();
    copy.replace(
        "tools.toml",
        "rust_files = [\"ui\"]",
        "rust_files = [\"src\"]",
    );
    assert_eq!(copy.ids(), vec!["design/file-missing"]);
}

#[test]
fn the_iced_catalogue_is_the_current_one() {
    let copy = Copy::of(ICED, "iced-rules");
    let json = design::rules_json(&copy.0, &copy.design());
    assert_eq!(
        json,
        fs::read_to_string(copy.path("rules.json")).expect("read"),
        "regenerate with `tools design rules --config crates/core/tests/fixtures/design/iced/tools.toml > crates/core/tests/fixtures/design/iced/rules.json`"
    );
}

const COMPOSE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/design/compose");

#[test]
fn the_compose_fixture_is_clean() {
    assert_eq!(Copy::of(COMPOSE, "compose").findings(), vec![]);
}

#[test]
fn the_compose_catalogue_is_the_current_one() {
    let copy = Copy::of(COMPOSE, "compose-rules");
    let json = design::rules_json(&copy.0, &copy.design());
    assert_eq!(
        json,
        fs::read_to_string(copy.path("rules.json")).expect("read"),
        "regenerate with `tools design rules --config crates/core/tests/fixtures/design/compose/tools.toml --format json > crates/core/tests/fixtures/design/compose/rules.json`"
    );
}

#[test]
fn the_web_fixture_is_clean_with_extract_support() {
    assert_eq!(Copy::of(WEB, "web-clean-217").findings(), vec![]);
}

/// Builds a minimal self-contained project in a temp directory for platform extraction tests.
struct ExtractProject(PathBuf);

impl ExtractProject {
    fn new(name: &str, tools_toml: &str, tokens_json: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("tools-design-217-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        fs::write(
            dir.join("tools.toml"),
            format!("[github.repository]\nowner = \"o\"\nname = \"n\"\n{tools_toml}"),
        )
        .expect("write tools.toml");
        fs::write(dir.join("tokens.json"), tokens_json).expect("write tokens.json");
        Self(dir)
    }

    fn write(&self, relative: &str, content: &str) {
        let path = self.0.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("mkdir parent");
        }
        fs::write(path, content).expect("write file");
    }

    fn design(&self) -> Design {
        let text = fs::read_to_string(self.0.join("tools.toml")).expect("read tools.toml");
        load_from_str(&text)
            .expect("loads")
            .design()
            .expect("valid")
            .expect("has [design]")
    }

    fn check(&self) -> Result<Vec<Finding>, String> {
        design::check(&self.0, &self.design())
            .map(|checked| checked.findings)
            .map_err(|err| err.message)
    }

    fn ids(&self) -> Vec<&'static str> {
        let mut ids: Vec<&str> = self
            .check()
            .expect("check ok")
            .into_iter()
            .map(|f| f.id)
            .collect();
        ids.dedup();
        ids
    }
}

impl Drop for ExtractProject {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn two_theme_tokens(web_mapping: &str, extra_groups: &str) -> String {
    format!(
        r##"{{
  "color": {{
    "primary": {{
      "$type": "color",
      "$value": {{ "Dark": "#f18522", "Light": "#c46200" }},
      "$extensions": {{
        "tools.design": {{
          "name": "primary",
          "platforms": {{ "web": {web_mapping} }}
        }}
      }}
    }}
  }}{extra_groups}
}}"##
    )
}

#[test]
fn web_two_theme_selectors_match_and_non_color_single_theme_pass() {
    let tokens = two_theme_tokens(
        r#"{ "status": "match", "target": "--color-primary" }"#,
        r#",
  "radius": {
    "sm": {
      "$type": "dimension",
      "$value": "4px",
      "$extensions": {
        "tools.design": {
          "name": "sm",
          "platforms": { "web": { "status": "match", "target": "--radius-sm" } }
        }
      }
    }
  }"#,
    );
    let proj = ExtractProject::new(
        "web-two-themes",
        r#"
[design]
tokens = "tokens.json"
themes = ["Dark", "Light"]
require_gaps = false

[design.platforms.web.extract]
extractor = "css-custom-properties"
files = ["src/tokens.css"]
themes = { Dark = ":root", Light = "[data-theme=\"light\"]" }
"#,
        &tokens,
    );
    proj.write(
        "src/tokens.css",
        ":root {\n  --color-primary: #f18522ff;\n  --radius-sm: 4px;\n}\n[data-theme=\"light\"] {\n  --color-primary: #c46200;\n}\n",
    );
    assert_eq!(proj.check().expect("ok"), vec![]);
}

#[test]
fn web_extraction_reports_target_unknown_value_mismatch_and_code_mismatch() {
    let tokens_unknown =
        two_theme_tokens(r#"{ "status": "match", "target": "--missing-var" }"#, "");
    let proj = ExtractProject::new(
        "web-unknown",
        r#"
[design]
tokens = "tokens.json"
themes = ["Dark", "Light"]
require_gaps = false

[design.platforms.web.extract]
extractor = "css-custom-properties"
files = ["src/tokens.css"]
themes = { Dark = ":root", Light = "[data-theme=\"light\"]" }
"#,
        &tokens_unknown,
    );
    proj.write(
        "src/tokens.css",
        ":root { --color-primary: #f18522; }\n[data-theme=\"light\"] { --color-primary: #c46200; }\n",
    );
    assert_eq!(proj.ids(), vec!["design/platform-target-unknown"]);

    // Value mismatch on Light
    let tokens_match =
        two_theme_tokens(r#"{ "status": "match", "target": "--color-primary" }"#, "");
    proj.write("tokens.json", &tokens_match);
    proj.write(
        "src/tokens.css",
        ":root { --color-primary: #f18522; }\n[data-theme=\"light\"] { --color-primary: #000000; }\n",
    );
    assert_eq!(proj.ids(), vec!["design/platform-value-mismatch"]);

    // Differs code mismatch on Light
    let tokens_differs = two_theme_tokens(
        r##"{ "status": "differs", "target": "--color-primary", "code": { "Light": "#112233" } }"##,
        "",
    );
    proj.write("tokens.json", &tokens_differs);
    assert_eq!(proj.ids(), vec!["design/platform-code-mismatch"]);

    // Differs code equal on extracted platform (skips platform-code-unknown)
    let tokens_equal = two_theme_tokens(
        r##"{ "status": "differs", "target": "--color-primary", "code": { "Light": "#c46200" } }"##,
        "",
    );
    proj.write("tokens.json", &tokens_equal);
    proj.write(
        "src/tokens.css",
        ":root { --color-primary: #f18522; }\n[data-theme=\"light\"] { --color-primary: #c46200; }\n",
    );
    assert_eq!(proj.ids(), vec!["design/platform-code-equal"]);
}

#[test]
fn web_extraction_reports_duplicate_uncompared_theme_and_empty_extract() {
    let tokens = two_theme_tokens(r#"{ "status": "match", "target": "--color-primary" }"#, "");
    let proj = ExtractProject::new(
        "web-dup-uncompared",
        r#"
[design]
tokens = "tokens.json"
themes = ["Dark", "Light"]
require_gaps = false

[design.platforms.web.extract]
extractor = "css-custom-properties"
files = ["src/tokens.css"]
themes = { Dark = ":root" }
"#,
        &tokens,
    );
    proj.write(
        "src/tokens.css",
        ":root {\n  --color-primary: #f18522;\n  --color-primary: #000000;\n}\n",
    );
    let findings = proj.check().expect("ok");
    let ids: Vec<&str> = findings.iter().map(|f| f.id).collect();
    assert!(ids.contains(&"design/platform-constant-duplicate"));
    assert!(ids.contains(&"design/platform-theme-uncompared"));
    let uncompared = findings
        .iter()
        .find(|f| f.id == "design/platform-theme-uncompared")
        .expect("uncompared finding");
    assert_eq!(uncompared.severity, Severity::Warning);

    // Zero constants extracted -> error
    proj.write("src/tokens.css", "body { color: red; }\n");
    let empty_findings = proj.check().expect("ok");
    assert_eq!(empty_findings[0].id, "design/platform-extract-empty");
    assert_eq!(empty_findings[0].severity, Severity::Error);
}

#[test]
fn rust_const_extraction_normalises_colors_and_combines_with_lint_files() {
    let tokens = r##"{
  "color": {
    "accent": {
      "$type": "color",
      "$value": { "Dark": "#f18522", "Light": "#01020380" },
      "$extensions": {
        "tools.design": {
          "name": "accent",
          "platforms": { "iced": { "status": "match", "target": "ACCENT" } }
        }
      }
    }
  }
}"##;
    let proj = ExtractProject::new(
        "rust-extract",
        r#"
[design]
tokens = "tokens.json"
themes = ["Dark", "Light"]
require_gaps = false

[design.platforms.iced]
lint_files = ["src"]

[design.platforms.iced.extract]
extractor = "pattern"
pattern = '(?m)^pub const (?P<name>[A-Z0-9_]+): Color = rgba\((?P<value>[^)]+)\);'
themes = { Dark = ["src/dark.rs"], Light = ["src/light.rs"] }
"#,
        tokens,
    );
    proj.write(
        "src/dark.rs",
        "pub const ACCENT: Color = rgba(241, 133, 34, 1.0);\n",
    );
    proj.write(
        "src/light.rs",
        "pub const ACCENT: Color = rgba(1, 2, 3, 128);\n",
    );
    assert_eq!(proj.check().expect("ok"), vec![]);
}

#[test]
fn kotlin_constants_with_theme_capture_group_and_lint_only_lint_files() {
    let tokens = r##"{
  "color": {
    "bg": {
      "$type": "color",
      "$value": { "Dark": "#0a0a0a", "Light": "#ffffff" },
      "$extensions": {
        "tools.design": {
          "name": "bg",
          "platforms": { "compose": { "status": "match", "target": "Bg" } }
        }
      }
    }
  }
}"##;
    let proj = ExtractProject::new(
        "kotlin-extract",
        r#"
[design]
tokens = "tokens.json"
themes = ["Dark", "Light"]
require_gaps = false

[design.platforms.iced]
lint_files = ["ui"]

[design.platforms.compose.extract]
extractor = "pattern"
files = ["theme/Colors.kt"]
pattern = '(?m)// (?P<theme>Dark|Light)\n\s*val (?P<name>[A-Za-z0-9_]+) = Color\((?P<value>0x[0-9A-Fa-f]{6,8})\)'
"#,
        tokens,
    );
    proj.write("ui/main.rs", "fn main() {}\n");
    proj.write(
        "theme/Colors.kt",
        "// Dark\n    val Bg = Color(0xFF0a0a0a)\n// Light\n    val Bg = Color(0xFFffffff)\n",
    );
    assert_eq!(proj.check().expect("ok"), vec![]);
}

#[test]
fn invalid_extract_config_and_escaping_paths_fail() {
    let load = |toml: &str| {
        let full = format!("[github.repository]\nowner = \"o\"\nname = \"n\"\n{toml}");
        load_from_str(&full)
            .map_err(|e| e.to_string())
            .and_then(|c| c.design().map_err(|e| e.to_string()))
    };
    // Invalid extractor
    assert!(
        load(
            "[design]\ntokens = \"t.json\"\nthemes = [\"Dark\"]\n[design.platforms.web.extract]\nextractor = \"unknown\"\nfiles = [\"a\"]\n"
        )
        .is_err()
    );
    // Invalid regex
    assert!(
        load(
            "[design]\ntokens = \"t.json\"\nthemes = [\"Dark\"]\n[design.platforms.web.extract]\nextractor = \"pattern\"\npattern = \"[\"\nthemes = { Dark = [\"a.rs\"] }\n"
        )
        .is_err()
    );
    // Missing name/value capture groups
    assert!(
        load(
            "[design]\ntokens = \"t.json\"\nthemes = [\"Dark\"]\n[design.platforms.web.extract]\nextractor = \"pattern\"\npattern = \"foo\"\nthemes = { Dark = [\"a.rs\"] }\n"
        )
        .is_err()
    );
    // Path escaping repo root
    let proj = ExtractProject::new(
        "escape-path",
        r#"
[design]
tokens = "tokens.json"
themes = ["Dark"]
require_gaps = false

[design.platforms.web.extract]
extractor = "css-custom-properties"
files = ["../outside.css"]
themes = { Dark = ":root" }
"#,
        r#"{ "color": {} }"#,
    );
    assert!(proj.check().is_err());
}

#[test]
fn invalid_outputs_config_is_rejected() {
    let load = |toml: &str| {
        let full = format!("[github.repository]\nowner = \"o\"\nname = \"n\"\n{toml}");
        load_from_str(&full)
            .map_err(|e| e.to_string())
            .and_then(|c| c.design().map_err(|e| e.to_string()))
    };
    let base = "[design]\ntokens = \"t.json\"\nthemes = [\"Dark\"]\n";
    // Empty path
    assert!(
        load(&format!(
            "{base}[[design.platforms.web.outputs]]\npath = \"\"\ntemplate = \"a.j2\"\n"
        ))
        .is_err()
    );
    // Empty template
    assert!(
        load(&format!(
            "{base}[[design.platforms.web.outputs]]\npath = \"out.css\"\ntemplate = \"\"\n"
        ))
        .is_err()
    );
    // Both template and emitter
    assert!(
        load(&format!(
            "{base}[[design.platforms.web.outputs]]\npath = \"out.css\"\ntemplate = \"a.j2\"\nemitter = \"compose\"\n"
        ))
        .is_err()
    );
    // Neither template nor emitter
    assert!(
        load(&format!(
            "{base}[[design.platforms.web.outputs]]\npath = \"out.css\"\n"
        ))
        .is_err()
    );
    // Unknown emitter
    let err = load(&format!(
        "{base}[[design.platforms.compose.outputs]]\npath = \"Theme.kt\"\nemitter = \"swiftui\"\n"
    ))
    .unwrap_err();
    assert!(err.contains("unknown emitter"), "{err}");
    // Duplicate output path across platforms
    let err = load(&format!(
        "{base}[[design.platforms.web.outputs]]\npath = \"out/shared.txt\"\ntemplate = \"a.j2\"\n[[design.platforms.compose.outputs]]\npath = \"out/shared.txt\"\ntemplate = \"b.j2\"\n"
    ))
    .unwrap_err();
    assert!(err.contains("duplicate output path"), "{err}");
}

#[cfg(feature = "design")]
mod generate_tests {
    use super::*;

    const GENERATE_FIXTURE: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/design/generate"
    );

    #[test]
    fn generate_writes_golden_outputs_deterministically_and_check_passes() {
        let proj = Copy::of(GENERATE_FIXTURE, "gen-golden");
        let loaded = proj.design();

        let css_golden = fs::read(proj.path("out/tokens.css")).unwrap();
        let kt_golden = fs::read(proj.path("out/Theme.kt")).unwrap();
        fs::remove_dir_all(proj.path("out")).unwrap();

        // Missing output triggers design/generated-stale
        let findings = proj.findings();
        assert_eq!(findings.len(), 2, "{findings:?}");
        assert!(findings.iter().all(|f| f.id == "design/generated-stale"
            && f.severity == Severity::Error
            && f.hint.contains("tools design generate")));

        // First generate run
        let written = design::generate::generate(&proj.0, &loaded, None).unwrap();
        assert_eq!(written, vec!["out/Theme.kt", "out/tokens.css"]);
        let css_first = fs::read(proj.path("out/tokens.css")).unwrap();
        let kt_first = fs::read(proj.path("out/Theme.kt")).unwrap();
        assert_eq!(css_first, css_golden);
        assert_eq!(kt_first, kt_golden);

        // Second generate run gives identical bytes
        design::generate::generate(&proj.0, &loaded, None).unwrap();
        assert_eq!(fs::read(proj.path("out/tokens.css")).unwrap(), css_first);
        assert_eq!(fs::read(proj.path("out/Theme.kt")).unwrap(), kt_first);

        // Pristine check passes
        let findings = proj.findings();
        assert!(findings.is_empty(), "{findings:?}");

        // Modified output triggers design/generated-stale
        fs::write(proj.path("out/tokens.css"), "modified\n").unwrap();
        let findings = proj.findings();
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].id, "design/generated-stale");
        assert_eq!(findings[0].file, "out/tokens.css");
    }

    #[test]
    fn generate_severity_override_is_respected() {
        let proj = Copy::of(GENERATE_FIXTURE, "gen-sev");
        proj.replace(
            "tools.toml",
            "require_gaps = false",
            "require_gaps = false\n[design.severity]\n\"design/generated-stale\" = \"warning\"",
        );
        fs::remove_dir_all(proj.path("out")).unwrap();
        let findings = proj.findings();
        assert!(
            findings
                .iter()
                .all(|f| f.id == "design/generated-stale" && f.severity == Severity::Warning),
            "{findings:?}"
        );
    }

    #[test]
    fn generate_is_atomic_and_rejects_invalid_templates_and_paths() {
        let proj = Copy::of(GENERATE_FIXTURE, "gen-atomic");
        fs::remove_dir_all(proj.path("out")).unwrap();
        // Break second template with undefined variable; first output must NOT be written
        fs::write(
            proj.path("templates/Theme.kt.j2"),
            "{{ nonexistent_variable }}\n",
        )
        .unwrap();
        let loaded = proj.design();
        let err = design::generate::generate(&proj.0, &loaded, None).unwrap_err();
        assert!(err.contains("out/Theme.kt"), "{err}");
        assert!(!proj.path("out/tokens.css").exists());
        assert!(!proj.path("out").exists());

        // Missing template
        fs::remove_file(proj.path("templates/Theme.kt.j2")).unwrap();
        assert!(design::generate::generate(&proj.0, &loaded, None).is_err());

        // Unknown --platform and platform with no outputs
        assert!(design::generate::generate(&proj.0, &loaded, Some("ios")).is_err());
        let no_out = Copy::of(GENERATE_FIXTURE, "gen-no-out");
        no_out.replace(
            "tools.toml",
            "[design.platforms.web]",
            "[design.platforms.ios]\nlint_files = [\"templates\"]\n[design.platforms.web]",
        );
        let loaded_no_out = no_out.design();
        assert!(design::generate::generate(&no_out.0, &loaded_no_out, Some("ios")).is_err());

        // Zero platforms with outputs
        let zero_out = ExtractProject::new(
            "gen-zero-out",
            "[design]\ntokens = \"tokens.json\"\nthemes = [\"Dark\"]\nrequire_gaps = false\n",
            "{ \"color\": {} }",
        );
        let loaded_zero = zero_out.design();
        assert!(design::generate::generate(&zero_out.0, &loaded_zero, None).is_err());

        // Missing token status on generated platform
        let bad_status = Copy::of(GENERATE_FIXTURE, "gen-bad-status");
        bad_status.replace(
            "tokens.json",
            "\"status\": \"match\"",
            "\"status\": \"bogus\"",
        );
        let loaded_bad = bad_status.design();
        assert!(design::generate::generate(&bad_status.0, &loaded_bad, None).is_err());
    }

    #[test]
    fn generate_and_check_reject_git_and_escaping_paths() {
        for bad_out in ["../outside.css", ".git/hooks/pre-commit"] {
            let proj = Copy::of(GENERATE_FIXTURE, "gen-bad-out");
            proj.replace(
                "tools.toml",
                "path = \"out/tokens.css\"",
                &format!("path = \"{bad_out}\""),
            );
            let loaded = proj.design();
            assert!(
                design::generate::generate(&proj.0, &loaded, Some("web")).is_err(),
                "expected error for output {bad_out}"
            );
            assert!(
                design::check(&proj.0, &loaded).is_err(),
                "expected check error for output {bad_out}"
            );
        }

        #[cfg(unix)]
        {
            let proj = Copy::of(GENERATE_FIXTURE, "gen-symlink-escape");
            let outside =
                std::env::temp_dir().join(format!("tools-outside-{}", std::process::id()));
            let _ = fs::remove_dir_all(&outside);
            fs::create_dir_all(&outside).unwrap();
            std::os::unix::fs::symlink(&outside, proj.path("escape_link")).unwrap();
            proj.replace(
                "tools.toml",
                "path = \"out/tokens.css\"",
                "path = \"escape_link/nested/tokens.css\"",
            );
            let loaded = proj.design();
            assert!(design::generate::generate(&proj.0, &loaded, Some("web")).is_err());
            assert!(design::check(&proj.0, &loaded).is_err());
            assert!(!outside.join("nested/tokens.css").exists());
            let _ = fs::remove_dir_all(&outside);
        }
    }

    #[test]
    fn platform_with_lint_files_and_outputs_is_not_lint_only() {
        let proj = Copy::of(GENERATE_FIXTURE, "gen-lint-plus-out");
        proj.replace(
            "tools.toml",
            "[design.platforms.web]",
            "[design.platforms.web]\nlint_files = [\"templates\"]",
        );
        proj.replace(
            "tokens.json",
            "\"status\": \"match\"",
            "\"status\": \"bogus\"",
        );
        let findings = proj.findings();
        assert!(
            findings.iter().any(|f| f.id == "design/platform-status"),
            "{findings:?}"
        );
        assert!(
            !findings
                .iter()
                .any(|f| f.id == "design/platform-code-unknown"),
            "{findings:?}"
        );
    }

    #[test]
    fn platform_with_extract_and_template_output_suppresses_target_unknown_but_compares_found() {
        let proj = ExtractProject::new(
            "gen-extract-plus-tmpl",
            r#"
[design]
tokens = "tokens.json"
themes = ["Dark", "Light"]
require_gaps = false

[design.platforms.web.extract]
extractor = "css-custom-properties"
files = ["src/tokens.css"]
themes = { Dark = ":root", Light = "[data-theme=\"light\"]" }

[[design.platforms.web.outputs]]
path = "out/tokens.css"
template = "templates/tokens.css.j2"
"#,
            r##"{
  "color": {
    "color/found": {
      "$value": { "Dark": "#0a0a0a", "Light": "#ffffff" },
      "$extensions": {
        "tools.design": {
          "name": "color/found",
          "platforms": { "web": { "status": "match", "target": "--found" } }
        }
      }
    },
    "color/generated-only": {
      "$value": { "Dark": "#111111", "Light": "#eeeeee" },
      "$extensions": {
        "tools.design": {
          "name": "color/generated-only",
          "platforms": { "web": { "status": "match", "target": "--gen-only" } }
        }
      }
    }
  }
}"##,
        );
        proj.write(
            "src/tokens.css",
            ":root { --found: #999999; }\n[data-theme=\"light\"] { --found: #ffffff; }\n",
        );
        proj.write(
            "templates/tokens.css.j2",
            "{% for k, t in groups.color | items %}{{ t.target }}={{ t.resolved.Dark }};{% endfor %}",
        );
        let loaded = proj.design();
        design::generate::generate(&proj.0, &loaded, None).unwrap();

        let findings = proj.check().unwrap();
        // --gen-only is not in src/tokens.css, but no design/platform-target-unknown
        assert!(
            !findings
                .iter()
                .any(|f| f.id == "design/platform-target-unknown"),
            "{findings:?}"
        );
        // --found IS in src/tokens.css with wrong Dark value (#999999 vs #0a0a0a) -> value mismatch!
        assert!(
            findings
                .iter()
                .any(|f| f.id == "design/platform-value-mismatch"),
            "{findings:?}"
        );
    }

    #[test]
    fn check_stops_early_when_tokens_missing_without_rendering_outputs() {
        let proj = Copy::of(GENERATE_FIXTURE, "gen-missing-tokens");
        fs::remove_file(proj.path("tokens.json")).unwrap();
        fs::remove_file(proj.path("templates/Theme.kt.j2")).unwrap();
        // Should return Ok with design/file-missing (exit 1), NOT Err (exit 2) for missing template
        let findings = proj.findings();
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].id, "design/file-missing");
    }
}

#[cfg(feature = "design")]
mod compose_emitter_tests {
    use super::*;

    const COMPOSE_FIXTURE: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/design/compose-emitter"
    );

    #[test]
    fn compose_emitter_writes_golden_output_deterministically_and_check_passes() {
        let proj = Copy::of(COMPOSE_FIXTURE, "compose-golden");
        let golden = fs::read(proj.path("out/ThemeTokens.kt")).unwrap();

        // Pristine fixture passes check with zero findings
        assert!(proj.findings().is_empty(), "{:?}", proj.findings());

        // Remove output -> check reports design/generated-stale
        fs::remove_file(proj.path("out/ThemeTokens.kt")).unwrap();
        let findings = proj.findings();
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0].id, "design/generated-stale");

        // First generate run matches golden file byte-for-byte
        let loaded = proj.design();
        let written = design::generate::generate(&proj.0, &loaded, None).unwrap();
        assert_eq!(written, vec!["out/ThemeTokens.kt"]);
        let first_bytes = fs::read(proj.path("out/ThemeTokens.kt")).unwrap();
        assert_eq!(first_bytes, golden);

        // Second generate run gives identical bytes
        design::generate::generate(&proj.0, &loaded, None).unwrap();
        let second_bytes = fs::read(proj.path("out/ThemeTokens.kt")).unwrap();
        assert_eq!(first_bytes, second_bytes);

        // Stale committed file triggers design/generated-stale
        fs::write(proj.path("out/ThemeTokens.kt"), "// stale\n").unwrap();
        let findings = proj.findings();
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0].id, "design/generated-stale");
    }

    #[test]
    fn compose_emitter_supports_custom_top_level_var_names() {
        let proj = Copy::of(COMPOSE_FIXTURE, "compose-custom-names");
        fs::write(
            proj.path("tools.toml"),
            r#"
[github.repository]
owner = "example"
name = "compose-app"

[design]
tokens = "tokens.json"
themes = ["Dark", "Light"]
require_gaps = false

[[design.platforms.compose.outputs]]
path = "out/ThemeTokens.kt"
emitter = "compose"
package = "app.gatuno.theme"
typography_name = "GatunoTypography"
color_schemes = { Dark = "NightScheme", Light = "DayScheme" }
"#,
        )
        .unwrap();
        let loaded = proj.design();
        design::generate::generate(&proj.0, &loaded, None).unwrap();
        let generated = fs::read_to_string(proj.path("out/ThemeTokens.kt")).unwrap();
        assert!(generated.contains("package app.gatuno.theme\n"));
        assert!(generated.contains("val NightScheme: ColorScheme = darkColorScheme("));
        assert!(generated.contains("val DayScheme: ColorScheme = lightColorScheme("));
        assert!(generated.contains("val GatunoTypography: Typography = Typography("));
    }

    #[test]
    fn compose_emitter_rejects_invalid_config_options() {
        for bad_toml in [
            // Missing package
            r#"
[design]
tokens = "tokens.json"
themes = ["Dark"]
[[design.platforms.compose.outputs]]
path = "out/Theme.kt"
emitter = "compose"
"#,
            // Invalid package
            r#"
[design]
tokens = "tokens.json"
themes = ["Dark"]
[[design.platforms.compose.outputs]]
path = "out/Theme.kt"
emitter = "compose"
package = "com.123.bad"
"#,
            // Invalid typography_name
            r#"
[design]
tokens = "tokens.json"
themes = ["Dark"]
[[design.platforms.compose.outputs]]
path = "out/Theme.kt"
emitter = "compose"
package = "com.example"
typography_name = "class"
"#,
            // Invalid color_schemes identifier
            r#"
[design]
tokens = "tokens.json"
themes = ["Dark"]
[[design.platforms.compose.outputs]]
path = "out/Theme.kt"
emitter = "compose"
package = "com.example"
color_schemes = { Dark = "1Bad" }
"#,
            // package set on template output
            r#"
[design]
tokens = "tokens.json"
themes = ["Dark"]
[[design.platforms.compose.outputs]]
path = "out/Theme.kt"
template = "t.j2"
package = "com.example"
"#,
        ] {
            let full = format!("[github.repository]\nowner = \"o\"\nname = \"n\"\n{bad_toml}");
            let err = load_from_str(&full)
                .map_err(|e| e.to_string())
                .and_then(|c| c.design().map_err(|e| e.to_string()))
                .unwrap_err();
            assert!(err.contains("invalid output configuration"), "{err}");
        }
    }

    #[test]
    fn compose_emitter_unknown_material_target_fails_check_and_generate() {
        let proj = Copy::of(COMPOSE_FIXTURE, "compose-unknown-material");
        fs::write(
            proj.path("tokens.json"),
            r##"{
  "color": {
    "color/bad": {
      "$value": { "Dark": "#111111", "Light": "#eeeeee" },
      "$extensions": {
        "tools.design": {
          "name": "color/bad",
          "platforms": {
            "compose": { "status": "match", "target": "material.notARole" }
          }
        }
      }
    }
  }
}"##,
        )
        .unwrap();
        fs::remove_file(proj.path("out/ThemeTokens.kt")).unwrap();

        let findings = proj.findings();
        assert!(
            findings
                .iter()
                .any(|f| f.id == "design/emitter-target-unknown" && f.severity == Severity::Error),
            "{findings:?}"
        );
        assert!(
            !findings.iter().any(|f| f.id == "design/generated-stale"),
            "should skip rendering when emitter target is unknown: {findings:?}"
        );

        let loaded = proj.design();
        let err = design::generate::generate(&proj.0, &loaded, None).unwrap_err();
        assert!(err.contains("material.notARole"), "{err}");
        assert!(!proj.path("out/ThemeTokens.kt").exists());
    }

    #[test]
    fn compose_emitter_invalid_radius_identifier_fails_check_and_generate() {
        let proj = Copy::of(COMPOSE_FIXTURE, "compose-bad-radius");
        for bad_target in ["12bad", "material.radiusMd"] {
            fs::write(
                proj.path("tokens.json"),
                &format!(
                    r#"{{
  "radius": {{
    "radius/bad": {{
      "$value": "12px",
      "$extensions": {{
        "tools.design": {{
          "name": "radius/bad",
          "platforms": {{
            "compose": {{ "status": "match", "target": "{bad_target}" }}
          }}
        }}
      }}
    }}
  }}
}}"#
                ),
            )
            .unwrap();
            let findings = proj.findings();
            assert!(
                findings
                    .iter()
                    .any(|f| f.id == "design/emitter-target-unknown"),
                "expected emitter-target-unknown for {bad_target}: {findings:?}"
            );
            let loaded = proj.design();
            assert!(
                design::generate::generate(&proj.0, &loaded, None).is_err(),
                "expected generate error for {bad_target}"
            );
        }
    }

    #[test]
    fn compose_emitter_unhandled_target_on_emitter_only_platform() {
        let proj = Copy::of(COMPOSE_FIXTURE, "compose-unhandled");
        fs::write(
            proj.path("tokens.json"),
            r##"{
  "color": {
    "color/bare": {
      "$value": { "Dark": "#111111", "Light": "#eeeeee" },
      "$extensions": {
        "tools.design": {
          "name": "color/bare",
          "platforms": {
            "compose": { "status": "match", "target": "primary" }
          }
        }
      }
    }
  }
}"##,
        )
        .unwrap();
        let loaded = proj.design();
        // generate succeeds (does not fail on unhandled target, only on emitter-target-unknown)
        design::generate::generate(&proj.0, &loaded, None).unwrap();

        let findings = proj.findings();
        assert!(
            findings
                .iter()
                .any(|f| f.id == "design/emitter-target-unhandled" && f.severity == Severity::Error),
            "{findings:?}"
        );
    }

    #[test]
    fn compose_emitter_target_outside_namespace_left_to_template_output() {
        let proj = Copy::of(COMPOSE_FIXTURE, "compose-plus-template");
        fs::write(
            proj.path("tools.toml"),
            r#"
[github.repository]
owner = "example"
name = "compose-app"

[design]
tokens = "tokens.json"
themes = ["Dark", "Light"]
require_gaps = false

[[design.platforms.compose.outputs]]
path = "out/ThemeTokens.kt"
emitter = "compose"
package = "com.example.theme"

[[design.platforms.compose.outputs]]
path = "out/ExtraColors.kt"
template = "templates/ExtraColors.kt.j2"
"#,
        )
        .unwrap();
        fs::create_dir_all(proj.path("templates")).unwrap();
        fs::write(
            proj.path("templates/ExtraColors.kt.j2"),
            "package com.example.theme\n{% for k, t in groups.color | items %}{% if not (t.target is startingwith('material.')) %}val {{ t.target }} = \"{{ t.resolved.Dark }}\"\n{% endif %}{% endfor %}",
        )
        .unwrap();
        fs::write(
            proj.path("tokens.json"),
            r##"{
  "color": {
    "color/primary": {
      "$value": { "Dark": "#f18522", "Light": "#b65400" },
      "$extensions": {
        "tools.design": {
          "name": "color/primary",
          "platforms": {
            "compose": { "status": "match", "target": "material.primary" }
          }
        }
      }
    },
    "color/custom": {
      "$value": { "Dark": "#123456", "Light": "#654321" },
      "$extensions": {
        "tools.design": {
          "name": "color/custom",
          "platforms": {
            "compose": { "status": "match", "target": "customAccent" }
          }
        }
      }
    }
  }
}"##,
        )
        .unwrap();
        let loaded = proj.design();
        design::generate::generate(&proj.0, &loaded, None).unwrap();

        let findings = proj.findings();
        assert!(findings.is_empty(), "{findings:?}");

        let theme_kt = fs::read_to_string(proj.path("out/ThemeTokens.kt")).unwrap();
        assert!(theme_kt.contains("primary = Color(0xFFF18522)"));
        assert!(!theme_kt.contains("customAccent"));

        let extra_kt = fs::read_to_string(proj.path("out/ExtraColors.kt")).unwrap();
        assert!(extra_kt.contains("val customAccent = \"#123456\""));
    }

    #[test]
    fn compose_emitter_target_outside_namespace_resolved_by_extraction_has_no_finding() {
        let proj = ExtractProject::new(
            "compose-plus-extract",
            r#"
[design]
tokens = "tokens.json"
themes = ["Dark", "Light"]
require_gaps = false

[design.platforms.compose.extract]
extractor = "pattern"
files = ["src/ExtraColors.kt"]
pattern = '(?m)// (?P<theme>Dark|Light)\s*\n\s*val (?P<name>[A-Za-z0-9_]+) = Color\((?P<value>0x[0-9A-Fa-f]{6,8})\)'

[[design.platforms.compose.outputs]]
path = "out/ThemeTokens.kt"
emitter = "compose"
package = "com.example.theme"
"#,
            r##"{
  "color": {
    "color/primary": {
      "$value": { "Dark": "#f18522", "Light": "#b65400" },
      "$extensions": {
        "tools.design": {
          "name": "color/primary",
          "platforms": {
            "compose": { "status": "match", "target": "material.primary" }
          }
        }
      }
    },
    "color/custom": {
      "$value": { "Dark": "#123456", "Light": "#654321" },
      "$extensions": {
        "tools.design": {
          "name": "color/custom",
          "platforms": {
            "compose": { "status": "match", "target": "customAccent" }
          }
        }
      }
    }
  }
}"##,
        );
        proj.write(
            "src/ExtraColors.kt",
            "// Dark\nval customAccent = Color(0xFF123456)\n// Light\nval customAccent = Color(0xFF654321)\n",
        );
        let loaded = proj.design();
        design::generate::generate(&proj.0, &loaded, None).unwrap();

        let findings = proj.check().unwrap();
        assert!(findings.is_empty(), "{findings:?}");
    }
}

mod constraints {
    use super::*;

    fn load_design(toml: &str) -> Result<Design, String> {
        let full = format!("[github.repository]\nowner = \"o\"\nname = \"n\"\n{toml}");
        let cfg = load_from_str(&full).map_err(|e| e.to_string())?;
        cfg.design()
            .map_err(|e| e.to_string())
            .map(|opt| opt.expect("has [design]"))
    }

    fn base_tokens() -> &'static str {
        r##"{
  "color": {
    "color/primary": {
      "$value": { "Dark": "#112233", "Light": "#abcdef" },
      "$extensions": {
        "tools.design": {
          "name": "color/primary",
          "platforms": { "web": { "status": "match", "target": "--primary" } }
        }
      }
    }
  },
  "sizes": {
    "size/rail": {
      "$value": "80px",
      "$extensions": {
        "tools.design": {
          "name": "size/rail",
          "platforms": { "web": { "status": "match", "target": "--size-rail" } }
        }
      }
    },
    "size/breakpoint-medium": {
      "$value": "600px",
      "$extensions": {
        "tools.design": {
          "name": "size/breakpoint-medium",
          "platforms": { "web": { "status": "match", "target": "--bp-medium" } }
        }
      }
    }
  },
  "spacing": {
    "spacing/auto": {
      "$value": "auto",
      "$extensions": {
        "tools.design": {
          "name": "spacing/auto",
          "platforms": { "web": { "status": "match", "target": "--space-auto" } }
        }
      }
    }
  }
}"##
    }

    fn base_toml(extra: &str) -> String {
        format!(
            r#"
[design]
tokens = "tokens.json"
themes = ["Dark", "Light"]
require_gaps = false

[design.groups.sizes]
kind = "number"

[design.platforms.web]
lint_files = ["src"]

{extra}
"#
        )
    }

    fn make_project(name: &str, toml: &str, tokens: &str) -> ExtractProject {
        let proj = ExtractProject::new(name, toml, tokens);
        proj.write("src/main.rs", "");
        proj
    }

    #[test]
    fn gatuno_copy_with_rail_and_breakpoint_constraints_passes() {
        let copy = Copy::of(GATUNO, "constraints-gatuno");
        let toml_path = copy.path("tools.toml");
        let mut toml = fs::read_to_string(&toml_path).expect("read tools.toml");
        toml.push_str(
            r#"
[[design.constraints]]
assert = 'tokens["size/rail"] < tokens["size/breakpoint-medium"]'
message = "the navigation rail must be narrower than the medium breakpoint"

[[design.constraints]]
assert = 'tokens["size/rail"] + 8.0 < tokens["size/breakpoint-medium"]'
message = "the navigation rail plus margin must fit inside the medium breakpoint"
"#,
        );
        fs::write(&toml_path, toml).expect("write tools.toml");
        assert_eq!(copy.findings(), vec![]);
    }

    #[test]
    fn violated_constraint_reports_error_with_message() {
        let proj = make_project(
            "constraint-violated",
            &base_toml(
                r#"
[[design.constraints]]
assert = 'tokens["size/rail"] > tokens["size/breakpoint-medium"]'
message = "rail must be wider than medium breakpoint"
"#,
            ),
            base_tokens(),
        );
        let findings = proj.check().unwrap();
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0].id, "design/constraint-violated");
        assert_eq!(findings[0].severity, Severity::Error);
        assert_eq!(
            findings[0].message,
            "rail must be wider than medium breakpoint"
        );
    }

    #[test]
    fn unknown_tokens_report_one_finding_per_key_in_sorted_order() {
        let proj = make_project(
            "constraint-unknown-token",
            &base_toml(
                r#"
[[design.constraints]]
assert = 'tokens["size/zeta"] < tokens["size/alpha"]'
message = "should not evaluate"
"#,
            ),
            base_tokens(),
        );
        let findings = proj.check().unwrap();
        assert_eq!(findings.len(), 2, "{findings:?}");
        assert_eq!(findings[0].id, "design/constraint-unknown-token");
        assert!(findings[0].message.contains("size/alpha"), "{findings:?}");
        assert_eq!(findings[1].id, "design/constraint-unknown-token");
        assert!(findings[1].message.contains("size/zeta"), "{findings:?}");
    }

    #[test]
    fn non_numeric_tokens_report_unknown_token_finding() {
        let proj = make_project(
            "constraint-non-numeric",
            &base_toml(
                r#"
[[design.constraints]]
assert = 'tokens["color/primary"] < tokens["spacing/auto"]'
message = "should not evaluate"
"#,
            ),
            base_tokens(),
        );
        let findings = proj.check().unwrap();
        assert_eq!(findings.len(), 2, "{findings:?}");
        assert_eq!(findings[0].id, "design/constraint-unknown-token");
        assert!(
            findings[0].message.contains("color/primary"),
            "{findings:?}"
        );
        assert_eq!(findings[1].id, "design/constraint-unknown-token");
        assert!(findings[1].message.contains("spacing/auto"), "{findings:?}");
    }

    #[test]
    fn invalid_cel_syntax_or_empty_fields_fail_at_config_load() {
        for bad in [
            r#"[[design.constraints]]
assert = ""
message = "msg""#,
            r#"[[design.constraints]]
assert = 'tokens["size/rail"] > 0.0'
message = "   ""#,
            r#"[[design.constraints]]
assert = 'tokens["size/rail"] <'
message = "bad syntax""#,
            r#"[[design.constraints]]
assert = 'other["size/rail"] < 100.0'
message = "unknown ident""#,
        ] {
            let err = load_design(&base_toml(bad)).unwrap_err();
            assert!(err.contains("constraint 0"), "{bad}: {err}");
        }
    }

    #[test]
    fn computed_key_and_non_literal_tokens_uses_fail_at_config_load() {
        for bad_assert in [
            r#"tokens["size/" + "rail"] < 100.0"#,
            r#"tokens.size() > 0"#,
            r#""size/rail" in tokens"#,
            r#"tokens.name == "x""#,
            r#"tokens[0] < 100.0"#,
        ] {
            let toml = base_toml(&format!(
                "[[design.constraints]]\nassert = '{bad_assert}'\nmessage = \"bad tokens use\"\n"
            ));
            let err = load_design(&toml).unwrap_err();
            assert!(err.contains("tokens"), "{bad_assert}: {err}");
        }
    }

    #[test]
    fn non_boolean_return_and_evaluation_errors_exit_2() {
        let non_bool = make_project(
            "constraint-non-bool",
            &base_toml(
                r#"
[[design.constraints]]
assert = 'tokens["size/rail"] + 1.0'
message = "not a bool"
"#,
            ),
            base_tokens(),
        );
        let err = non_bool.check().unwrap_err();
        assert!(err.contains("boolean"), "{err}");

        let helper_eval_err = make_project(
            "constraint-helper-eval",
            &base_toml(
                r#"
[[design.constraints]]
assert = 'release("v1") == "v1"'
message = "workflow helper not available"
"#,
            ),
            base_tokens(),
        );
        assert!(helper_eval_err.check().is_err());

        let div_zero = make_project(
            "constraint-div-zero",
            &base_toml(
                r#"
[[design.constraints]]
assert = '(1 / 0) == 0'
message = "division by zero"
"#,
            ),
            base_tokens(),
        );
        assert!(div_zero.check().is_err());
    }

    #[test]
    fn differs_overrides_are_evaluated_per_platform_and_theme_and_missing_is_skipped() {
        let tokens = r##"{
  "sizes": {
    "size/rail": {
      "$value": "80px",
      "$extensions": {
        "tools.design": {
          "name": "size/rail",
          "platforms": {
            "web": {
              "status": "differs",
              "target": "--size-rail",
              "code": { "Dark": "700px", "Light": "80px" }
            },
            "mobile": {
              "status": "missing"
            }
          }
        }
      }
    },
    "size/breakpoint-medium": {
      "$value": "600px",
      "$extensions": {
        "tools.design": {
          "name": "size/breakpoint-medium",
          "platforms": {
            "web": { "status": "match", "target": "--bp-medium" },
            "mobile": { "status": "match", "target": "--bp-medium" }
          }
        }
      }
    }
  }
}"##;
        let toml = r#"
[design]
tokens = "tokens.json"
themes = ["Dark", "Light"]
require_gaps = false

[design.groups.sizes]
kind = "number"

[design.platforms.web]
lint_files = ["src"]

[design.platforms.mobile]
lint_files = ["src"]

[[design.constraints]]
assert = 'tokens["size/rail"] < tokens["size/breakpoint-medium"]'
message = "rail must be narrower than medium breakpoint"
"#;
        let proj = make_project("constraint-differs", toml, tokens);
        let findings = proj.check().unwrap();
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0].id, "design/constraint-violated");
        assert!(
            findings[0].message.contains("platform `web`, theme `Dark`"),
            "{findings:?}"
        );
    }

    #[test]
    fn severity_overrides_apply_to_both_constraint_findings() {
        let proj = make_project(
            "constraint-severity",
            &base_toml(
                r#"
[[design.constraints]]
assert = 'tokens["size/rail"] > tokens["size/breakpoint-medium"]'
message = "violated"

[[design.constraints]]
assert = 'tokens["size/missing"] > 0.0'
message = "unknown"

[design.severity]
"design/constraint-violated" = "warning"
"design/constraint-unknown-token" = "warning"
"#,
            ),
            base_tokens(),
        );
        let findings = proj.check().unwrap();
        assert_eq!(findings.len(), 2, "{findings:?}");
        assert!(findings.iter().all(|f| f.severity == Severity::Warning));
    }
}
