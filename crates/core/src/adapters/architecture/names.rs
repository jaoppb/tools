//! Struct names say what the thing is: no bag suffix such as `Args`, `Params` or `Dto`.

use super::{SourceFile, Workspace};
use crate::domain::architecture::{Architecture, Location, Rule, Violation};

/// Rejects structs named with a bag suffix in production code.
pub fn check(workspace: &Workspace, settings: &Architecture) -> Vec<Violation> {
    let production = workspace
        .sources()
        .iter()
        .filter(|source| settings.is_production(source.path()));
    production
        .flat_map(|source| violations_in(source, settings))
        .collect()
}

fn violations_in(source: &SourceFile, settings: &Architecture) -> Vec<Violation> {
    source
        .structs()
        .into_iter()
        .filter_map(|item| finding(source, &item.ident, settings))
        .collect()
}

fn finding(source: &SourceFile, ident: &syn::Ident, settings: &Architecture) -> Option<Violation> {
    let name = ident.to_string();
    let suffix = settings
        .bag_suffixes()
        .iter()
        .find(|suffix| name.ends_with(suffix.as_str()))?;
    let location = Location::new(source.path(), ident.span().start().line);
    let message = format!("struct {name} ends in {suffix}; name what the thing is");
    Some(Violation::new(Rule::BagName, location, message))
}
