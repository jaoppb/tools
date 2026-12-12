//! How the release verbs talk to their caller: messages and `key=value` outputs.
//!
//! Inside GitHub Actions (`GITHUB_ACTIONS=true`) messages are workflow commands
//! (`::notice::`, `::warning::`, `::error::`) and outputs are appended to the file named by
//! `GITHUB_OUTPUT`, so a step can read them as `steps.<id>.outputs.<key>`. Anywhere else a notice
//! is a plain line, a warning or error is prefixed `warning: ` or `error: `, and outputs are
//! `key=value` lines on standard output. Messages always end up on standard error.

use std::io::Write;
use std::path::PathBuf;

/// Where messages and outputs go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reporter {
    github: bool,
    output: Option<PathBuf>,
}

impl Reporter {
    /// The reporter for this process: GitHub Actions when `GITHUB_ACTIONS` is `true`, writing
    /// outputs to `GITHUB_OUTPUT` when it is set.
    #[must_use]
    pub fn from_env() -> Self {
        let github = std::env::var("GITHUB_ACTIONS").is_ok_and(|value| value == "true");
        let output = std::env::var_os("GITHUB_OUTPUT")
            .filter(|path| !path.is_empty())
            .map(PathBuf::from);
        Self::new(github, output)
    }

    /// A reporter in GitHub Actions mode or not; `output` is only used in GitHub Actions mode,
    /// and outputs go to standard output without it.
    #[must_use]
    pub const fn new(github: bool, output: Option<PathBuf>) -> Self {
        Self { github, output }
    }

    /// Whether this run is inside GitHub Actions.
    #[must_use]
    pub const fn in_github_actions(&self) -> bool {
        self.github
    }

    /// An informational message.
    #[must_use]
    pub fn notice(&self, message: &str) -> String {
        self.format("notice", "", message)
    }

    /// A message about something that may need attention; the run still succeeds.
    #[must_use]
    pub fn warning(&self, message: &str) -> String {
        self.format("warning", "warning: ", message)
    }

    /// The reason a run fails.
    #[must_use]
    pub fn error(&self, message: &str) -> String {
        self.format("error", "error: ", message)
    }

    fn format(&self, command: &str, prefix: &str, message: &str) -> String {
        if self.github {
            // A workflow command ends at the first newline: escape it, and `%` that starts escapes.
            let escaped = message
                .replace('%', "%25")
                .replace('\r', "%0D")
                .replace('\n', "%0A");
            format!("::{command}::{escaped}")
        } else {
            format!("{prefix}{message}")
        }
    }

    /// Writes `key=value` outputs: appended to `GITHUB_OUTPUT` in GitHub Actions mode when it is
    /// set, else to standard output.
    ///
    /// # Errors
    ///
    /// Returns the I/O error when the outputs cannot be written.
    pub fn outputs(&self, pairs: &[(&str, &str)]) -> std::io::Result<()> {
        let text: String = pairs
            .iter()
            .map(|(key, value)| format!("{key}={value}\n"))
            .collect();
        match self.output.as_ref().filter(|_| self.github) {
            Some(path) => std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)?
                .write_all(text.as_bytes()),
            None => std::io::stdout().lock().write_all(text.as_bytes()),
        }
    }
}

impl Reporter {
    /// Like [`Reporter::outputs`], but only into `GITHUB_OUTPUT` in GitHub Actions mode: for a
    /// verb whose standard output is its result and must not carry `key=value` lines.
    ///
    /// # Errors
    ///
    /// Returns the I/O error when the outputs cannot be written.
    pub fn outputs_to_file(&self, pairs: &[(&str, &str)]) -> std::io::Result<()> {
        if self.github && self.output.is_some() {
            self.outputs(pairs)
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn github_mode_uses_workflow_commands_with_escapes() {
        let reporter = Reporter::new(true, None);
        assert_eq!(reporter.notice("tagged v1"), "::notice::tagged v1");
        assert_eq!(reporter.warning("a\nb"), "::warning::a%0Ab");
        assert_eq!(reporter.error("100% \r"), "::error::100%25 %0D");
    }

    #[test]
    fn plain_mode_prefixes_only_warnings_and_errors() {
        let reporter = Reporter::new(false, Some(PathBuf::from("ignored")));
        assert_eq!(reporter.notice("tagged v1"), "tagged v1");
        assert_eq!(reporter.warning("w"), "warning: w");
        assert_eq!(reporter.error("e"), "error: e");
    }

    #[test]
    fn github_mode_appends_outputs_to_the_output_file() {
        let path = std::env::temp_dir().join(format!("tools-report-{}", std::process::id()));
        std::fs::write(&path, "earlier=1\n").unwrap();
        let reporter = Reporter::new(true, Some(path.clone()));
        reporter
            .outputs(&[("tag", "v1.0.0"), ("version", "1.0.0")])
            .unwrap();
        let written = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(written, "earlier=1\ntag=v1.0.0\nversion=1.0.0\n");
    }

    #[test]
    fn file_outputs_are_written_only_in_github_mode() {
        let path = std::env::temp_dir().join(format!("tools-report-file-{}", std::process::id()));
        std::fs::remove_file(&path).ok();
        Reporter::new(false, Some(path.clone()))
            .outputs_to_file(&[("a", "1")])
            .unwrap();
        assert!(!path.exists());
        Reporter::new(true, Some(path.clone()))
            .outputs_to_file(&[("a", "1")])
            .unwrap();
        let written = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(written, "a=1\n");
    }
}
