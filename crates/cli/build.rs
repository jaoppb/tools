//! Exposes the build metadata `tools --version` prints: the short git commit, the target triple
//! and the enabled cargo features. Anything unavailable (no git, no `.git`, as in a Nix build)
//! reads `unknown`; the build never fails over it.

use std::process::Command;

const FEATURES: [&str; 9] = [
    "agents",
    "issues",
    "repo",
    "project",
    "changelog",
    "actions",
    "release",
    "design",
    "architecture",
];

fn main() {
    let commit = Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| "unknown".to_owned());
    let target = std::env::var("TARGET").unwrap_or_else(|_| "unknown".to_owned());
    let enabled: Vec<&str> = FEATURES
        .into_iter()
        .filter(|name| std::env::var_os(format!("CARGO_FEATURE_{}", name.to_uppercase())).is_some())
        .collect();
    let features = if enabled.is_empty() {
        "none".to_owned()
    } else {
        enabled.join(", ")
    };
    println!("cargo:rustc-env=TOOLS_BUILD_COMMIT={commit}");
    println!("cargo:rustc-env=TOOLS_BUILD_TARGET={target}");
    println!("cargo:rustc-env=TOOLS_BUILD_FEATURES={features}");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../../.git/HEAD");
}
