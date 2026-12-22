//! The command line of `tools release`, parsed with clap.

use clap::{Arg, ArgAction, ArgMatches, Command};
use std::path::{Path, PathBuf};

use crate::cli::CONFIG;

/// The read-only verb that reports the version and its tag.
pub const CHECK: &str = "check";
/// The verb that creates and pushes the release tag.
pub const TAG: &str = "tag";
const TAG_FLAG: &str = "tag";
const PUSH: &str = "push";
const DISPATCH: &str = "dispatch";
const BEFORE: &str = "before";
const AFTER: &str = "after";
const REF: &str = "ref";
const DRY_RUN: &str = "dry-run";

/// The parsed arguments of a `tools release` verb.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Arguments {
    /// `tools release check`.
    Check(CheckArguments),
    /// `tools release tag push|dispatch`.
    Tag(TagArguments),
    /// `tools release bump`.
    Bump(super::bump::cli::Arguments),
    /// `tools release issue`.
    Issue(super::issue::cli::Arguments),
    /// `tools release changelog check`.
    Changelog(super::changelog::cli::Arguments),
    /// `tools release notes`.
    Notes(super::notes::cli::Arguments),
    /// `tools release arch update|check`.
    Arch(super::arch::cli::Arguments),
    /// `tools release image tags`.
    Image(super::image::cli::Arguments),
    /// `tools release package`.
    Package(super::package::cli::Arguments),
}

impl Arguments {
    /// Reads the arguments of `verb`.
    #[must_use]
    pub fn from_matches(verb: &str, matches: &ArgMatches) -> Self {
        if verb == super::package::cli::PACKAGE {
            Self::Package(super::package::cli::Arguments::from_matches(matches))
        } else if verb == super::image::cli::IMAGE {
            Self::Image(super::image::cli::Arguments::from_matches(matches))
        } else if verb == super::arch::cli::ARCH {
            Self::Arch(super::arch::cli::Arguments::from_matches(matches))
        } else if verb == super::changelog::cli::CHANGELOG_NOUN {
            Self::Changelog(super::changelog::cli::Arguments::from_matches(matches))
        } else if verb == super::notes::cli::NOTES {
            Self::Notes(super::notes::cli::Arguments::from_matches(matches))
        } else if verb == super::issue::cli::ISSUE {
            Self::Issue(super::issue::cli::Arguments::from_matches(matches))
        } else if verb == super::bump::cli::BUMP {
            Self::Bump(super::bump::cli::Arguments::from_matches(matches))
        } else if verb == TAG {
            Self::Tag(TagArguments::from_matches(matches))
        } else {
            Self::Check(CheckArguments::from_matches(matches))
        }
    }

    /// The arguments of `tools release bump`, when that is the verb.
    #[must_use]
    pub const fn bump(&self) -> Option<&super::bump::cli::Arguments> {
        match self {
            Self::Bump(arguments) => Some(arguments),
            _ => None,
        }
    }

    /// The arguments of `tools release issue`, when that is the verb.
    #[must_use]
    pub const fn issue(&self) -> Option<&super::issue::cli::Arguments> {
        match self {
            Self::Issue(arguments) => Some(arguments),
            _ => None,
        }
    }

    /// The `--config` path, when given.
    #[must_use]
    pub fn config(&self) -> Option<&Path> {
        match self {
            Self::Check(arguments) => arguments.config(),
            Self::Tag(arguments) => arguments.config(),
            Self::Bump(arguments) => arguments.config(),
            Self::Issue(arguments) => arguments.config(),
            Self::Changelog(arguments) => arguments.config(),
            Self::Notes(arguments) => arguments.config(),
            Self::Arch(arguments) => arguments.config(),
            Self::Image(arguments) => arguments.config(),
            Self::Package(arguments) => arguments.config(),
        }
    }
}

/// The parsed arguments of `tools release check`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckArguments {
    config: Option<PathBuf>,
    tag: Option<String>,
}

impl CheckArguments {
    fn from_matches(matches: &ArgMatches) -> Self {
        Self {
            config: matches.get_one::<String>(CONFIG).map(PathBuf::from),
            tag: matches.get_one::<String>(TAG_FLAG).cloned(),
        }
    }

    /// The `--config` path, when given.
    #[must_use]
    pub fn config(&self) -> Option<&Path> {
        self.config.as_deref()
    }

    /// The tag given with `--tag`, which must be the release tag of the version.
    #[must_use]
    pub fn tag(&self) -> Option<&str> {
        self.tag.as_deref()
    }
}

