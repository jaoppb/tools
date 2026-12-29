//! GitHub's closing keywords, as they are written in a pull request body.

const KEYWORDS: [&str; 9] = [
    "close", "closes", "closed", "fix", "fixes", "fixed", "resolve", "resolves", "resolved",
];

/// Whether `body` has a closing keyword for `#issue`, such as `Closes #7`.
#[must_use]
pub fn closes(body: &str, issue: u64) -> bool {
    let reference = format!("#{issue}");
    let words: Vec<&str> = body.split_whitespace().collect();
    words.windows(2).any(|pair| match pair {
        [keyword, target] => {
            let keyword = keyword
                .trim_start_matches(|c: char| !c.is_ascii_alphabetic())
                .trim_end_matches(':');
            let target = target.trim_end_matches(|c: char| !c.is_ascii_digit());
            target == reference
                && KEYWORDS
                    .iter()
                    .any(|known| keyword.eq_ignore_ascii_case(known))
        }
        _ => false,
    })
}

#[cfg(test)]
mod tests {
    use super::closes;

    #[test]
    fn only_a_keyword_before_the_exact_issue_closes_it() {
        for body in [
            "Closes #7",
            "fixes: #7.",
            "- Resolves #7, and more",
            "(closed #7)",
        ] {
            assert!(closes(body, 7), "{body}");
        }
        for body in [
            "Refs #7",
            "Closes #70",
            "see #7",
            "Closes the #7 issue",
            "Encloses #7",
        ] {
            assert!(!closes(body, 7), "{body}");
        }
    }
}
