//! The token file, as the checks see it.

use std::collections::BTreeMap;

/// A token's value, reduced to what the checks look at.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// An object of fields (one text per theme or mode for a color, one per property for a text
    /// style); a field that is not text is kept as its JSON text.
    Map(BTreeMap<String, String>),
    /// A number, `None` when the value is not one; the text is what the file says.
    Number(Option<f64>, String),
    /// Any other value; the checks do not look at it.
    Other,
}

/// How a token maps onto a platform.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Mapping {
    /// `match`, `differs` or `missing`; `None` when absent.
    pub status: Option<String>,
    /// The platform name of the token, such as a CSS custom property.
    pub target: Option<String>,
    /// The implementation value for each theme where it differs from the design.
    pub code: BTreeMap<String, Option<String>>,
}

/// One token.
#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    /// The key in its group.
    pub key: String,
    /// The design source name, when the file has one.
    pub name: Option<String>,
    /// The design collection, when the file has one.
    pub collection: Option<String>,
    /// The value.
    pub value: Value,
    /// The mapping on each platform the file has one for.
    pub platforms: BTreeMap<String, Mapping>,
    /// The 1-based line of the key in the file.
    pub line: usize,
}

/// A group of tokens.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    /// The key of the group in the file.
    pub name: String,
    /// Its tokens, in file order.
    pub tokens: Vec<Token>,
}

/// The whole token file.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TokenSet {
    /// The groups, in file order.
    pub groups: Vec<Group>,
    /// The ids of the documented gaps.
    pub gaps: Vec<String>,
}

impl TokenSet {
    /// The group called `name`.
    #[must_use]
    pub fn group(&self, name: &str) -> Option<&Group> {
        self.groups.iter().find(|group| group.name == name)
    }

    /// Every token key of every group.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.groups
            .iter()
            .flat_map(|group| group.tokens.iter().map(|token| token.key.as_str()))
    }
}
