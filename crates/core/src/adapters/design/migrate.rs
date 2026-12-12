//! Converts a legacy Impeccable `design.json` into the DTCG token file, once.
//!
//! The legacy shape keeps a `figma` block, per-theme `values`, a `flutter` mapping and the gaps
//! beside the tokens. The result keeps the design name, collection, values and gaps, maps a
//! color's `figma.cssVar` onto the `web` platform, and drops the rest (listed as warnings).

use serde_json::{Map, Value as Json, json};

use super::tokens::EXTENSION;

/// The result of a migration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Migrated {
    /// The DTCG token file, ready to write.
    pub tokens: String,
    /// What the conversion dropped or could not map.
    pub warnings: Vec<String>,
    /// The `[design]` settings the converted file needs in `tools.toml`.
    pub snippet: String,
}

/// The legacy top-level groups that become DTCG groups, with their DTCG `$type`.
const GROUPS: [(&str, &str); 5] = [
    ("colors", "color"),
    ("typography", "typography"),
    ("radius", "dimension"),
    ("spacing", "dimension"),
    ("effects", "shadow"),
];

/// Converts the text of a legacy `design.json`.
///
/// # Errors
///
/// Returns what is wrong when the text is not a JSON object.
pub fn migrate(legacy: &str) -> Result<Migrated, String> {
    let root: Json = serde_json::from_str(legacy).map_err(|error| error.to_string())?;
    let Json::Object(root) = root else {
        return Err("the legacy file must be a JSON object".to_owned());
    };
    let mut out = Map::new();
    let mut warnings = Vec::new();
    let mut flutter = 0_usize;
    let mut snippet = String::from("[design]\n");
    if let Some(themes) = root.get("themes").and_then(Json::as_array) {
        let names: Vec<String> = themes
            .iter()
            .filter_map(Json::as_str)
            .map(|theme| format!("{theme:?}"))
            .collect();
        snippet.push_str(&format!("themes = [{}]\n", names.join(", ")));
    }
    for (legacy_name, kind) in GROUPS {
        if let Some(Json::Object(tokens)) = root.get(legacy_name) {
            let name = if legacy_name == "colors" {
                "color"
            } else {
                legacy_name
            };
            out.insert(
                name.to_owned(),
                group(tokens, kind, legacy_name, &mut flutter),
            );
        }
    }
    if let Some(reader) = root.get("readerThemes") {
        let tokens = reader.get("tokens").and_then(Json::as_object);
        if let Some(tokens) = tokens {
            out.insert(
                "readerThemes".to_owned(),
                group(tokens, "color", "colors", &mut flutter),
            );
            let modes: Vec<String> = reader
                .get("modes")
                .and_then(Json::as_array)
                .map(|modes| {
                    modes
                        .iter()
                        .filter_map(Json::as_str)
                        .map(|mode| format!("{mode:?}"))
                        .collect()
                })
                .unwrap_or_default();
            snippet.push_str(&format!(
                "\n[design.groups.readerThemes]\nkind = \"color\"\nmodes = [{}]\n{}",
                modes.join(", "),
                collection_line(tokens)
            ));
        }
    }
    if let Some(Json::Object(tokens)) = root.get("sizes") {
        out.insert(
            "sizes".to_owned(),
            group(tokens, "dimension", "sizes", &mut flutter),
        );
        let keys: Vec<String> = tokens.keys().map(|key| format!("{key:?}")).collect();
        snippet.push_str(&format!(
            "\n[design.groups.sizes]\nkind = \"number\"\nrequired = [{}]\n{}",
            keys.join(", "),
            collection_line(tokens)
        ));
    }
    let gaps: Vec<Json> = root
        .get("gaps")
        .and_then(Json::as_array)
        .map(|gaps| {
            gaps.iter()
                .map(|gap| json!({ "id": gap.get("id"), "summary": gap.get("summary") }))
                .collect()
        })
        .unwrap_or_default();
    out.insert(
        "$extensions".to_owned(),
        json!({ EXTENSION: { "gaps": gaps } }),
    );
    out.insert(
        "$description".to_owned(),
        json!("Design tokens (W3C DTCG), converted by `tools design migrate`."),
    );
    let kept = ["themes", "gaps", "readerThemes", "sizes"];
    let dropped: Vec<&str> = root
        .keys()
        .map(String::as_str)
        .filter(|key| {
            !kept.contains(key) && !GROUPS.iter().any(|(legacy_name, _)| legacy_name == key)
        })
        .collect();
    if !dropped.is_empty() {
        warnings.push(format!(
            "dropped top-level data with no DTCG equivalent: {}",
            dropped.join(", ")
        ));
    }
    if flutter > 0 {
        warnings.push(format!(
            "dropped the flutter mapping of {flutter} token(s); Flutter is not supported"
        ));
    }
    snippet.push_str("\n[design.platforms.web]\ncss_files = []\n");
    let mut tokens = serde_json::to_string_pretty(&Json::Object(out)).map_err(|e| e.to_string())?;
    tokens.push('\n');
    Ok(Migrated {
        tokens,
        warnings,
        snippet,
    })
}