/// What `tools release tag` is asked to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TagMode {
    /// `push <before> <after>`: a push moved the release branch from `before` to `after`.
    Push {
        /// The commit before the push (all zeros for a new branch).
        before: String,
        /// The pushed head.
        after: String,
    },
    /// `dispatch <tag> [<ref>]`: tag `ref` (default `HEAD`) as `tag`, or release an existing
    /// `tag`.
    Dispatch {
        /// The release tag.
        tag: String,
        /// The commit, branch or tag to tag, when given.
        reference: Option<String>,
    },
}

/// The parsed arguments of `tools release tag`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagArguments {
    config: Option<PathBuf>,
    mode: TagMode,
    dry_run: bool,
}

impl TagArguments {
    fn from_matches(matches: &ArgMatches) -> Self {
        let (mode, sub) = match matches.subcommand() {
            Some((DISPATCH, sub)) => (
                TagMode::Dispatch {
                    tag: value(sub, TAG_FLAG),
                    reference: sub.get_one::<String>(REF).cloned(),
                },
                sub,
            ),
            Some((_, sub)) => (
                TagMode::Push {
                    before: value(sub, BEFORE),
                    after: value(sub, AFTER),
                },
                sub,
            ),
            None => unreachable!("tools release tag requires push or dispatch"),
        };
        Self {
            config: sub.get_one::<String>(CONFIG).map(PathBuf::from),
            mode,
            dry_run: sub.get_flag(DRY_RUN),
        }
    }

    /// The `--config` path, when given.
    #[must_use]
    pub fn config(&self) -> Option<&Path> {
        self.config.as_deref()
    }

    /// Push or dispatch, with their operands.
    #[must_use]
    pub const fn mode(&self) -> &TagMode {
        &self.mode
    }

    /// With `--dry-run`: decide and report, but create, push and output nothing.
    #[must_use]
    pub const fn dry_run(&self) -> bool {
        self.dry_run
    }
}

fn value(matches: &ArgMatches, id: &str) -> String {
    matches.get_one::<String>(id).cloned().unwrap_or_default()
}

fn dry_run() -> Arg {
    Arg::new(DRY_RUN)
        .long(DRY_RUN)
        .action(ArgAction::SetTrue)
        .help("Decide and report what would happen without creating or pushing a tag or writing outputs")
}

/// The `release` noun with its verbs.
pub fn command() -> Command {
    Command::new("release")
        .about("Reports, checks, tags and bumps the release version declared under [release]")
        .subcommand_required(true)
        .arg_required_else_help(true)
        .subcommand(
            Command::new(CHECK)
                .about(
                    "Print the version, its tag and whether origin has that tag; with --tag, exit 1 unless the tag is the version's release tag",
                )
                .arg(
                    Arg::new(TAG_FLAG)
                        .long(TAG_FLAG)
                        .value_name("TAG")
                        .help(
                            "Release tag to check against the version (offline: origin is not queried)",
                        ),
                ),
        )
        .subcommand(
            Command::new(TAG)
                .about(
                    "Create and push the release tag (X.Y.Z, or X.Y.Z-rc.N as a pre-release); never move one",
                )
                .subcommand_required(true)
                .arg_required_else_help(true)
                .subcommand(
                    Command::new(PUSH)
                        .about(
                            "A push moved the release branch from BEFORE to AFTER: tag AFTER only when the push changed the version",
                        )
                        .arg(Arg::new(BEFORE).required(true).help("The commit before the push"))
                        .arg(Arg::new(AFTER).required(true).help("The pushed head"))
                        .arg(dry_run()),
                )
                .subcommand(
                    Command::new(DISPATCH)
                        .about(
                            "Recovery: create TAG at REF after checking the version there, or release TAG as it is when it exists (REF must then be its commit)",
                        )
                        .arg(Arg::new(TAG_FLAG).value_name("TAG").required(true).help("The release tag"))
                        .arg(
                            Arg::new(REF)
                                .value_name("REF")
                                .help("Commit, branch or tag to tag (default HEAD)"),
                        )
                        .arg(dry_run()),
                ),
        )
        .subcommand(super::bump::cli::command())
        .subcommand(super::issue::cli::command())
        .subcommand(super::changelog::cli::command())
        .subcommand(super::notes::cli::command())
        .subcommand(super::arch::cli::command())
        .subcommand(super::image::cli::command())
        .subcommand(super::package::cli::command())
}
