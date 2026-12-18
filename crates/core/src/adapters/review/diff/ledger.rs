//! The two fields of a `review-ledger/v1` file that the classifier reads. The ledger schema is
//! owned by `tools review ledger`; every other field is ignored here.

use serde_json::Value;

use super::DiffError;

/// What a round ledger says about the previous round.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Previous {
    /// `prev_round_sha`.
    pub prev_round_sha: Option<String>,
    /// `active_lenses`, as names.
    pub active_lenses: Option<Vec<String>>,
}

/// Reads `prev_round_sha` and `active_lenses` from ledger JSON. A lens is a string or an object
/// with a `name`.
///
/// # Errors
///
/// [`DiffError::Ledger`] when the text is not a JSON object, or a field has another shape.
pub fn read_ledger(text: &str) -> Result<Previous, DiffError> {
    let value: Value =
        serde_json::from_str(text).map_err(|error| DiffError::Ledger(error.to_string()))?;
    let object = value
        .as_object()
        .ok_or_else(|| DiffError::Ledger("not a JSON object".to_owned()))?;
    let prev_round_sha = match object.get("prev_round_sha") {
        None | Some(Value::Null) => None,
        Some(Value::String(sha)) if !sha.is_empty() => Some(sha.clone()),
        Some(Value::String(_)) => None,
        Some(_) => {
            return Err(DiffError::Ledger(
                "`prev_round_sha` is not a string".to_owned(),
            ));
        }
    };
    let active_lenses = match object.get("active_lenses") {
        None | Some(Value::Null) => None,
        Some(Value::Array(items)) => {
            let mut names = Vec::new();
            for item in items {
                let name = item
                    .as_str()
                    .or_else(|| item.get("name").and_then(Value::as_str))
                    .ok_or_else(|| {
                        DiffError::Ledger(
                            "`active_lenses` holds an entry that is not a name".to_owned(),
                        )
                    })?;
                names.push(name.to_owned());
            }
            Some(names)
        }
        Some(_) => {
            return Err(DiffError::Ledger(
                "`active_lenses` is not a list".to_owned(),
            ));
        }
    };
    Ok(Previous {
        prev_round_sha,
        active_lenses,
    })
}
