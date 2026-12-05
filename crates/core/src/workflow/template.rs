//! The `message` of an audit rule: text with `{cel}` holes.
//!
//! `{{` and `}}` are literal braces. Every hole is a CEL expression compiled
//! and name-checked at load like a `when`. A hole renders a string as is, an
//! int, a float or a bool plainly, `null` as `null`, and a list as its
//! elements joined with `, `.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use cel::Value;

use crate::workflow::error::LoadError;
use crate::workflow::expr::Expr;

/// One piece of a template.
#[derive(Debug)]
enum Piece {
    Text(String),
    Hole(Expr),
}

/// A compiled message template.
#[derive(Debug)]
pub(crate) struct Template {
    source: String,
    pieces: Vec<Piece>,
}

impl Template {
    /// Splits `source` into text and holes and compiles every hole against
    /// `known`.
    ///
    /// # Errors
    ///
    /// [`LoadError::Template`] for an unbalanced brace or an empty hole, and
    /// the errors of [`Expr::compile`] for a hole.
    pub(crate) fn compile(
        origin: &str,
        source: &str,
        known: &BTreeSet<String>,
    ) -> Result<Self, LoadError> {
        let pieces = split(source)
            .map_err(|message| LoadError::Template {
                origin: origin.to_owned(),
                message,
            })?
            .into_iter()
            .map(|piece| match piece {
                Raw::Text(text) => Ok(Piece::Text(text)),
                Raw::Hole(hole) => Expr::compile(origin, &hole, known).map(Piece::Hole),
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self {
            source: source.to_owned(),
            pieces,
        })
    }

    /// The template as written.
    pub(crate) fn source(&self) -> &str {
        &self.source
    }

    /// The compiled holes, in order.
    pub(crate) fn holes(&self) -> impl Iterator<Item = &Expr> {
        self.pieces.iter().filter_map(|piece| match piece {
            Piece::Hole(expr) => Some(expr),
            Piece::Text(_) => None,
        })
    }

    /// The text with every hole replaced by its value, or the first failure.
    pub(crate) fn render<E>(
        &self,
        mut evaluate: impl FnMut(&Expr) -> Result<Value, E>,
    ) -> Result<String, E> {
        let mut out = String::new();
        for piece in &self.pieces {
            match piece {
                Piece::Text(text) => out.push_str(text),
                Piece::Hole(expr) => out.push_str(&render(&evaluate(expr)?)),
            }
        }
        Ok(out)
    }
}

/// A value as a hole prints it.
pub(crate) fn render(value: &Value) -> String {
    match value {
        Value::String(text) => text.to_string(),
        Value::Int(number) => number.to_string(),
        Value::UInt(number) => number.to_string(),
        Value::Float(number) => number.to_string(),
        Value::Bool(flag) => flag.to_string(),
        Value::Null => "null".to_owned(),
        Value::List(items) => items.iter().map(render).collect::<Vec<_>>().join(", "),
        Value::Map(map) => {
            let mut entries: Vec<String> = map
                .map
                .iter()
                .map(|(key, value)| format!("{key:?}: {}", render(value)))
                .collect();
            entries.sort();
            let mut out = String::from("{");
            let _ = write!(out, "{}", entries.join(", "));
            out.push('}');
            out
        }
        other => format!("{other:?}"),
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Raw {
    Text(String),
    Hole(String),
}

/// Splits a template into text and hole sources. Inside a hole, braces nest
/// (a CEL map literal) and quoted strings are skipped, so `}` in a string
/// does not close the hole.
fn split(source: &str) -> Result<Vec<Raw>, String> {
    let mut pieces = Vec::new();
    let mut text = String::new();
    let mut chars = source.chars().peekable();
    while let Some(character) = chars.next() {
        match character {
            '{' if chars.peek() == Some(&'{') => {
                chars.next();
                text.push('{');
            }
            '}' if chars.peek() == Some(&'}') => {
                chars.next();
                text.push('}');
            }
            '}' => return Err("a `}` closes no hole; write `}}` for a brace".to_owned()),
            '{' => {
                if !text.is_empty() {
                    pieces.push(Raw::Text(std::mem::take(&mut text)));
                }
                let hole = hole(&mut chars)?;
                if hole.trim().is_empty() {
                    return Err("an empty `{}` hole".to_owned());
                }
                pieces.push(Raw::Hole(hole));
            }
            other => text.push(other),
        }
    }
    if !text.is_empty() {
        pieces.push(Raw::Text(text));
    }
    Ok(pieces)
}

/// Reads a hole up to its closing brace, which it consumes.
fn hole(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> Result<String, String> {
    let mut hole = String::new();
    let mut depth = 0_usize;
    let mut quote: Option<char> = None;
    while let Some(character) = chars.next() {
        if let Some(open) = quote {
            hole.push(character);
            if character == '\\' {
                if let Some(escaped) = chars.next() {
                    hole.push(escaped);
                }
            } else if character == open {
                quote = None;
            }
            continue;
        }
        match character {
            '\'' | '"' => {
                quote = Some(character);
                hole.push(character);
            }
            '{' => {
                depth += 1;
                hole.push(character);
            }
            '}' if depth == 0 => return Ok(hole),
            '}' => {
                depth -= 1;
                hole.push(character);
            }
            other => hole.push(other),
        }
    }
    Err("a `{` hole is never closed; write `{{` for a brace".to_owned())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use cel::Value;

    use super::{Raw, render, split};

    #[test]
    fn splits_text_holes_and_escaped_braces() {
        assert_eq!(
            split("a {{b}} {issue.ref} c").unwrap(),
            [
                Raw::Text("a {b} ".to_owned()),
                Raw::Hole("issue.ref".to_owned()),
                Raw::Text(" c".to_owned()),
            ]
        );
    }

    #[test]
    fn a_hole_keeps_map_literals_and_braces_in_strings() {
        assert_eq!(
            split("{ {'k': '}'}.k }").unwrap(),
            [Raw::Hole(" {'k': '}'}.k ".to_owned())]
        );
    }

    #[test]
    fn rejects_unbalanced_and_empty_holes() {
        assert!(split("a { b").is_err());
        assert!(split("a } b").is_err());
        assert!(split("a {  } b").is_err());
    }

    #[test]
    fn renders_scalars_null_and_lists() {
        assert_eq!(render(&Value::String(Arc::new("x".to_owned()))), "x");
        assert_eq!(render(&Value::Int(3)), "3");
        assert_eq!(render(&Value::Bool(true)), "true");
        assert_eq!(render(&Value::Null), "null");
        let list = Value::from(vec![Value::from("#1"), Value::from("#2")]);
        assert_eq!(render(&list), "#1, #2");
    }
}
