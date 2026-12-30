//! Reads the DTCG token file into the model the checks run over.
//!
//! The file is a W3C Design Tokens document: each top-level key that does not start with `$` is a
//! group, each key in a group that does not start with `$` is a token with a `$value`. The
//! design source name and the platform mappings live under `$extensions."tools.design"`.

use std::collections::BTreeMap;

use serde_json::Value as Json;

use crate::domain::design::{Group, Mapping, Token, TokenSet, Value};

/// The key under `$extensions` that holds what this tool adds to DTCG.
pub const EXTENSION: &str = "tools.design";

/// Parses the token file.
///
/// # Errors
///
/// Returns what is wrong when the text is not JSON or not an object of groups.
pub fn parse(text: &str) -> Result<TokenSet, String> {
    let root: Json = serde_json::from_str(text).map_err(|error| error.to_string())?;
    let Json::Object(root) = root else {
        return Err("the token file must be a JSON object".to_owned());
    };
    let mut set = TokenSet::default();
    for (name, body) in &root {
        if name == "$extensions" {
            set.gaps = gaps(body);
            continue;
        }
        if name.starts_with('$') {
            continue;
        }
        let Json::Object(body) = body else {
            return Err(format!("group `{name}` must be an object"));
        };
        let group_line = line_of(text, name, 0);
        let offset = text
            .lines()
            .take(group_line.saturating_sub(1))
            .map(|line| line.len() + 1)
            .sum();
        let tokens = body
            .iter()
            .filter(|(key, value)| !key.starts_with('$') && value.is_object())
            .map(|(key, value)| token(key, value, line_of(text, key, offset)))
            .collect();
        set.groups.push(Group {
            name: name.clone(),
            tokens,
        });
    }
    Ok(set)
}

/// The 1-based line of the first `"key"` at or after byte `from`, 1 when there is none.
fn line_of(text: &str, key: &str, from: usize) -> usize {
    let quoted = Json::String(key.to_owned()).to_string();
    let start = from.min(text.len());
    text[start..]
        .find(&quoted)
        .map_or(1, |at| text[..start + at].matches('\n').count() + 1)
}

fn gaps(extensions: &Json) -> Vec<String> {
    extensions
        .get(EXTENSION)
        .and_then(|own| own.get("gaps"))
        .and_then(Json::as_array)
        .map(|gaps| {
            gaps.iter()
                .filter_map(|gap| gap.get("id").and_then(Json::as_str).map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

fn token(key: &str, body: &Json, line: usize) -> Token {
    let own = body.get("$extensions").and_then(|ext| ext.get(EXTENSION));
    let text = |field: &str| {
        own.and_then(|own| own.get(field))
            .and_then(Json::as_str)
            .map(str::to_owned)
    };
    let platforms = own
        .and_then(|own| own.get("platforms"))
        .and_then(Json::as_object)
        .map(|platforms| {
            platforms
                .iter()
                .map(|(name, mapping)| (name.clone(), mapping_of(mapping)))
                .collect()
        })
        .unwrap_or_default();
    Token {
        key: key.to_owned(),
        name: text("name"),
        collection: text("collection"),
        value: body.get("$value").map_or(Value::Other, value_of),
        platforms,
        line,
    }
}

fn mapping_of(mapping: &Json) -> Mapping {
    let string = |field: &str| mapping.get(field).and_then(Json::as_str).map(str::to_owned);
    Mapping {
        status: string("status"),
        target: string("target"),
        code: mapping
            .get("code")
            .and_then(Json::as_object)
            .map(|code| {
                code.iter()
                    .map(|(theme, value)| (theme.clone(), value.as_str().map(str::to_owned)))
                    .collect()
            })
            .unwrap_or_default(),
    }
}

fn value_of(value: &Json) -> Value {
    match value {
        Json::Object(fields) => Value::Map(
            fields
                .iter()
                .map(|(name, field)| (name.clone(), stringify(field)))
                .collect::<BTreeMap<_, _>>(),
        ),
        Json::Number(number) => Value::Number(number.as_f64(), number.to_string()),
        Json::String(text) => Value::Number(leading_number(text), text.clone()),
        _ => Value::Other,
    }
}

fn stringify(value: &Json) -> String {
    value
        .as_str()
        .map_or_else(|| value.to_string(), str::to_owned)
}

/// The number a text like `600px` or `1.5` starts with.
pub(crate) fn leading_number(text: &str) -> Option<f64> {
    let end = text
        .find(|character: char| !(character.is_ascii_digit() || character == '.'))
        .unwrap_or(text.len());
    text[..end].parse().ok()
}

#[cfg(test)]
mod tests {
    use super::parse;
    use crate::domain::design::Value;

    const FILE: &str = r##"{
  "$description": "x",
  "$extensions": { "tools.design": { "gaps": [ { "id": "g1" } ] } },
  "color": {
    "$type": "color",
    "color/a": {
      "$value": { "Dark": "#000000" },
      "$extensions": { "tools.design": { "name": "color/a", "platforms": { "web": { "status": "match", "target": "--a", "code": { "Dark": "#111111" } } } } }
    }
  },
  "sizes": { "size/rail": { "$value": "80px" } }
}"##;

    #[test]
    fn a_token_carries_its_value_mapping_gap_and_line() {
        let set = parse(FILE).expect("parses");
        assert_eq!(set.gaps, vec!["g1"]);
        let color = &set.group("color").expect("group").tokens[0];
        assert_eq!(color.key, "color/a");
        assert_eq!(color.name.as_deref(), Some("color/a"));
        assert_eq!(color.line, 6);
        let web = &color.platforms["web"];
        assert_eq!(web.target.as_deref(), Some("--a"));
        assert_eq!(web.code["Dark"].as_deref(), Some("#111111"));
        let size = &set.group("sizes").expect("group").tokens[0];
        assert_eq!(size.value, Value::Number(Some(80.0), "80px".to_owned()));
    }

    #[test]
    fn text_that_is_not_an_object_is_refused() {
        assert!(parse("[]").is_err());
        assert!(parse("{").is_err());
    }
}
