//! Contract for the built-in Compose Material 3 emitter: known Material 3 roles and
//! typography slots, Kotlin identifier validation, and token target classification.

/// Prefix for Material 3 colour roles and typography slots in `platforms.<name>.target`.
pub const MATERIAL_NAMESPACE: &str = "material.";

/// Full list of Material 3 `ColorScheme` role names in `androidx.compose.material3`.
pub const MATERIAL_COLOR_ROLES: [&str; 36] = [
    "primary",
    "onPrimary",
    "primaryContainer",
    "onPrimaryContainer",
    "inversePrimary",
    "secondary",
    "onSecondary",
    "secondaryContainer",
    "onSecondaryContainer",
    "tertiary",
    "onTertiary",
    "tertiaryContainer",
    "onTertiaryContainer",
    "background",
    "onBackground",
    "surface",
    "onSurface",
    "surfaceVariant",
    "onSurfaceVariant",
    "surfaceTint",
    "inverseSurface",
    "inverseOnSurface",
    "error",
    "onError",
    "errorContainer",
    "onErrorContainer",
    "outline",
    "outlineVariant",
    "scrim",
    "surfaceBright",
    "surfaceDim",
    "surfaceContainer",
    "surfaceContainerLow",
    "surfaceContainerLowest",
    "surfaceContainerHigh",
    "surfaceContainerHighest",
];

/// Full list of Material 3 `Typography` slot names in `androidx.compose.material3`.
pub const MATERIAL_TYPOGRAPHY_SLOTS: [&str; 15] = [
    "displayLarge",
    "displayMedium",
    "displaySmall",
    "headlineLarge",
    "headlineMedium",
    "headlineSmall",
    "titleLarge",
    "titleMedium",
    "titleSmall",
    "bodyLarge",
    "bodyMedium",
    "bodySmall",
    "labelLarge",
    "labelMedium",
    "labelSmall",
];

const KOTLIN_HARD_KEYWORDS: [&str; 28] = [
    "as",
    "break",
    "class",
    "continue",
    "do",
    "else",
    "false",
    "for",
    "fun",
    "if",
    "in",
    "interface",
    "is",
    "null",
    "object",
    "package",
    "return",
    "super",
    "this",
    "throw",
    "true",
    "try",
    "typealias",
    "typeof",
    "val",
    "var",
    "when",
    "while",
];

/// How the Compose emitter classifies a non-`missing` token's `target`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComposeTarget<'a> {
    /// `material.<role>` on a `color` token.
    ColorRole(&'a str),
    /// `material.<slot>` on a `typography` token.
    TypographySlot(&'a str),
    /// A valid Kotlin identifier outside `material.` on a `radius` or `spacing` token.
    DimensionConst(&'a str),
    /// Invalid target in the emitter's domain (`design/emitter-target-unknown`).
    Unknown(&'static str),
    /// Valid outside the emitter's domain; left to `extract` or a template (`design/emitter-target-unhandled` if neither covers it).
    Unhandled,
}

/// Classifies `target` for a token in `group` for the Compose emitter.
#[must_use]
pub fn classify_target<'a>(group: &str, target: &'a str) -> ComposeTarget<'a> {
    match group {
        "color" => match target.strip_prefix(MATERIAL_NAMESPACE) {
            Some(role) if MATERIAL_COLOR_ROLES.contains(&role) => ComposeTarget::ColorRole(role),
            Some(_) => ComposeTarget::Unknown("unknown Material 3 color role"),
            None => ComposeTarget::Unhandled,
        },
        "typography" => match target.strip_prefix(MATERIAL_NAMESPACE) {
            Some(slot) if MATERIAL_TYPOGRAPHY_SLOTS.contains(&slot) => {
                ComposeTarget::TypographySlot(slot)
            }
            Some(_) => ComposeTarget::Unknown("unknown Material 3 typography slot"),
            None => ComposeTarget::Unhandled,
        },
        "radius" | "spacing" => {
            if target.starts_with(MATERIAL_NAMESPACE) {
                ComposeTarget::Unknown("radius and spacing targets must be outside `material.`")
            } else if !is_kotlin_identifier(target) {
                ComposeTarget::Unknown(
                    "radius and spacing targets must be valid Kotlin identifiers",
                )
            } else {
                ComposeTarget::DimensionConst(target)
            }
        }
        _ => {
            if target.starts_with(MATERIAL_NAMESPACE) {
                ComposeTarget::Unknown(
                    "`material.` targets are only valid on `color` and `typography`",
                )
            } else {
                ComposeTarget::Unhandled
            }
        }
    }
}

/// Returns `true` if `name` is a valid ASCII Kotlin identifier and not a hard keyword.
#[must_use]
pub fn is_kotlin_identifier(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return false;
    }
    !KOTLIN_HARD_KEYWORDS.contains(&name)
}

/// Returns `true` if `pkg` is a dot-separated sequence of valid Kotlin identifiers.
#[must_use]
pub fn is_kotlin_package(pkg: &str) -> bool {
    !pkg.is_empty() && pkg.split('.').all(is_kotlin_identifier)
}
