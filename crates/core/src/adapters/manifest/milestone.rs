//! Marking a release's milestone closed in the `[github.milestones]` table of the config text,
//! keeping comments and layout.

use toml_edit::{DocumentMut, Item, value};

use super::ManifestError;
use crate::domain::release::Format;

/// What closing a milestone entry did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Closed {
    /// The entry was open and is now `state = "closed"`; the new text.
    Now(String),
    /// The entry was already closed; nothing changes.
    Already,
    /// The config has no `[github.milestones]` table.
    NoTable,
    /// The table has no item titled so.
    NoEntry,
}

/// Sets `state = "closed"` on the `[github.milestones]` item titled `title` in `text`.
///
/// # Errors
///
/// A [`ManifestError`] when `text` is not valid TOML.
pub fn close_milestone(file: &str, text: &str, title: &str) -> Result<Closed, ManifestError> {
    let mut document: DocumentMut =
        text.parse()
            .map_err(|error: toml_edit::TomlError| ManifestError::Syntax {
                file: file.to_owned(),
                format: Format::Toml,
                reason: error.to_string(),
            })?;
    let Some(table) = document
        .get_mut("github")
        .and_then(Item::as_table_mut)
        .and_then(|github| github.get_mut("milestones"))
        .and_then(Item::as_table_mut)
    else {
        return Ok(Closed::NoTable);
    };
    let Some(items) = table.get_mut("items").and_then(Item::as_array_mut) else {
        return Ok(Closed::NoEntry);
    };
    let Some(entry) = items
        .iter_mut()
        .filter_map(|item| item.as_inline_table_mut())
        .find(|entry| entry.get("title").and_then(|title| title.as_str()) == Some(title))
    else {
        return Ok(Closed::NoEntry);
    };
    if entry.get("state").and_then(|state| state.as_str()) == Some("closed") {
        return Ok(Closed::Already);
    }
    if let Some(old) = entry.get_mut("state") {
        let decor = old.decor().clone();
        *old = value("closed").into_value().expect("a string value");
        *old.decor_mut() = decor;
    } else {
        if let Some((_, last)) = entry.iter_mut().last() {
            last.decor_mut().set_suffix("");
        }
        let mut new = value("closed").into_value().expect("a string value");
        new.decor_mut().set_prefix(" ");
        new.decor_mut().set_suffix(" ");
        entry.insert("state", new);
    }
    Ok(Closed::Now(document.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "# top\n[github.milestones]\nunmanaged = \"error\"\nitems = [\n    { title = \"v0.6.0\", description = \"six\", state = \"closed\" },\n    { title = \"v0.7.0\", description = \"seven\" }, # next\n    { title = \"v0.8.0\", description = \"eight\", state = \"open\" },\n]\n";

    #[test]
    fn an_open_entry_is_closed_and_the_rest_is_kept() {
        let Closed::Now(text) = close_milestone("tools.toml", TEXT, "v0.7.0").unwrap() else {
            panic!("closes");
        };
        assert_eq!(
            text,
            TEXT.replace(
                "description = \"seven\" }",
                "description = \"seven\", state = \"closed\" }"
            )
        );
        let Closed::Now(text) = close_milestone("tools.toml", TEXT, "v0.8.0").unwrap() else {
            panic!("closes");
        };
        assert_eq!(
            text,
            TEXT.replace(
                "\"eight\", state = \"open\"",
                "\"eight\", state = \"closed\""
            )
        );
    }

    #[test]
    fn a_closed_entry_a_missing_entry_and_a_missing_table_change_nothing() {
        assert_eq!(
            close_milestone("t", TEXT, "v0.6.0").unwrap(),
            Closed::Already
        );
        assert_eq!(close_milestone("t", TEXT, "v9").unwrap(), Closed::NoEntry);
        assert_eq!(
            close_milestone("t", "[release]\n", "v1").unwrap(),
            Closed::NoTable
        );
    }

    #[test]
    fn a_table_without_milestones_is_no_table() {
        assert_eq!(
            close_milestone(
                "t",
                "[github.repository]\nowner = \"o\"\n\n[release.version]\nfile = \"p\"\n",
                "v1"
            )
            .unwrap(),
            Closed::NoTable
        );
    }

    #[test]
    fn invalid_toml_is_an_error() {
        assert!(close_milestone("tools.toml", "[", "v1").is_err());
    }
}
