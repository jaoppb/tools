//! The fixed helper set of schema v1: generic string and version functions.
//!
//! `fold(s)` lowercases and ascii-folds; `release(s)` reads a release title
//! such as `v0.1.0` into `[major, minor, patch]`; `release_after(a, b)` says
//! whether release `a` comes after release `b`. Both take an optional unscheduled
//! (backlog) title that ranks after every release.

use std::sync::Arc;

use cel::Value;
use cel::extractors::Arguments;

/// `fold(s)`: lowercase and ascii-fold, for accent-insensitive comparison.
#[expect(
    clippy::needless_pass_by_value,
    reason = "cel passes helper arguments by value"
)]
pub(crate) fn fold(text: Arc<String>) -> String {
    deunicode::deunicode(&text).to_ascii_lowercase()
}

/// The release a title names: `v` and up to three dot-separated whole
/// numbers, missing minor and patch read as 0 (`v1` is `[1, 0, 0]`). Any other
/// title is not a release.
#[must_use]
pub fn release(title: &str) -> Option<[u32; 3]> {
    let numbers = title.strip_prefix('v')?;
    let mut parts = numbers.split('.');
    let major = whole(parts.next()?)?;
    let mut rest = [0, 0];
    for slot in &mut rest {
        if let Some(part) = parts.next() {
            *slot = whole(part)?;
        }
    }
    if parts.next().is_some() {
        return None;
    }
    Some([major, rest[0], rest[1]])
}

/// Whether both titles are releases and `title` comes after `other`.
#[must_use]
pub fn release_after(title: &str, other: &str) -> bool {
    release_after_with(title, other, "")
}

/// The place of a title in the release order: a release by its numbers, the
/// `backlog` title (when not empty) after every release, anything else nowhere.
fn rank(title: &str, backlog: &str) -> Option<(bool, [u32; 3])> {
    if !backlog.is_empty() && title == backlog {
        return Some((true, [0; 3]));
    }
    release(title).map(|numbers| (false, numbers))
}

/// Like [`release_after`], with an unscheduled `backlog` title that ranks
/// after every release and equal to itself. An empty `backlog` names none.
#[must_use]
pub fn release_after_with(title: &str, other: &str, backlog: &str) -> bool {
    rank(title, backlog)
        .zip(rank(other, backlog))
        .is_some_and(|(mine, theirs)| mine > theirs)
}

/// A whole number written with digits only: no sign, no blank, no text.
fn whole(text: &str) -> Option<u32> {
    let digits = !text.is_empty() && text.chars().all(|character| character.is_ascii_digit());
    digits.then(|| text.parse().ok()).flatten()
}

/// `release(s)` in CEL: a list of three ints, or `null` for a title that is
/// not a release or a value that is not a string (a missing milestone).
#[expect(
    clippy::needless_pass_by_value,
    reason = "cel passes helper arguments by value"
)]
pub(crate) fn release_value(title: Value) -> Value {
    match &title {
        Value::String(text) => release(text).map_or(Value::Null, |parts| {
            Value::from(
                parts
                    .iter()
                    .map(|part| Value::Int(i64::from(*part)))
                    .collect::<Vec<_>>(),
            )
        }),
        _ => Value::Null,
    }
}

/// `release_after(a, b)` and `release_after(a, b, backlog)` in CEL: false
/// unless both are release titles (or the backlog title) and `a` is the later.
pub(crate) fn release_after_value(Arguments(arguments): Arguments) -> bool {
    match arguments.as_slice() {
        [Value::String(title), Value::String(other)] => release_after(title, other),
        [
            Value::String(title),
            Value::String(other),
            Value::String(backlog),
        ] => release_after_with(title, other, backlog),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::{release, release_after, release_after_with};

    #[test]
    fn reads_up_to_three_numbers_after_v() {
        assert_eq!(release("v1"), Some([1, 0, 0]));
        assert_eq!(release("v0.1"), Some([0, 1, 0]));
        assert_eq!(release("v0.10.2"), Some([0, 10, 2]));
        for odd in [
            "1.0", "v", "v1.", "v1.2.3.4", "v-1", "v1.x", "backlog", "v 1",
        ] {
            assert_eq!(release(odd), None, "{odd}");
        }
    }

    #[test]
    fn orders_by_major_minor_then_patch() {
        assert!(release_after("v0.10.0", "v0.9.9"));
        assert!(release_after("v1.1", "v1"));
        assert!(!release_after("v1", "v1.0.0"));
        assert!(!release_after("v1", "backlog"));
    }

    #[test]
    fn a_backlog_title_ranks_after_every_release() {
        assert!(release_after_with("Backlog", "v99.0.0", "Backlog"));
        assert!(!release_after_with("v99.0.0", "Backlog", "Backlog"));
        assert!(!release_after_with("Backlog", "Backlog", "Backlog"));
        assert!(!release_after_with("Backlog", "v1", ""));
        assert!(!release_after_with("Backlog", "other", "Backlog"));
        assert!(release_after_with("v1.1", "v1", "Backlog"));
    }
}
