//! Running a user-declared shell command (`sh -c`), with its output going straight to the
//! terminal: the release flow's lockfile sync and bump verification commands.

use std::io::ErrorKind;
use std::path::Path;
use std::process::Command;

/// How running a shell command can fail.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ShellError {
    /// `sh` could not be started.
    #[error("cannot run sh: {0}")]
    Spawn(String),
    /// The command ran and failed.
    #[error("`{command}` failed ({status})")]
    Failed {
        /// The command.
        command: String,
        /// How it exited.
        status: String,
    },
}

/// Runs `command` through `sh -c` in `directory`, inheriting standard input, output and error.
///
/// # Errors
///
/// Returns [`ShellError::Spawn`] when `sh` cannot start and [`ShellError::Failed`] when the
/// command exits unsuccessfully.
pub fn run(command: &str, directory: &Path) -> Result<(), ShellError> {
    let status = Command::new("sh")
        .args(["-c", command])
        .current_dir(directory)
        .status()
        .map_err(|error| match error.kind() {
            ErrorKind::NotFound => ShellError::Spawn("sh is not on the PATH".to_owned()),
            _ => ShellError::Spawn(error.to_string()),
        })?;
    if status.success() {
        Ok(())
    } else {
        Err(ShellError::Failed {
            command: command.to_owned(),
            status: status.to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failing_command_reports_its_status() {
        let here = Path::new(".");
        assert_eq!(run("true", here), Ok(()));
        assert!(matches!(
            run("exit 3", here),
            Err(ShellError::Failed { command, .. }) if command == "exit 3"
        ));
    }
}
