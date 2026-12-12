//! Path globs: `*` and `?` stay inside one path segment, `**` as a whole segment spans any number
//! of segments (also none).

/// A path glob such as `crates/*/src/**`, matched against `/`-separated relative paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Glob {
    segments: Vec<String>,
}

impl Glob {
    /// Reads `pattern`; every string is a valid glob.
    #[must_use]
    pub fn new(pattern: &str) -> Self {
        Self {
            segments: pattern.split('/').map(str::to_owned).collect(),
        }
    }

    /// Whether the `/`-separated relative `path` matches.
    #[must_use]
    pub fn matches(&self, path: &str) -> bool {
        let parts: Vec<&str> = path.split('/').collect();
        segments_match(&self.segments, &parts)
    }
}

fn segments_match(pattern: &[String], path: &[&str]) -> bool {
    match pattern.split_first() {
        None => path.is_empty(),
        Some((head, rest)) if head == "**" => {
            (0..=path.len()).any(|skipped| segments_match(rest, path.get(skipped..).unwrap_or(&[])))
        }
        Some((head, rest)) => path.split_first().is_some_and(|(first, remaining)| {
            wildcard_match(head.as_bytes(), first.as_bytes()) && segments_match(rest, remaining)
        }),
    }
}

fn wildcard_match(pattern: &[u8], text: &[u8]) -> bool {
    match pattern.split_first() {
        None => text.is_empty(),
        Some((b'*', rest)) => (0..=text.len())
            .any(|skipped| wildcard_match(rest, text.get(skipped..).unwrap_or_default())),
        Some((b'?', rest)) => text
            .split_first()
            .is_some_and(|(_, remaining)| wildcard_match(rest, remaining)),
        Some((byte, rest)) => text
            .split_first()
            .is_some_and(|(first, remaining)| first == byte && wildcard_match(rest, remaining)),
    }
}

#[cfg(test)]
mod tests {
    use super::Glob;

    #[test]
    fn a_double_star_spans_directories_and_a_star_does_not() {
        let deep = Glob::new("crates/core/src/domain/**");
        assert!(deep.matches("crates/core/src/domain/a/b.rs"));
        assert!(deep.matches("crates/core/src/domain"));
        assert!(!deep.matches("crates/core/src/adapters/a.rs"));
        let one = Glob::new("crates/*/src/**");
        assert!(one.matches("crates/core/src/lib.rs"));
        assert!(!one.matches("crates/core/tests/lib.rs"));
        assert!(!Glob::new("crates/*").matches("crates/core/src"));
    }

    #[test]
    fn a_star_matches_part_of_a_segment() {
        assert!(Glob::new("**/*.rs").matches("a/b/c.rs"));
        assert!(Glob::new("**/*.rs").matches("c.rs"));
        assert!(!Glob::new("**/*.rs").matches("a/c.toml"));
    }
}