fn collection_line(tokens: &Map<String, Json>) -> String {
    tokens
        .values()
        .find_map(|token| token.pointer("/figma/collection").and_then(Json::as_str))
        .map_or_else(String::new, |collection| {
            format!("collection = {collection:?}\n")
        })
}

fn group(tokens: &Map<String, Json>, kind: &str, shape: &str, flutter: &mut usize) -> Json {
    let mut out = Map::new();
    out.insert("$type".to_owned(), json!(kind));
    for (key, token) in tokens {
        if token.get("flutter").is_some() {
            *flutter += 1;
        }
        let mut converted = Map::new();
        if let Some(value) = value_of(token, shape) {
            converted.insert("$value".to_owned(), value);
        }
        converted.insert("$extensions".to_owned(), json!({ EXTENSION: own(token) }));
        out.insert(key.clone(), Json::Object(converted));
    }
    Json::Object(out)
}

/// The `$value` of a legacy token, by what its group holds.
fn value_of(token: &Json, shape: &str) -> Option<Json> {
    match shape {
        "colors" => token.get("values").cloned(),
        "typography" => {
            let mut fields = Map::new();
            let copy = [
                ("family", "fontFamily"),
                ("style", "fontStyle"),
                ("weight", "fontWeight"),
                ("size", "fontSize"),
                ("letterSpacingPercent", "letterSpacing"),
            ];
            for (from, to) in copy {
                if let Some(value) = token.get(from) {
                    fields.insert(to.to_owned(), value.clone());
                }
            }
            if let Some(percent) = token.get("lineHeightPercent").and_then(Json::as_f64) {
                fields.insert("lineHeight".to_owned(), json!(percent / 100.0));
            }
            Some(Json::Object(fields))
        }
        "effects" => token.get("effects").cloned(),
        _ => token.get("value").map(|value| {
            value
                .as_f64()
                .map_or_else(|| value.clone(), |number| json!(format!("{number}px")))
        }),
    }
}

/// The `$extensions."tools.design"` of a legacy token: its design name and collection, and the
/// web mapping its `cssVar` gives it.
fn own(token: &Json) -> Json {
    let mut own = Map::new();
    if let Some(name) = token.pointer("/figma/name") {
        own.insert("name".to_owned(), name.clone());
    }
    if let Some(collection) = token.pointer("/figma/collection") {
        own.insert("collection".to_owned(), collection.clone());
    }
    let web = token
        .pointer("/figma/cssVar")
        .and_then(Json::as_str)
        .map_or_else(
            || json!({ "status": "missing" }),
            |target| json!({ "status": "match", "target": target }),
        );
    own.insert("platforms".to_owned(), json!({ "web": web }));
    Json::Object(own)
}

#[cfg(test)]
mod tests {
    use super::migrate;

    const LEGACY: &str = r##"{
      "themes": ["Dark"],
      "colors": { "color/a": {
        "figma": { "name": "color/a", "cssVar": "--a", "collection": "C" },
        "values": { "Dark": "#000000" },
        "flutter": { "status": "match", "target": "x" } } },
      "typography": { "T": { "figma": { "name": "T" }, "family": "F", "weight": 400, "size": 12, "lineHeightPercent": 150 } },
      "sizes": { "size/rail": { "figma": { "name": "size/rail", "collection": "S" }, "value": 80 } },
      "gaps": [ { "id": "g", "summary": "s" } ],
      "components": {}
    }"##;

    #[test]
    fn values_names_css_vars_and_gaps_survive_and_flutter_is_reported() {
        let out = migrate(LEGACY).expect("migrates");
        let tokens: serde_json::Value = serde_json::from_str(&out.tokens).expect("json");
        let color = &tokens["color"]["color/a"];
        assert_eq!(color["$value"]["Dark"], "#000000");
        let own = &color["$extensions"]["tools.design"];
        assert_eq!(own["name"], "color/a");
        assert_eq!(own["platforms"]["web"]["target"], "--a");
        assert_eq!(tokens["typography"]["T"]["$value"]["lineHeight"], 1.5);
        assert_eq!(tokens["sizes"]["size/rail"]["$value"], "80px");
        assert_eq!(tokens["$extensions"]["tools.design"]["gaps"][0]["id"], "g");
        assert!(
            out.warnings
                .iter()
                .any(|w| w.contains("flutter mapping of 1"))
        );
        assert!(out.warnings.iter().any(|w| w.contains("components")));
        assert!(out.snippet.contains("themes = [\"Dark\"]"));
        assert!(out.snippet.contains("[design.groups.sizes]"));
    }

    #[test]
    fn something_that_is_not_an_object_is_refused() {
        assert!(migrate("[]").is_err());
    }
}
