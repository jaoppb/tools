//! Repository merge and branch settings enforced on GitHub.

/// Default merge commit title format enforced on GitHub.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MergeCommitTitle {
    /// Use the pull request title.
    #[default]
    PrTitle,
    /// Use the classic merge message.
    MergeMessage,
}

impl std::fmt::Display for MergeCommitTitle {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::PrTitle => write!(formatter, "PR_TITLE"),
            Self::MergeMessage => write!(formatter, "MERGE_MESSAGE"),
        }
    }
}

/// Default merge commit message format enforced on GitHub.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MergeCommitMessage {
    /// Use the pull request body.
    #[default]
    PrBody,
    /// Use the pull request title.
    PrTitle,
    /// Default to blank.
    Blank,
}

impl std::fmt::Display for MergeCommitMessage {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::PrBody => write!(formatter, "PR_BODY"),
            Self::PrTitle => write!(formatter, "PR_TITLE"),
            Self::Blank => write!(formatter, "BLANK"),
        }
    }
}

/// Repository settings enforced on GitHub.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoSettings {
    /// Whether merge commits are allowed.
    pub allow_merge_commit: bool,
    /// Whether squash merges are allowed.
    pub allow_squash_merge: bool,
    /// Whether rebase merges are allowed.
    pub allow_rebase_merge: bool,
    /// Whether head branches are automatically deleted upon merge.
    pub delete_branch_on_merge: bool,
    /// Default merge commit title format (e.g. `PR_TITLE` or `MERGE_MESSAGE`).
    pub merge_commit_title: MergeCommitTitle,
    /// Default merge commit message format (e.g. `PR_BODY`, `PR_TITLE`, or `BLANK`).
    pub merge_commit_message: MergeCommitMessage,
}

/// A specific repository setting difference with current and desired values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingDiff {
    /// Allow merge commits setting differs.
    AllowMergeCommit {
        /// Current value on GitHub.
        current: bool,
        /// Desired value in configuration.
        desired: bool,
    },
    /// Allow squash merges setting differs.
    AllowSquashMerge {
        /// Current value on GitHub.
        current: bool,
        /// Desired value in configuration.
        desired: bool,
    },
    /// Allow rebase merges setting differs.
    AllowRebaseMerge {
        /// Current value on GitHub.
        current: bool,
        /// Desired value in configuration.
        desired: bool,
    },
    /// Delete branch on merge setting differs.
    DeleteBranchOnMerge {
        /// Current value on GitHub.
        current: bool,
        /// Desired value in configuration.
        desired: bool,
    },
    /// Merge commit title format differs.
    MergeCommitTitle {
        /// Current value on GitHub.
        current: MergeCommitTitle,
        /// Desired value in configuration.
        desired: MergeCommitTitle,
    },
    /// Merge commit message format differs.
    MergeCommitMessage {
        /// Current value on GitHub.
        current: MergeCommitMessage,
        /// Desired value in configuration.
        desired: MergeCommitMessage,
    },
}

impl std::fmt::Display for SettingDiff {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AllowMergeCommit { current, desired } => {
                write!(formatter, "allow_merge_commit: '{current}' -> '{desired}'")
            }
            Self::AllowSquashMerge { current, desired } => {
                write!(formatter, "allow_squash_merge: '{current}' -> '{desired}'")
            }
            Self::AllowRebaseMerge { current, desired } => {
                write!(formatter, "allow_rebase_merge: '{current}' -> '{desired}'")
            }
            Self::DeleteBranchOnMerge { current, desired } => {
                write!(
                    formatter,
                    "delete_branch_on_merge: '{current}' -> '{desired}'"
                )
            }
            Self::MergeCommitTitle { current, desired } => {
                write!(formatter, "merge_commit_title: '{current}' -> '{desired}'")
            }
            Self::MergeCommitMessage { current, desired } => {
                write!(
                    formatter,
                    "merge_commit_message: '{current}' -> '{desired}'"
                )
            }
        }
    }
}

/// The settings as one GitHub answer shows them; a value the answer does not carry is `None`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SeenSettings {
    /// Whether merge commits are allowed.
    pub allow_merge_commit: Option<bool>,
    /// Whether squash merges are allowed.
    pub allow_squash_merge: Option<bool>,
    /// Whether rebase merges are allowed.
    pub allow_rebase_merge: Option<bool>,
    /// Whether head branches are automatically deleted upon merge.
    pub delete_branch_on_merge: Option<bool>,
    /// Default merge commit title format.
    pub merge_commit_title: Option<MergeCommitTitle>,
    /// Default merge commit message format.
    pub merge_commit_message: Option<MergeCommitMessage>,
}

/// A declared setting that a write did not leave on GitHub.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnappliedSetting {
    /// The `tools.toml` key.
    pub field: &'static str,
    /// What GitHub answered; `None` when it returned no value.
    pub seen: Option<String>,
    /// The declared value.
    pub desired: String,
}

