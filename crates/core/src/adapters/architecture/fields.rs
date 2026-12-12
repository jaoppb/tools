//! Struct rules: a field count limit, no `pub` fields, and in the modelled layers no primitive
//! field and no collection mixed with other fields in a multi-field struct.

use syn::{ItemStruct, PathSegment, Type, Visibility};

use super::{SourceFile, Workspace};
use crate::domain::architecture::{Architecture, Location, Rule, Violation};

const PRIMITIVES: [&str; 21] = [
    "String", "str", "bool", "char", "i8", "i16", "i32", "i64", "i128", "isize", "u8", "u16",
    "u32", "u64", "u128", "usize", "f32", "f64", "PathBuf", "Path", "OsString",
];
const WRAPPERS: [&str; 3] = ["Option", "Vec", "Box"];
const COLLECTIONS: [&str; 6] = [
    "Vec", "VecDeque", "HashMap", "BTreeMap", "HashSet", "BTreeSet",
];
const SERDE_DERIVES: [&str; 2] = ["Serialize", "Deserialize"];

/// Applies the field count, public field, primitive field and collection field rules to
/// production code.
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
    let structs = source.structs();
    structs
        .into_iter()
        .flat_map(|item| struct_violations(source, item, settings))
        .collect()
}

fn struct_violations(
    source: &SourceFile,
    item: &ItemStruct,
    settings: &Architecture,
) -> Vec<Violation> {
    let location = Location::new(source.path(), item.ident.span().start().line);
    let modelled = settings.is_modelled(source.path()) && item.fields.len() > 1;
    let findings = [
        count_finding(item, &location, settings.max_fields()),
        primitive_finding(item, &location).filter(|_| modelled),
        collection_finding(item, &location).filter(|_| modelled),
        public_finding(
            settings.exempts_wire_structs(source.path()),
            item,
            &location,
        ),
    ];
    findings.into_iter().flatten().collect()
}

fn count_finding(item: &ItemStruct, location: &Location, max: usize) -> Option<Violation> {
    let count = item.fields.len();
    let message = format!("struct {} has {count} fields (max {max})", item.ident);
    let violation = Violation::new(Rule::StructFields, location.clone(), message);
    (count > max).then_some(violation)
}

fn primitive_finding(item: &ItemStruct, location: &Location) -> Option<Violation> {
    let field = item.fields.iter().find(|field| is_primitive(&field.ty))?;
    let name = field
        .ident
        .as_ref()
        .map_or_else(String::new, ToString::to_string);
    let message = format!(
        "field {name} of {} is a primitive; wrap it in a value object",
        item.ident
    );
    Some(Violation::new(
        Rule::PrimitiveField,
        location.clone(),
        message,
    ))
}

fn collection_finding(item: &ItemStruct, location: &Location) -> Option<Violation> {
    let mixes = item.fields.iter().any(|field| is_collection(&field.ty));
    let message = format!(
        "struct {} mixes a collection with other fields; make the collection its own type",
        item.ident
    );
    let violation = Violation::new(Rule::CollectionField, location.clone(), message);
    mixes.then_some(violation)
}

/// Fields are private. The one exception is a serde-derived struct of a wire layer, which only
/// mirrors a file format.
fn public_finding(wire_layer: bool, item: &ItemStruct, location: &Location) -> Option<Violation> {
    if wire_layer && derives_serde(item) {
        return None;
    }
    let exposed = item.fields.iter().any(|field| is_exposed(&field.vis));
    let message = format!(
        "struct {} has a public field; keep fields private",
        item.ident
    );
    let violation = Violation::new(Rule::PubField, location.clone(), message);
    exposed.then_some(violation)
}

const fn is_exposed(visibility: &Visibility) -> bool {
    !matches!(visibility, Visibility::Inherited)
}

fn derives_serde(item: &ItemStruct) -> bool {
    let derives = item
        .attrs
        .iter()
        .filter(|attribute| attribute.path().is_ident("derive"));
    derives
        .filter_map(|attribute| derived_names(attribute).ok())
        .flatten()
        .any(|name| SERDE_DERIVES.contains(&name.as_str()))
}

fn derived_names(attribute: &syn::Attribute) -> syn::Result<Vec<String>> {
    let mut names = Vec::new();
    attribute.parse_nested_meta(|meta| {
        let last = meta
            .path
            .segments
            .last()
            .map(|segment| segment.ident.to_string());
        names.extend(last);
        Ok(())
    })?;
    Ok(names)
}

fn last_segment(field_type: &Type) -> Option<&PathSegment> {
    match field_type {
        Type::Path(path) => path.path.segments.last(),
        _ => None,
    }
}

fn is_primitive(field_type: &Type) -> bool {
    if let Type::Reference(reference) = field_type {
        return is_primitive(&reference.elem);
    }
    let Some(segment) = last_segment(field_type) else {
        return false;
    };
    let name = segment.ident.to_string();
    PRIMITIVES.contains(&name.as_str())
        || WRAPPERS.contains(&name.as_str()) && generic_types(segment).any(is_primitive)
}

fn generic_types(segment: &PathSegment) -> impl Iterator<Item = &Type> {
    let arguments = match &segment.arguments {
        syn::PathArguments::AngleBracketed(arguments) => Some(arguments),
        _ => None,
    };
    arguments
        .into_iter()
        .flat_map(|arguments| arguments.args.iter())
        .filter_map(as_type)
}

const fn as_type(argument: &syn::GenericArgument) -> Option<&Type> {
    match argument {
        syn::GenericArgument::Type(field_type) => Some(field_type),
        _ => None,
    }
}

fn is_collection(field_type: &Type) -> bool {
    match field_type {
        Type::Slice(_) | Type::Array(_) => true,
        Type::Reference(reference) => is_collection(&reference.elem),
        _ => last_segment(field_type)
            .is_some_and(|segment| COLLECTIONS.contains(&segment.ident.to_string().as_str())),
    }
}
