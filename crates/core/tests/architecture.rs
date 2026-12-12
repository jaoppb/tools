//! Each rule fails on its failing fixture and passes on its passing one. Fixtures are `.txt` files
//! under `tests/fixtures/architecture`, so neither cargo nor the checker scans them as code.
#![cfg(feature = "architecture")]

use tools_core::adapters::architecture::{Manifest, SourceFile, Workspace, check, run_all};
use tools_core::config::load_from_str;
use tools_core::domain::architecture::{Architecture, Rule};

const BASE: &str = "[github.repository]\nowner = \"o\"\nname = \"n\"\n";
const LAYERS: &str = r#"
modelled_layers = ["domain"]
wire_layers = ["adapters"]

[[architecture.layers]]
name = "domain"
paths = ["crates/*/src/domain/**"]

[[architecture.layers]]
name = "adapters"
paths = ["crates/*/src/adapters/**"]
"#;
const DOMAIN: &str = "crates/app/src/domain/example.rs";
const ADAPTERS: &str = "crates/app/src/adapters/example.rs";

fn settings(extra: &str) -> Architecture {
    let text = format!("{BASE}[architecture]\n{extra}{LAYERS}");
    load_from_str(&text)
        .unwrap()
        .architecture()
        .unwrap()
        .unwrap()
}

fn fixture(name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/architecture")
        .join(name);
    std::fs::read_to_string(path).unwrap()
}

fn rules_of(settings: &Architecture, path: &str, name: &str) -> Vec<Rule> {
    let source = SourceFile::parse(path, fixture(name)).unwrap();
    run_all(&Workspace::new(vec![source], Vec::new()), settings).rules()
}

fn rules_in(path: &str, name: &str) -> Vec<Rule> {
    rules_of(&settings(""), path, name)
}

fn manifest_rules(path: &str, name: &str) -> Vec<Rule> {
    let manifest = Manifest::parse(path, &fixture(name)).unwrap();
    run_all(&Workspace::new(Vec::new(), vec![manifest]), &settings("")).rules()
}

fn fails(name: &str, expected: Rule) {
    assert_eq!(rules_in(DOMAIN, name), vec![expected], "fixture {name}");
}

fn passes(name: &str) {
    assert_eq!(rules_in(DOMAIN, name), Vec::new(), "fixture {name}");
}

#[test]
fn struct_fields_follow_the_configured_limit() {
    fails("five_fields.rs.txt", Rule::StructFields);
    passes("four_fields.rs.txt");
    let strict = settings("max_fields = 3\n");
    assert_eq!(
        rules_of(&strict, DOMAIN, "four_fields.rs.txt"),
        vec![Rule::StructFields]
    );
}

#[test]
fn primitive_fields_are_rejected_beside_other_fields_in_modelled_layers() {
    fails("primitive_field.rs.txt", Rule::PrimitiveField);
    fails("option_primitive_field.rs.txt", Rule::PrimitiveField);
    passes("newtypes.rs.txt");
    passes("single_primitive.rs.txt");
    assert_eq!(
        rules_in(ADAPTERS, "primitive_field.rs.txt"),
        Vec::new(),
        "adapters are not modelled"
    );
}

#[test]
fn collections_stand_alone_in_modelled_layers() {
    fails("collection_field.rs.txt", Rule::CollectionField);
    passes("collection_newtype.rs.txt");
    assert_eq!(rules_in(ADAPTERS, "collection_field.rs.txt"), Vec::new());
}

#[test]
fn fields_are_private_except_wire_structs_of_a_wire_layer() {
    fails("pub_field.rs.txt", Rule::PubField);
    fails("pub_crate_field.rs.txt", Rule::PubField);
    passes("private_fields.rs.txt");
    assert_eq!(rules_in(DOMAIN, "wire_struct.rs.txt"), vec![Rule::PubField]);
    assert_eq!(rules_in(ADAPTERS, "wire_struct.rs.txt"), Vec::new());
    assert_eq!(rules_in(ADAPTERS, "pub_field.rs.txt"), vec![Rule::PubField]);
}

#[test]
fn files_follow_the_configured_line_limit() {
    assert_eq!(rules_in(DOMAIN, "long.rs.txt"), vec![Rule::FileSize]);
    passes("limit.rs.txt");
    let loose = settings("max_file_lines = 300\n");
    assert_eq!(rules_of(&loose, DOMAIN, "long.rs.txt"), Vec::new());
}

#[test]
fn tuples_are_rejected_in_signatures_aliases_and_fields() {
    fails("tuple_param.rs.txt", Rule::TupleSignature);
    fails("tuple_pattern_param.rs.txt", Rule::TupleSignature);
    fails("tuple_return.rs.txt", Rule::TupleSignature);
    fails("tuple_nested.rs.txt", Rule::TupleSignature);
    fails("tuple_alias.rs.txt", Rule::TupleAlias);
    fails("tuple_field.rs.txt", Rule::TupleField);
    passes("tuples_allowed.rs.txt");
}

#[test]
fn bag_names_follow_the_configured_suffixes() {
    fails("bag_name.rs.txt", Rule::BagName);
    passes("bag_name_ok.rs.txt");
    let custom = settings("bag_suffixes = [\"Check\"]\n");
    assert_eq!(rules_of(&custom, DOMAIN, "bag_name.rs.txt"), Vec::new());
    assert_eq!(
        rules_of(&custom, DOMAIN, "bag_name_ok.rs.txt"),
        vec![Rule::BagName]
    );
}

