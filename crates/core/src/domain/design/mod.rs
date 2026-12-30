//! The design linter's rules: the `[design]` settings, the token model, the checks over the
//! files they name, and the rule catalogue the lint adapters consume.
//!
//! This layer imports only `std`: it never reads a file and never sees JSON or TOML. The adapters
//! in [`crate::adapters::design`] read the files and build the [`Sources`] a check runs over.

mod check;
pub mod compose;
mod finding;
mod rules;
mod token;

use std::collections::BTreeMap;

pub use check::{
    DuplicateConstant, ExtractedPlatform, GeneratedOutput, Sources, check, check_generated, is_hex,
};
pub use finding::{Finding, Severity};
pub use rules::{ATOMS_LOCATION, NO_RAW_COLOR, TAP_TARGET_MIN};
pub use rules::{Catalogue, Param, Rule, catalogue};
pub use token::{Group, Mapping, Token, TokenSet, Value};

/// The `[design]` settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Design {
    /// The token file, relative to `tools.toml`.
    pub tokens: String,
    /// The themes every color token has a value for.
    pub themes: Vec<String>,
    /// Documents that must mention every token and every gap.
    pub docs: Vec<String>,
    /// The product context file that must exist.
    pub product: Option<String>,
    /// The surface files, when checked.
    pub surfaces: Option<Surfaces>,
    /// Token groups beyond the built-in `color`, `typography`, `radius`, `spacing` and `effects`.
    pub groups: Vec<ExtraGroup>,
    /// The platforms tokens map onto, by name.
    pub platforms: BTreeMap<String, Platform>,
    /// Whether a token's design name must equal its key.
    pub name_matches_key: bool,
    /// Whether the token file must list at least one gap.
    pub require_gaps: bool,
    /// The parameters of the lint rules the adapters run.
    pub lint: Lint,
    /// Checked-in copies of `tools design rules --format json` that must stay current.
    pub rules_copies: Vec<String>,
    /// Declared constraints between design tokens (`[[design.constraints]]`).
    pub constraints: Vec<Constraint>,
    /// Severity overrides of the `design check` findings, by finding id.
    pub severities: BTreeMap<String, Severity>,
}

/// A declared constraint between design tokens (`[[design.constraints]]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Constraint {
    /// The CEL expression over `tokens["<key>"]`.
    pub assert: String,
    /// The error message reported when the expression evaluates to `false`.
    pub message: String,
}

/// `[design.surfaces]`: one file per screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Surfaces {
    /// The directory of the surface files, relative to `tools.toml`.
    pub dir: String,
    /// The surfaces that must exist, by file stem; any other file is unexpected.
    pub required: Vec<String>,
    /// The `## ` sections every surface has.
    pub sections: Vec<String>,
    /// The section whose `- `token`` lines must name known tokens.
    pub tokens_section: String,
    /// What that section says instead of listing tokens when the surface is not designed.
    pub not_designed: String,
}

/// What a token group holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupKind {
    /// A hex color per mode.
    Color,
    /// A positive number.
    Number,
}

/// A configured token group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtraGroup {
    /// The key of the group in the token file.
    pub name: String,
    /// What its tokens hold.
    pub kind: GroupKind,
    /// The modes a color token has a value for; the themes when empty.
    pub modes: Vec<String>,
    /// The design collection its tokens belong to, when checked.
    pub collection: Option<String>,
    /// Token keys the group must have.
    pub required: Vec<String>,
}

/// A platform tokens map onto.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Platform {
    /// CSS files whose color literals the quoted `code` values must appear in.
    pub css_files: Vec<String>,
    /// Rust files or directories a lint adapter (such as the iced one) checks; they must exist.
    pub rust_files: Vec<String>,
    /// Source files or directories a lint adapter checks; they must exist.
    pub lint_files: Vec<String>,
    /// Optional constant extraction configuration for verifying mappings against platform sources.
    pub extract: Option<Extract>,
    /// Generated theme outputs declared under `[[design.platforms.<name>.outputs]]`.
    pub outputs: Vec<Output>,
}

/// A generated output file declared under `[[design.platforms.<name>.outputs]]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    /// Destination path relative to `tools.toml`.
    pub path: String,
    /// How the output is produced.
    pub kind: OutputKind,
}

/// Configuration for the built-in Compose Material 3 emitter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComposeOptions {
    /// Kotlin package declaration (e.g. `com.example.theme`).
    pub package: String,
    /// Top-level `Typography` variable name (default `"AppTypography"`).
    pub typography_name: String,
    /// Optional per-theme `ColorScheme` variable name overrides (default `<Theme>ColorScheme`).
    pub color_schemes: BTreeMap<String, String>,
}

/// How a platform output is produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutputKind {
    /// A MiniJinja template file relative to `tools.toml`.
    Template(String),
    /// The built-in Compose Material 3 emitter.
    Compose(ComposeOptions),
}

/// `[design.platforms.<name>.extract]`: how platform constants are extracted for mapping checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Extract {
    /// Which extractor reads the platform's source files.
    pub extractor: Extractor,
    /// Source files to extract from (used by `css-custom-properties` and `pattern` with `theme`
    /// capture group).
    pub files: Vec<String>,
    /// Regular expression with `name` and `value` (and optionally `theme`) named capture groups.
    pub pattern: Option<String>,
    /// How extracted constants map to themes.
    pub themes: ExtractThemes,
}

