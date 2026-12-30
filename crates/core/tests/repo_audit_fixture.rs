use std::path::Path;

use tools_core::config::load_from_path;

#[test]
fn repo_audit_fixture_labels_match_root_tools_toml() {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("crates/core has workspace root two levels up");

    let root_config = load_from_path(&repo_root.join("tools.toml")).expect("load root tools.toml");
    let fixture_config = load_from_path(&repo_root.join(".github/repo-audit-fixture/tools.toml"))
        .expect("load .github/repo-audit-fixture/tools.toml");

    let root_spec = root_config
        .spec_for("tools")
        .expect("resolve tools spec from root tools.toml");
    let fixture_spec = fixture_config
        .spec_for("tools")
        .expect("resolve tools spec from fixture tools.toml");

    assert_eq!(
        fixture_spec.labels, root_spec.labels,
        ".github/repo-audit-fixture/tools.toml [github.labels] must match tools.toml"
    );
    assert!(
        fixture_config.label_docs().is_empty(),
        ".github/repo-audit-fixture/tools.toml must not declare [github.labels].docs"
    );
}
