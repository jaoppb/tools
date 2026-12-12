//! What a check reports: the broken [`Rule`], where, and the [`Report`] of them all.

use std::fmt;

/// The rules the checks enforce; the kebab-case [`name`](Rule::name) is what `disable` lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rule {
    /// A struct has more fields than allowed.
    StructFields,
    /// A multi-field struct in a modelled layer has a primitive field.
    PrimitiveField,
    /// A multi-field struct in a modelled layer mixes a collection with other fields.
    CollectionField,
    /// A struct field is `pub` or `pub(...)`.
    PubField,
    /// A source file is over the line limit.
    FileSize,
    /// A function signature holds a tuple.
    TupleSignature,
    /// A type alias holds a tuple.
    TupleAlias,
    /// A struct field holds a tuple.
    TupleField,
    /// A struct is named with a bag suffix.
    BagName,
    /// An `allow` or `expect` attribute.
    LintException,
    /// An arch-lint suppression comment.
    SuppressionComment,
    /// A dependency is declared outside `[workspace.dependencies]`.
    ManifestDependency,
    /// A workspace dependency version is not exact.
    ManifestVersion,
}

impl Rule {
    /// Every rule.
    pub const ALL: [Self; 13] = [
        Self::StructFields,
        Self::PrimitiveField,
        Self::CollectionField,
        Self::PubField,
        Self::FileSize,
        Self::TupleSignature,
        Self::TupleAlias,
        Self::TupleField,
        Self::BagName,
        Self::LintException,
        Self::SuppressionComment,
        Self::ManifestDependency,
        Self::ManifestVersion,
    ];

    /// The kebab-case name used in reports and in `disable`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::StructFields => "struct-fields",
            Self::PrimitiveField => "primitive-field",
            Self::CollectionField => "collection-field",
            Self::PubField => "pub-field",
            Self::FileSize => "file-size",
            Self::TupleSignature => "tuple-signature",
            Self::TupleAlias => "tuple-alias",
            Self::TupleField => "tuple-field",
            Self::BagName => "bag-name",
            Self::LintException => "lint-exception",
            Self::SuppressionComment => "suppression-comment",
            Self::ManifestDependency => "manifest-dependency",
            Self::ManifestVersion => "manifest-version",
        }
    }

    /// The rule called `name`, `None` when there is none.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|rule| rule.name() == name)
    }
}

/// A file (relative to the root, `/`-separated) and a line of it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Location {
    path: String,
    line: usize,
}

impl Location {
    /// Line `line` of `path`.
    #[must_use]
    pub fn new(path: impl Into<String>, line: usize) -> Self {
        Self {
            path: path.into(),
            line,
        }
    }
}

impl fmt::Display for Location {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}:{}", self.path, self.line)
    }
}

/// One broken rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    rule: Rule,
    location: Location,
    message: String,
}

impl Violation {
    /// A violation of `rule` at `location`.
    #[must_use]
    pub fn new(rule: Rule, location: Location, message: impl Into<String>) -> Self {
        Self {
            rule,
            location,
            message: message.into(),
        }
    }

    /// The broken rule.
    #[must_use]
    pub const fn rule(&self) -> Rule {
        self.rule
    }
}

impl fmt::Display for Violation {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{} [{}] {}",
            self.location,
            self.rule.name(),
            self.message
        )
    }
}

/// Every violation found, sorted by location and rule.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report(Vec<Violation>);

impl Report {
    /// A report of `violations`.
    #[must_use]
    pub fn new(mut violations: Vec<Violation>) -> Self {
        violations
            .sort_by(|left, right| (&left.location, left.rule).cmp(&(&right.location, right.rule)));
        Self(violations)
    }

    /// Whether nothing is broken.
    #[must_use]
    pub const fn is_clean(&self) -> bool {
        self.0.is_empty()
    }

    /// How many violations there are.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether the report is empty (alias of [`is_clean`](Self::is_clean)).
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The rules broken, in report order, with repeats.
    #[must_use]
    pub fn rules(&self) -> Vec<Rule> {
        self.0.iter().map(Violation::rule).collect()
    }
}

impl fmt::Display for Report {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0
            .iter()
            .try_for_each(|violation| writeln!(formatter, "{violation}"))
    }
}
