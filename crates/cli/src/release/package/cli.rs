//! The command line of `tools release package`.

use clap::{Arg, ArgMatches, Command};
use std::path::{Path, PathBuf};

use crate::cli::CONFIG;

/// The verb that archives the binaries of one target.
pub const PACKAGE: &str = "package";
const TAG: &str = "tag";
const TARGET: &str = "target";
const OUT: &str = "out";

/// The parsed arguments of `tools release package`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arguments {
    config: Option<PathBuf>,
    tag: String,
    target: String,
    out: PathBuf,
}

impl Arguments {
    /// Reads the arguments of the `package` verb (`matches` is its own).
    #[must_use]
    pub fn from_matches(matches: &ArgMatches) -> Self {
        let text = |id: &str| matches.get_one::<String>(id).cloned().unwrap_or_default();
        Self {
            config: matches.get_one::<String>(CONFIG).map(PathBuf::from),
            tag: text(TAG),
            target: text(TARGET),
            out: PathBuf::from(text(OUT)),
        }
    }

    /// The `--config` path, when given.
    #[must_use]
    pub fn config(&self) -> Option<&Path> {
        self.config.as_deref()
    }

    /// The release tag.
    #[must_use]
    pub fn tag(&self) -> &str {
        &self.tag
    }

    /// The target triple.
    #[must_use]
    pub fn target(&self) -> &str {
        &self.target
    }

    /// The directory the archive and its checksum are written to.
    #[must_use]
    pub fn out(&self) -> &Path {
        &self.out
    }
}

/// The `package` verb.
pub fn command() -> Command {
    Command::new(PACKAGE)
        .about(
            "Archive the [release.package] binaries and extra paths of one target as <name>-<tag>-<target>.tar.gz with a .sha256, after checking that each binary is statically linked",
        )
        .arg(
            Arg::new(TAG)
                .required(true)
                .value_name("TAG")
                .help("The release tag, X.Y.Z or X.Y.Z-rc.N behind the tag prefix"),
        )
        .arg(
            Arg::new(TARGET)
                .required(true)
                .value_name("TARGET")
                .help("The target triple, such as x86_64-unknown-linux-musl"),
        )
        .arg(
            Arg::new(OUT)
                .required(true)
                .value_name("OUT")
                .help("The directory to write the archive and its checksum to (created if missing)"),
        )
}