#[test]
fn shape_rules_skip_files_outside_production() {
    let test_file = "crates/app/tests/example.rs";
    assert_eq!(rules_in(test_file, "five_fields.rs.txt"), Vec::new());
    assert_eq!(rules_in(test_file, "tuple_param.rs.txt"), Vec::new());
    assert_eq!(rules_in(test_file, "bag_name.rs.txt"), Vec::new());
}

#[test]
fn test_modules_are_exempt_from_the_shape_rules() {
    passes("test_module_exempt.rs.txt");
}

#[test]
fn lint_exceptions_are_rejected_in_every_form_and_every_file() {
    for name in [
        "outer_allow.rs.txt",
        "outer_expect.rs.txt",
        "inner_allow.rs.txt",
        "cfg_attr_allow.rs.txt",
        "arch_lint_allow.rs.txt",
    ] {
        fails(name, Rule::LintException);
    }
    passes("cfg_attr_condition_allow.rs.txt");
    passes("clean_attributes.rs.txt");
    let test_file = "crates/app/tests/example.rs";
    assert_eq!(
        rules_in(test_file, "outer_allow.rs.txt"),
        vec![Rule::LintException]
    );
}

#[test]
fn suppression_comments_are_rejected() {
    fails("suppression_comment.rs.txt", Rule::SuppressionComment);
    fails("suppression_trailing.rs.txt", Rule::SuppressionComment);
    passes("comment_ok.rs.txt");
}

#[test]
fn crates_declare_dependencies_through_the_workspace() {
    let member = "crates/app/Cargo.toml";
    for name in [
        "crate_dependency.toml.txt",
        "crate_dev_dependency.toml.txt",
        "crate_target_dependency.toml.txt",
    ] {
        assert_eq!(
            manifest_rules(member, name),
            vec![Rule::ManifestDependency],
            "fixture {name}"
        );
    }
    assert_eq!(
        manifest_rules(member, "crate_workspace_dependency.toml.txt"),
        Vec::new()
    );
}

#[test]
fn workspace_dependencies_pin_exact_versions() {
    for name in [
        "root_loose_version.toml.txt",
        "root_loose_table.toml.txt",
        "root_git.toml.txt",
    ] {
        assert_eq!(
            manifest_rules("Cargo.toml", name),
            vec![Rule::ManifestVersion],
            "fixture {name}"
        );
    }
    assert_eq!(
        manifest_rules("Cargo.toml", "root_exact_versions.toml.txt"),
        Vec::new()
    );
}

#[test]
fn a_disabled_rule_reports_nothing() {
    let off = settings("disable = [\"bag-name\", \"manifest-version\"]\n");
    assert_eq!(rules_of(&off, DOMAIN, "bag_name.rs.txt"), Vec::new());
    let manifest = Manifest::parse("Cargo.toml", &fixture("root_loose_version.toml.txt")).unwrap();
    let workspace = Workspace::new(Vec::new(), vec![manifest]);
    assert_eq!(run_all(&workspace, &off).rules(), Vec::new());
}

#[test]
fn an_unknown_rule_or_layer_is_rejected_at_load() {
    let unknown_rule = format!("{BASE}[architecture]\ndisable = [\"nope\"]\n");
    assert!(load_from_str(&unknown_rule).is_err());
    let unknown_layer = format!("{BASE}[architecture]\nmodelled_layers = [\"ghost\"]\n");
    assert!(load_from_str(&unknown_layer).is_err());
    let unknown_key = format!("{BASE}[architecture]\nmax_lines = 1\n");
    assert!(load_from_str(&unknown_key).is_err());
}

#[test]
fn the_defaults_match_the_shared_rules() {
    let defaults = load_from_str(&format!("{BASE}[architecture]\n"))
        .unwrap()
        .architecture()
        .unwrap()
        .unwrap();
    assert_eq!(defaults.max_fields(), 4);
    assert_eq!(defaults.max_file_lines(), 250);
    assert_eq!(
        defaults.bag_suffixes(),
        ["Args", "Params", "Dto", "Data", "Info", "Bag"]
    );
    assert!(Rule::ALL.into_iter().all(|rule| defaults.enabled(rule)));
}

#[test]
fn a_file_without_the_table_has_no_settings() {
    assert_eq!(load_from_str(BASE).unwrap().architecture(), Ok(None));
}

#[test]
fn a_workspace_on_disk_is_walked_and_fixtures_are_skipped() {
    let root = std::env::temp_dir().join(format!("tools-architecture-{}", std::process::id()));
    let src = root.join("crates/app/src");
    let skipped = root.join("crates/app/fixtures");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::create_dir_all(&skipped).unwrap();
    std::fs::write(root.join("Cargo.toml"), "[workspace]\n").unwrap();
    std::fs::write(src.join("lib.rs"), fixture("bag_name.rs.txt")).unwrap();
    std::fs::write(skipped.join("broken.rs"), "not rust at all {{{").unwrap();
    let report = check(&root, &settings("")).unwrap();
    std::fs::remove_dir_all(&root).unwrap();
    assert_eq!(report.rules(), vec![Rule::BagName]);
    assert!(
        report
            .to_string()
            .starts_with("crates/app/src/lib.rs:1 [bag-name]")
    );
}
