//! `tools --version` and `-V`.

use tools::cli::parse;

fn output(flag: &str) -> String {
    let error =
        parse(["tools", flag].map(str::to_owned)).expect_err("a version request is not a run");
    assert_eq!(error.exit_code(), 0);
    error.to_string()
}

#[test]
fn short_flag_prints_only_the_version() {
    assert_eq!(
        output("-V").trim(),
        format!("tools {}", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn long_flag_prints_the_version_first_then_the_build_metadata() {
    let text = output("--version");
    let mut lines = text.lines();
    assert_eq!(
        lines.next(),
        Some(format!("tools {}", env!("CARGO_PKG_VERSION")).as_str())
    );
    let rest: Vec<&str> = lines.collect();
    assert!(rest[0].starts_with("commit: "), "{rest:?}");
    assert!(rest[1].starts_with("target: "), "{rest:?}");
    assert!(rest[2].starts_with("features: "), "{rest:?}");
}

#[cfg(feature = "release")]
#[test]
fn the_features_line_lists_the_release_group() {
    let text = output("--version");
    let features = text
        .lines()
        .find_map(|line| line.strip_prefix("features: "))
        .expect("a features line");
    assert!(
        features.split(", ").any(|feature| feature == "release"),
        "{features}"
    );
}
