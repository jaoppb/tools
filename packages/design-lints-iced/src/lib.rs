#![feature(rustc_private)]
#![warn(unused_extern_crates)]

//! Dylint lints that enforce the design rule catalogue (`tools design rules`) on code that uses
//! [iced](https://iced.rs). The rule ids, severities and parameters come from the checked-in copy
//! of the catalogue, exactly as the web ESLint and Stylelint plugins read it, so one `tools.toml`
//! configures every toolkit. `design/missing-semantics`, `no-gradient-text`,
//! `no-side-stripe-border` and `no-bounce-easing` have no iced counterpart and are not checked.

extern crate rustc_ast;
extern crate rustc_errors;
extern crate rustc_hir;
extern crate rustc_lint;
extern crate rustc_middle;
extern crate rustc_session;
extern crate rustc_span;

mod catalogue;
mod color;
mod detect;

use std::collections::HashSet;
use std::path::PathBuf;

use rustc_errors::{Diag, DiagDecorator};
use rustc_hir::Expr;
use rustc_lint::{LateContext, LateLintPass, Lint, LintContext, LintStore};
use rustc_session::Session;
use rustc_span::Span;

use catalogue::{Catalogue, Config, Severity};

dylint_linting::dylint_library!();

rustc_lint::declare_lint! {
    /// Reports a finding of a catalogue rule whose severity is `error`.
    pub DESIGN_ICED_ERROR,
    Deny,
    "a design rule of the catalogue that is an error"
}

rustc_lint::declare_lint! {
    /// Reports a finding of a catalogue rule whose severity is `warning`.
    pub DESIGN_ICED_WARNING,
    Warn,
    "a design rule of the catalogue that is a warning"
}

/// Registers the lints; a catalogue that cannot be read stops the compilation with its reason.
#[unsafe(no_mangle)]
pub fn register_lints(sess: &Session, store: &mut LintStore) {
    dylint_linting::init_config(sess);
    let config: Config = dylint_linting::config_or_default(env!("CARGO_PKG_NAME"));
    let manifest_dir = std::env::var_os("CARGO_MANIFEST_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_default();
    match Catalogue::load(&config, &manifest_dir) {
        Ok(catalogue) => {
            store.register_lints(&[DESIGN_ICED_ERROR, DESIGN_ICED_WARNING]);
            store.register_late_lint_pass(Box::new(move |_| {
                Box::new(DesignIced::new(catalogue.clone()))
            }));
        }
        Err(message) => {
            sess.dcx().fatal(format!("design_iced: {message}"));
        }
    }
}

/// One finding, before it is reported.
pub(crate) struct Found {
    pub rule: &'static str,
    pub span: Span,
    pub message: String,
    pub hint: String,
}

struct DesignIced {
    catalogue: Catalogue,
    allowed: HashSet<String>,
    reported: HashSet<(&'static str, Span)>,
}

rustc_lint::impl_lint_pass!(DesignIced => [DESIGN_ICED_ERROR, DESIGN_ICED_WARNING]);

impl DesignIced {
    fn new(catalogue: Catalogue) -> Self {
        let allowed = catalogue.allowed_colors().into_iter().collect();
        Self {
            catalogue,
            allowed,
            reported: HashSet::new(),
        }
    }
}

impl<'tcx> LateLintPass<'tcx> for DesignIced {
    fn check_expr(&mut self, cx: &LateContext<'tcx>, expr: &'tcx Expr<'tcx>) {
        for found in detect::expression(cx, &self.catalogue, &self.allowed, expr) {
            let Some(rule) = self.catalogue.rule(found.rule) else {
                continue;
            };
            if !self.reported.insert((found.rule, found.span)) {
                continue;
            }
            let lint: &'static Lint = match rule.severity {
                Severity::Error => DESIGN_ICED_ERROR,
                Severity::Warning => DESIGN_ICED_WARNING,
            };
            cx.opt_span_lint(
                lint,
                Some(found.span),
                DiagDecorator(|diag: &mut Diag<'_>| {
                    diag.primary_message(format!("{}: {}", found.rule, found.message));
                    diag.help(found.hint);
                }),
            );
        }
    }
}

/// The fixture project: a catalogue, the iced stub the lints resolve types against, and the files
/// under `ui/` with the findings they must produce (`.stderr`).
#[cfg(test)]
const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../crates/core/tests/fixtures/design/iced"
);

#[test]
fn ui() {
    // The stub is built here, with the compiler running the tests, so no dependency is needed.
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/ui-stub");
    std::fs::create_dir_all(&out).expect("creates the stub directory");
    let built = std::process::Command::new("rustc")
        .args([
            "--crate-type",
            "rlib",
            "--crate-name",
            "iced",
            "--edition",
            "2024",
            "--cap-lints",
            "allow",
        ])
        .arg("--out-dir")
        .arg(&out)
        .arg(format!("{FIXTURE}/stub/src/lib.rs"))
        .status()
        .expect("runs rustc");
    assert!(built.success(), "the iced stub does not compile");
    dylint_testing::ui::Test::src_base(env!("CARGO_PKG_NAME"), format!("{FIXTURE}/ui"))
        .rustc_flags([
            "--edition=2024".to_owned(),
            "--extern".to_owned(),
            format!("iced={}", out.join("libiced.rlib").display()),
        ])
        .dylint_toml(format!(
            "[design_iced]\nrules = \"rules.json\"\nroot = \"{FIXTURE}\"\n"
        ))
        .run();
}
