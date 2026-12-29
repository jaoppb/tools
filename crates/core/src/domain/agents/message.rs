//! The tagged messages of the reporting protocol: one paragraph of `field: value` pairs that
//! starts with `[TAG <task>]`. Every field of a tag is mandatory.

/// The tag of a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Worker: finished, pushed, pull request open.
    Done,
    /// Worker: the read-only step is done.
    DoneRead,
    /// Worker: a decision that is not the worker's.
    Question,
    /// Worker: needs a change to another task or a planning field.
    Tree,
    /// Worker: cannot continue.
    Blocked,
    /// Coordinator: authorizes implementation or a held push.
    Go,
    /// Coordinator: the worker must not start what it names.
    Hold,
}

impl Kind {
    /// The tag as it is written in a message.
    #[must_use]
    pub const fn tag(self) -> &'static str {
        match self {
            Self::Done => "DONE",
            Self::DoneRead => "DONE-READ",
            Self::Question => "QUESTION",
            Self::Tree => "TREE",
            Self::Blocked => "BLOCKED",
            Self::Go => "GO",
            Self::Hold => "HOLD",
        }
    }

    /// The fields of this tag, in the order they are written.
    #[must_use]
    pub const fn fields(self) -> &'static [Field] {
        match self {
            Self::Done => {
                const {
                    &[
                        Field::new("pr", "pr", "the pull request URL"),
                        Field::new("branch", "branch", "the branch"),
                        Field::new("head", "sha", "the verified HEAD commit"),
                        Field::new("checks", "checks", "the observed check and test results"),
                    ]
                }
            }
            Self::DoneRead => {
                const {
                    &[
                        Field::new("decisions", "decisions", "what was decided"),
                        Field::new("files", "files", "the files expected to change"),
                    ]
                }
            }
            Self::Question => {
                const {
                    &[
                        Field::new("question", "question", "the decision needed"),
                        Field::new("options", "option", "one option; repeat for each"),
                        Field::new("recommendation", "recommend", "the recommended option"),
                    ]
                }
            }
            Self::Tree => const { &[Field::new("change", "change", "the change needed")] },
            Self::Blocked => const { &[Field::new("on", "on", "what blocks the task")] },
            Self::Go => {
                const {
                    &[
                        Field::new("case", "case", "standard, post-hold or post-merge"),
                        Field::new("base", "base", "the branch to rebase onto"),
                        Field::new(
                            "overlap",
                            "overlap",
                            "clear, or the leader task and merged PR",
                        ),
                        Field::new("context", "context", "where the task's state lives"),
                        Field::new("stop", "stop", "where the worker stops"),
                    ]
                }
            }
            Self::Hold => {
                const {
                    &[
                        Field::new("holds", "holds", "implementation or push"),
                        Field::new("behind", "behind", "the leader task, branch and PR"),
                    ]
                }
            }
        }
    }

    /// The values `key` accepts, when the field takes only a fixed set.
    fn choices(self, key: &str) -> Option<&'static [&'static str]> {
        match (self, key) {
            (Self::Go, "case") => Some(&["standard", "post-hold", "post-merge"]),
            (Self::Hold, "holds") => Some(&["implementation", "push"]),
            _ => None,
        }
    }
}

/// One field of a tag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Field {
    /// The name written in the message.
    pub key: &'static str,
    /// The command-line flag that sets it, without the dashes.
    pub flag: &'static str,
    /// What the field holds.
    pub help: &'static str,
}

impl Field {
    const fn new(key: &'static str, flag: &'static str, help: &'static str) -> Self {
        Self { key, flag, help }
    }
}

/// Why a message cannot be built. Nothing is sent.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Refusal {
    /// Mandatory fields are absent or blank.
    #[error("[{tag}] is missing {}; nothing was sent", flags.join(", "))]
    Missing {
        /// The tag.
        tag: &'static str,
        /// The flags to add, as typed.
        flags: Vec<String>,
    },
    /// A field holds a value outside its set.
    #[error("--{flag} must be one of {}, not \"{value}\"; nothing was sent", allowed.join(", "))]
    Value {
        /// The flag.
        flag: &'static str,
        /// What was given.
        value: String,
        /// What is accepted.
        allowed: &'static [&'static str],
    },
}

/// A complete message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    kind: Kind,
    task: u64,
    values: Vec<(&'static str, String)>,
}

impl Message {
    /// Builds the message of `kind` for `task`. `value` returns what was given for a field;
    /// line breaks and runs of spaces are folded so the message stays one paragraph.
    ///
    /// # Errors
    ///
    /// Returns a [`Refusal`] naming every missing field, or the first value outside its set.
    pub fn compose(
        kind: Kind,
        task: u64,
        mut value: impl FnMut(&Field) -> Option<String>,
    ) -> Result<Self, Refusal> {
        let mut values = Vec::new();
        let mut missing = Vec::new();
        for field in kind.fields() {
            let folded = value(field)
                .map(|text| text.split_whitespace().collect::<Vec<_>>().join(" "))
                .filter(|text| !text.is_empty());
            match folded {
                Some(text) => values.push((field.key, text)),
                None => missing.push(format!("--{}", field.flag)),
            }
        }
        if !missing.is_empty() {
            return Err(Refusal::Missing {
                tag: kind.tag(),
                flags: missing,
            });
        }
        for field in kind.fields() {
            let Some(allowed) = kind.choices(field.key) else {
                continue;
            };
            let given = values.iter().find(|(key, _)| *key == field.key);
            if let Some((_, text)) = given
                && !allowed.contains(&text.as_str())
            {
                return Err(Refusal::Value {
                    flag: field.flag,
                    value: text.clone(),
                    allowed,
                });
            }
        }
        Ok(Self { kind, task, values })
    }

    /// The tag.
    #[must_use]
    pub const fn kind(&self) -> Kind {
        self.kind
    }

    /// The task.
    #[must_use]
    pub const fn task(&self) -> u64 {
        self.task
    }

    /// The value of the field written as `key`.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&str> {
        self.values
            .iter()
            .find(|(name, _)| *name == key)
            .map(|(_, text)| text.as_str())
    }

    /// The text to send.
    #[must_use]
    pub fn text(&self) -> String {
        let pairs: Vec<String> = self
            .values
            .iter()
            .map(|(key, text)| format!("{key}: {text}"))
            .collect();
        format!("[{} {}] {}", self.kind.tag(), self.task, pairs.join("; "))
    }
}
