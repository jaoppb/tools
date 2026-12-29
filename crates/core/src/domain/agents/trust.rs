//! Recognising a host's workspace trust prompt. A key may be pressed only on a screen that
//! passes every check here; anything else is left to the person.

/// The options that trust the folder, as the hosts word them.
const TRUST_OPTIONS: [&str; 1] = ["Yes, I trust this folder"];

/// What marks the highlighted option.
const MARKERS: [char; 3] = ['❯', '›', '>'];

/// Why a screen is not a trust prompt that may be confirmed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum NotTrustScreen {
    /// No option that trusts a folder is on the screen.
    #[error("the screen is not a recognised workspace trust prompt")]
    Unrecognised,
    /// The highlighted option is not the one that trusts the folder.
    #[error("the highlighted option does not trust the folder")]
    NotHighlighted,
    /// The screen does not show the path of the new worktree.
    #[error("the trust prompt does not show the new worktree's path")]
    OtherPath,
}

/// Checks that `screen` is a trust prompt for `path` whose highlighted option trusts it.
///
/// # Errors
///
/// Returns the first check that fails.
pub fn recognise(screen: &str, path: &str) -> Result<(), NotTrustScreen> {
    let lines: Vec<&str> = screen.lines().map(undecorate).collect();
    if !lines
        .iter()
        .any(|line| TRUST_OPTIONS.iter().any(|option| line.contains(option)))
    {
        return Err(NotTrustScreen::Unrecognised);
    }
    let highlighted: Vec<&&str> = lines
        .iter()
        .filter(|line| line.starts_with(MARKERS))
        .collect();
    let trusting = |line: &&str| TRUST_OPTIONS.iter().any(|option| line.ends_with(option));
    if highlighted.len() != 1 || !highlighted.iter().all(|line| trusting(line)) {
        return Err(NotTrustScreen::NotHighlighted);
    }
    if !lines.iter().any(|line| shows(line, path)) {
        return Err(NotTrustScreen::OtherPath);
    }
    Ok(())
}

/// A line without the box drawing around it.
fn undecorate(line: &str) -> &str {
    line.trim_matches(|c: char| c.is_whitespace() || ('\u{2500}'..='\u{259f}').contains(&c))
}

/// Whether `line` shows exactly `path`, alone or after a label such as `Folder:`.
fn shows(line: &str, path: &str) -> bool {
    let path = path.trim_end_matches('/');
    !path.is_empty()
        && line
            .trim_end_matches('/')
            .strip_suffix(path)
            .is_some_and(|before| before.is_empty() || before.ends_with(' '))
}