impl std::fmt::Display for UnappliedSetting {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self {
            field,
            seen,
            desired,
        } = self;
        match seen {
            Some(seen) => write!(
                formatter,
                "{field}: GitHub has '{seen}', declared '{desired}'"
            ),
            None => write!(
                formatter,
                "{field}: GitHub returned no value, declared '{desired}'"
            ),
        }
    }
}

impl RepoSettings {
    /// The declared settings (`self`) that the `reply` to a write or the `reread` after it does
    /// not show; a missing value is never taken to match. The re-read, being the later answer,
    /// is the one reported when both disagree.
    #[must_use]
    pub fn unapplied(&self, reply: &SeenSettings, reread: &SeenSettings) -> Vec<UnappliedSetting> {
        fn check<T: PartialEq + Copy + std::fmt::Display>(
            found: &mut Vec<UnappliedSetting>,
            field: &'static str,
            desired: T,
            reply: Option<T>,
            reread: Option<T>,
        ) {
            let Some(seen) = [reread, reply]
                .into_iter()
                .find(|seen| *seen != Some(desired))
            else {
                return;
            };
            found.push(UnappliedSetting {
                field,
                seen: seen.map(|value| value.to_string()),
                desired: desired.to_string(),
            });
        }
        let mut found = Vec::new();
        check(
            &mut found,
            "allow_merge_commit",
            self.allow_merge_commit,
            reply.allow_merge_commit,
            reread.allow_merge_commit,
        );
        check(
            &mut found,
            "allow_squash_merge",
            self.allow_squash_merge,
            reply.allow_squash_merge,
            reread.allow_squash_merge,
        );
        check(
            &mut found,
            "allow_rebase_merge",
            self.allow_rebase_merge,
            reply.allow_rebase_merge,
            reread.allow_rebase_merge,
        );
        check(
            &mut found,
            "delete_branch_on_merge",
            self.delete_branch_on_merge,
            reply.delete_branch_on_merge,
            reread.delete_branch_on_merge,
        );
        check(
            &mut found,
            "merge_commit_title",
            self.merge_commit_title,
            reply.merge_commit_title,
            reread.merge_commit_title,
        );
        check(
            &mut found,
            "merge_commit_message",
            self.merge_commit_message,
            reply.merge_commit_message,
            reread.merge_commit_message,
        );
        found
    }

    /// Computes differences between current settings (`self`) and `desired` settings.
    #[must_use]
    pub fn diff(&self, desired: &Self) -> Vec<SettingDiff> {
        let mut diffs = Vec::new();
        if self.allow_merge_commit != desired.allow_merge_commit {
            diffs.push(SettingDiff::AllowMergeCommit {
                current: self.allow_merge_commit,
                desired: desired.allow_merge_commit,
            });
        }
        if self.allow_squash_merge != desired.allow_squash_merge {
            diffs.push(SettingDiff::AllowSquashMerge {
                current: self.allow_squash_merge,
                desired: desired.allow_squash_merge,
            });
        }
        if self.allow_rebase_merge != desired.allow_rebase_merge {
            diffs.push(SettingDiff::AllowRebaseMerge {
                current: self.allow_rebase_merge,
                desired: desired.allow_rebase_merge,
            });
        }
        if self.delete_branch_on_merge != desired.delete_branch_on_merge {
            diffs.push(SettingDiff::DeleteBranchOnMerge {
                current: self.delete_branch_on_merge,
                desired: desired.delete_branch_on_merge,
            });
        }
        if self.merge_commit_title != desired.merge_commit_title {
            diffs.push(SettingDiff::MergeCommitTitle {
                current: self.merge_commit_title,
                desired: desired.merge_commit_title,
            });
        }
        if self.merge_commit_message != desired.merge_commit_message {
            diffs.push(SettingDiff::MergeCommitMessage {
                current: self.merge_commit_message,
                desired: desired.merge_commit_message,
            });
        }
        diffs
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_reports_only_differing_fields() {
        let current = RepoSettings {
            allow_merge_commit: true,
            allow_squash_merge: true,
            allow_rebase_merge: false,
            delete_branch_on_merge: false,
            merge_commit_title: MergeCommitTitle::MergeMessage,
            merge_commit_message: MergeCommitMessage::PrTitle,
        };
        let desired = RepoSettings {
            allow_merge_commit: true,
            allow_squash_merge: false,
            allow_rebase_merge: false,
            delete_branch_on_merge: true,
            merge_commit_title: MergeCommitTitle::PrTitle,
            merge_commit_message: MergeCommitMessage::PrBody,
        };

        let diffs = current.diff(&desired);
        assert_eq!(diffs.len(), 4);
        assert_eq!(
            diffs[0].to_string(),
            "allow_squash_merge: 'true' -> 'false'"
        );
        assert_eq!(
            diffs[1].to_string(),
            "delete_branch_on_merge: 'false' -> 'true'"
        );
        assert_eq!(
            diffs[2].to_string(),
            "merge_commit_title: 'MERGE_MESSAGE' -> 'PR_TITLE'"
        );
        assert_eq!(
            diffs[3].to_string(),
            "merge_commit_message: 'PR_TITLE' -> 'PR_BODY'"
        );
    }
}
