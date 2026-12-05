//! The lockfile sync of a version source: the command run after the version is written, and the
//! lockfile it rewrites.

use super::ReleaseError;

/// How a repository syncs its lockfile after the version is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lock {
    command: String,
    file: Option<String>,
}

impl Lock {
    /// A lock sync running `command` (through `sh -c`) and rewriting `file`, a path relative to
    /// the repository root (`None` when the command changes no tracked file).
    ///
    /// # Errors
    ///
    /// Returns [`ReleaseError::Missing`] when the command is blank, and [`ReleaseError::File`]
    /// when `file` is blank, absolute or leaves the repository.
    pub fn new(command: impl Into<String>, file: Option<String>) -> Result<Self, ReleaseError> {
        let command = command.into();
        if command.trim().is_empty() {
            return Err(ReleaseError::Missing("lock.command"));
        }
        if let Some(file) = &file
            && !super::inside_repository(file)
        {
            return Err(ReleaseError::File(file.clone()));
        }
        Ok(Self { command, file })
    }

    /// The shell command that syncs the lockfile.
    #[must_use]
    pub fn command(&self) -> &str {
        &self.command
    }

    /// The lockfile the command rewrites, relative to the repository root, if any.
    #[must_use]
    pub fn file(&self) -> Option<&str> {
        self.file.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lock_needs_a_command_and_a_file_inside_the_repository() {
        let lock = Lock::new("uv lock", Some("uv.lock".into())).unwrap();
        assert_eq!(lock.command(), "uv lock");
        assert_eq!(lock.file(), Some("uv.lock"));
        assert_eq!(Lock::new("uv lock", None).unwrap().file(), None);
        assert_eq!(
            Lock::new(" ", None),
            Err(ReleaseError::Missing("lock.command"))
        );
        assert_eq!(
            Lock::new("x", Some("../x.lock".into())),
            Err(ReleaseError::File("../x.lock".into()))
        );
        assert_eq!(
            Lock::new("x", Some(String::new())),
            Err(ReleaseError::File(String::new()))
        );
    }
}
