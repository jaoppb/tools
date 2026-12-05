//! The statuses of a workflow as validated values.
//!
//! A [`StatusName`] exists only if the [`Statuses`] it came from declares it, so
//! no code path writes a column the workflow does not know.

use std::fmt;

/// A status declared by a workflow: the name of a Project Status option.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StatusName(String);

impl StatusName {
    /// The name as the Project spells it.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for StatusName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl PartialEq<str> for StatusName {
    fn eq(&self, other: &str) -> bool {
        self.0 == other
    }
}

impl PartialEq<&str> for StatusName {
    fn eq(&self, other: &&str) -> bool {
        self.0 == *other
    }
}

/// Why a set of [`Statuses`] cannot be built.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StatusesError {
    /// No status is declared.
    #[error("no statuses are declared")]
    Empty,
    /// A declared name is blank.
    #[error("a status name is blank")]
    Blank,
    /// The default is not one of the declared names.
    #[error("default status {0:?} is not declared")]
    UndeclaredDefault(String),
    /// A status names a blank board column.
    #[error("the board column of status {0:?} is blank")]
    BlankColumn(String),
    /// A board column is claimed by two statuses.
    #[error("board column {0:?} is claimed by more than one status")]
    DuplicateColumn(String),
    /// A status is renamed to the name of another status.
    #[error("the board column {column:?} of status {status:?} is also the name of another status")]
    ColumnIsStatus {
        /// The alias.
        column: String,
        /// The status that carries it.
        status: String,
    },
}

/// A name that no declared status matches.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0:?} is not a declared status")]
pub struct UnknownStatus(pub String);

/// The declared statuses of a workflow and the one a card without a Status has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Statuses {
    names: Vec<StatusName>,
    /// The board column of each name, same order: its alias or the name itself.
    columns: Vec<String>,
    default: StatusName,
    /// Accepts any non-blank name: for readers that only need membership.
    open: bool,
}

impl Statuses {
    /// The declared `names`, in board order, with `default` among them.
    /// Names are trimmed and repeats are kept once.
    ///
    /// # Errors
    ///
    /// [`StatusesError`] when there are no names, a name is blank or `default`
    /// is not declared.
    pub fn new<S: AsRef<str>>(names: &[S], default: &str) -> Result<Self, StatusesError> {
        let entries: Vec<(&str, Option<&str>)> =
            names.iter().map(|name| (name.as_ref(), None)).collect();
        Self::with_columns(&entries, default)
    }

    /// The declared `(name, column)` pairs, in board order, with `default` among the names. A
    /// status without a column lives in the board column spelled like its name. Names and
    /// columns are trimmed and a repeated name is kept once (its first column).
    ///
    /// # Errors
    ///
    /// [`StatusesError`] when there are no names, a name or column is blank, a column is shared,
    /// an alias is another status's name, or `default` is not declared.
    pub fn with_columns(
        entries: &[(&str, Option<&str>)],
        default: &str,
    ) -> Result<Self, StatusesError> {
        let mut declared: Vec<StatusName> = Vec::new();
        let mut columns: Vec<String> = Vec::new();
        for (name, column) in entries {
            let trimmed = name.trim();
            if trimmed.is_empty() {
                return Err(StatusesError::Blank);
            }
            let column = match column.map(str::trim) {
                Some("") => return Err(StatusesError::BlankColumn(trimmed.to_owned())),
                Some(alias) => alias,
                None => trimmed,
            };
            if !declared.iter().any(|seen| seen == trimmed) {
                declared.push(StatusName(trimmed.to_owned()));
                columns.push(column.to_owned());
            }
        }
        for (index, column) in columns.iter().enumerate() {
            if declared
                .iter()
                .any(|other| other != declared[index].as_str() && other == column.as_str())
            {
                return Err(StatusesError::ColumnIsStatus {
                    column: column.clone(),
                    status: declared[index].to_string(),
                });
            }
            if columns[..index].contains(column) {
                return Err(StatusesError::DuplicateColumn(column.clone()));
            }
        }
        if declared.is_empty() {
            return Err(StatusesError::Empty);
        }
        let default = declared
            .iter()
            .find(|status| *status == default.trim())
            .cloned()
            .ok_or_else(|| StatusesError::UndeclaredDefault(default.to_owned()))?;
        Ok(Self {
            names: declared,
            columns,
            default,
            open: false,
        })
    }

    /// No declared vocabulary: every non-blank name is accepted and a card
    /// without a Status is "No status". For readers that only need to know
    /// which issues are cards, such as the audit; never for writing.
    // TODO(#59): the audit stops reading Status and this mode goes with it.
    #[must_use]
    pub fn undeclared() -> Self {
        Self {
            names: Vec::new(),
            columns: Vec::new(),
            default: StatusName("No status".to_owned()),
            open: true,
        }
    }