/// The supported constant extractors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Extractor {
    /// `--name: value` declarations inside selector blocks.
    CssCustomProperties,
    /// Regular expression with `name` and `value` (and optionally `theme`) named capture groups.
    Pattern,
}

/// How extracted constants are grouped by theme.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExtractThemes {
    /// `css-custom-properties`: `Theme -> CSS selector`.
    Selectors(BTreeMap<String, String>),
    /// `pattern`: `Theme -> source files`.
    Files(BTreeMap<String, Vec<String>>),
    /// `pattern` with a `theme` capture group over top-level `files`.
    Capture,
}

impl Platform {
    /// A platform that declares only lint sources (`lint_files` or `rust_files`) is checked by a
    /// lint adapter and nothing else: its tokens need no mapping status.
    #[must_use]
    pub fn lint_only(&self) -> bool {
        self.css_files.is_empty()
            && self.extract.is_none()
            && self.outputs.is_empty()
            && (!self.lint_files.is_empty() || !self.rust_files.is_empty())
    }

    /// Whether this platform declares at least one template output.
    #[must_use]
    pub fn has_template_output(&self) -> bool {
        self.outputs
            .iter()
            .any(|output| matches!(output.kind, OutputKind::Template(_)))
    }

    /// Whether this platform declares at least one built-in emitter output.
    #[must_use]
    pub fn has_emitter_output(&self) -> bool {
        self.outputs
            .iter()
            .any(|output| matches!(output.kind, OutputKind::Compose(_)))
    }
}

/// The parameters of the lint rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lint {
    /// The smallest tap target, in logical pixels.
    pub tap_target_min: u32,
    /// Where atomic components live.
    pub atoms_dir: Option<String>,
    /// Paths where raw colors are allowed, because they define the theme.
    pub theme_layer: Vec<String>,
    /// Paths where font literals are allowed, because they define the typography.
    pub typography_layer: Vec<String>,
    /// The smallest body text size the anti-pattern preset allows, in pixels.
    pub body_font_min: u32,
    /// Whether the opt-in anti-pattern preset (`[design.rules] preset = "anti-patterns"`) is on.
    pub anti_patterns: bool,
    /// Severity overrides of the lint rules, by rule id.
    pub severities: BTreeMap<String, Severity>,
}

impl Default for Lint {
    fn default() -> Self {
        Self {
            tap_target_min: 44,
            atoms_dir: None,
            theme_layer: Vec::new(),
            typography_layer: Vec::new(),
            body_font_min: 16,
            anti_patterns: false,
            severities: BTreeMap::new(),
        }
    }
}

/// Why a `[design]` setting is invalid.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DesignError {
    /// A required list or path is empty.
    #[error("`{0}` must not be empty")]
    Empty(&'static str),
    /// `[design.groups]` redeclares a built-in group.
    #[error("`{0}` is a built-in group; declare only extra groups under [design.groups]")]
    BuiltinGroup(String),
    /// `[design.rules]` names a preset that does not exist.
    #[error("`{0}` is not a rule preset; the only one is `anti-patterns`")]
    UnknownPreset(String),
    /// `[design.platforms.<name>.extract]` names an unknown extractor.
    #[error(
        "platform `{platform}`: unknown extractor `{extractor}`; expected `css-custom-properties` or `pattern`"
    )]
    UnknownExtractor {
        /// The platform name.
        platform: String,
        /// The invalid extractor string.
        extractor: String,
    },
    /// `[design.platforms.<name>.extract].pattern` is not a valid regular expression.
    #[error("platform `{platform}`: invalid extract pattern: {reason}")]
    InvalidPattern {
        /// The platform name.
        platform: String,
        /// Why `Regex::new` failed.
        reason: String,
    },
    /// `[design.platforms.<name>.extract]` has an invalid combination of fields.
    #[error("platform `{platform}`: invalid extract configuration: {reason}")]
    InvalidExtract {
        /// The platform name.
        platform: String,
        /// What is wrong.
        reason: String,
    },
    /// `[[design.platforms.<name>.outputs]]` has an invalid entry.
    #[error("platform `{platform}`: invalid output configuration: {reason}")]
    InvalidOutput {
        /// The platform name.
        platform: String,
        /// What is wrong.
        reason: String,
    },
    /// Two `[[design.platforms.<name>.outputs]]` entries declare the same `path`.
    #[error("duplicate output path `{path}` in [design.platforms]")]
    DuplicateOutputPath {
        /// The duplicated path.
        path: String,
    },
    /// `[[design.platforms.<name>.outputs]]` names an unknown built-in emitter.
    #[error("platform `{platform}`: unknown emitter `{emitter}`; expected `compose`")]
    UnknownEmitter {
        /// The platform name.
        platform: String,
        /// The unknown emitter name.
        emitter: String,
    },
    /// `[[design.constraints]]` has an invalid entry.
    #[error("constraint {index}: {reason}")]
    InvalidConstraint {
        /// 0-based index in `[[design.constraints]]`.
        index: usize,
        /// What is wrong.
        reason: String,
    },
}