    /// The declared status spelled `raw` (surrounding blanks ignored).
    ///
    /// # Errors
    ///
    /// [`UnknownStatus`] when no declared status has that name.
    pub fn parse(&self, raw: &str) -> Result<StatusName, UnknownStatus> {
        let trimmed = raw.trim();
        if self.open && !trimmed.is_empty() {
            return Ok(StatusName(trimmed.to_owned()));
        }
        self.names
            .iter()
            .find(|status| *status == trimmed)
            .cloned()
            .ok_or_else(|| UnknownStatus(raw.to_owned()))
    }

    /// The status whose board column is spelled `raw` (surrounding blanks ignored): what a card's
    /// Status option names. A status's own name does not match when it has a different column.
    ///
    /// # Errors
    ///
    /// [`UnknownStatus`] when no declared status lives in that column.
    pub fn from_column(&self, raw: &str) -> Result<StatusName, UnknownStatus> {
        let trimmed = raw.trim();
        if self.open && !trimmed.is_empty() {
            return Ok(StatusName(trimmed.to_owned()));
        }
        self.columns
            .iter()
            .position(|column| column == trimmed)
            .map(|index| self.names[index].clone())
            .ok_or_else(|| UnknownStatus(raw.to_owned()))
    }

    /// The board column `status` is read from and written to: its alias or its name.
    #[must_use]
    pub fn column_of<'a>(&'a self, status: &'a StatusName) -> &'a str {
        self.names
            .iter()
            .position(|name| name == status)
            .map_or(status.as_str(), |index| self.columns[index].as_str())
    }

    /// The status of a card the board has no Status for.
    #[must_use]
    pub const fn default_status(&self) -> &StatusName {
        &self.default
    }

    /// The board column of every declared status, in board order: its alias or its name.
    pub fn columns(&self) -> impl Iterator<Item = &str> {
        self.columns.iter().map(String::as_str)
    }

    /// The declared statuses in board order.
    pub fn iter(&self) -> impl Iterator<Item = &StatusName> {
        self.names.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board() -> Statuses {
        Statuses::new(&["Todo", " Doing ", "Done", "Todo"], "Todo").expect("valid")
    }

    #[test]
    fn a_declared_name_parses_and_repeats_collapse() {
        let statuses = board();
        assert_eq!(statuses.iter().count(), 3);
        assert_eq!(statuses.parse(" Doing").expect("declared"), "Doing");
    }

    #[test]
    fn an_undeclared_name_is_refused() {
        assert_eq!(
            board().parse("doing"),
            Err(UnknownStatus("doing".to_owned()))
        );
    }

    fn aliased() -> Statuses {
        Statuses::with_columns(
            &[
                ("Backlog", Some("Todo")),
                ("In progress", Some(" Doing ")),
                ("Done", None),
            ],
            "Backlog",
        )
        .expect("valid")
    }

    #[test]
    fn a_card_is_read_through_its_column_and_written_back_to_it() {
        let statuses = aliased();
        let status = statuses.from_column("Doing").expect("aliased column");
        assert_eq!(status, "In progress");
        assert_eq!(statuses.column_of(&status), "Doing");
        let done = statuses.from_column("Done").expect("own name");
        assert_eq!(statuses.column_of(&done), "Done");
    }

    #[test]
    fn the_name_of_an_aliased_status_is_not_a_column() {
        assert!(aliased().from_column("In progress").is_err());
        assert!(aliased().from_column("Backlog").is_err());
        assert!(aliased().parse("In progress").is_ok());
    }

    #[test]
    fn bad_aliases_are_refused() {
        let with = |entries: &[(&str, Option<&str>)]| Statuses::with_columns(entries, "A");
        assert_eq!(
            with(&[("A", Some("X")), ("B", Some("X"))]),
            Err(StatusesError::DuplicateColumn("X".to_owned()))
        );
        assert_eq!(
            with(&[("A", Some("B")), ("B", None)]),
            Err(StatusesError::ColumnIsStatus {
                column: "B".to_owned(),
                status: "A".to_owned()
            })
        );
        assert_eq!(
            with(&[("A", Some(" "))]),
            Err(StatusesError::BlankColumn("A".to_owned()))
        );
        assert!(with(&[("A", Some("A")), ("B", None)]).is_ok());
    }

    #[test]
    fn the_default_must_be_declared() {
        assert_eq!(
            Statuses::new(&["A"], "B"),
            Err(StatusesError::UndeclaredDefault("B".to_owned()))
        );
        assert_eq!(Statuses::new::<&str>(&[], "A"), Err(StatusesError::Empty));
        assert_eq!(Statuses::new(&[" "], "A"), Err(StatusesError::Blank));
    }
}
