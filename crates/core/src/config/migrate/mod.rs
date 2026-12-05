//! The one-shot rewrite of the removed `tools.toml` keys into `[workflow]`.
//!
//! Works on the text with `toml_edit`, so comments and layout survive. It never loads the file as
//! a [`Config`](super::Config): a file with removed keys does not load.

use toml_edit::{Array, ArrayOfTables, DocumentMut, InlineTable, Item, Table, Value, value};

use crate::workflow::{preset_audit_ids, preset_status_names, wrappable_params};

/// The default `[github.issues.rules] area_prefixes`, which the presets already ship.
const DEFAULT_AREA_PREFIXES: [&str; 1] = ["area:"];
/// The Effort limit the old Ready gate used, for the `builtin:tools` preset that ships none.
const EFFORT_LIMIT: i64 = 8;
const BASE_GATE: &str = "has_type && has_area && issue.milestone != null";
const PRIORITY_TERM: &str = "has(issue.fields.Priority)";
const EFFORT_TERM: &str = "has(issue.fields.Effort) && issue.fields.Effort <= params.effort_limit";

/// Why a file cannot be migrated.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MigrateError {
    /// The text is not TOML.
    #[error("tools.toml is not valid TOML: {0}")]
    Syntax(String),
    /// A key has a type the old schema never allowed.
    #[error("{0}")]
    Shape(String),
    /// A renaming `status_mapping` cannot be written as `[workflow].statuses` aliases.
    #[error("{0}; nothing was written")]
    Unaliasable(String),
}

/// The `[[workflow.audit]]` ids of the presets each old toggle switched, for the shadows that keep
/// a toggle that was off.
const THEMES: [(&str, &[&str]); 9] = [
    ("labels", &["not-one-type", "no-area"]),
    (
        "milestone",
        &[
            "no-milestone",
            "unreadable-milestone",
            "invalid-milestone-format",
        ],
    ),
    ("parent", &["no-parent", "closed-parent"]),
    (
        "release",
        &["parent-earlier-release", "blocks-earlier-release"],
    ),
    ("cycle", &["blocked-by-cycle"]),
    ("membership", &["not-in-project"]),
    ("priority", &["no-priority"]),
    ("effort", &["no-effort", "effort-over-limit"]),
    ("require_parent", &["no-parent", "closed-parent"]),
];

/// What a file still needs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    /// Keys `tools config migrate` would rewrite or remove.
    pub pending: Vec<String>,
}

/// A rewritten file and what changed in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Migration {
    /// The new text; equal to the input when nothing changed.
    pub text: String,
    /// One line per change, and the behaviour changes to know about.
    pub notes: Vec<String>,
}

impl Migration {
    /// Whether the rewrite changed the file.
    #[must_use]
    pub const fn changed(&self) -> bool {
        !self.notes.is_empty()
    }
}

/// Which old keys `contents` still carries.
///
/// # Errors
///
/// [`MigrateError::Syntax`] when the text is not TOML.
pub fn inspect(contents: &str) -> Result<Report, MigrateError> {
    let doc = parse(contents)?;
    let mut report = Report::default();
    for name in wrappable(contents)? {
        report.pending.push(format!(
            "[workflow.params] {name} is a single value where the preset has a list"
        ));
    }
    if status_mapping(&doc).is_some() {
        report.pending.push(
            "[github.project.status_mapping] is removed: renamed board columns are `column` aliases in [workflow].statuses"
                .to_owned(),
        );
    }
    if rules(&doc).is_some() {
        report.pending.push(
            "[github.issues.rules] is removed: the audit runs the [[workflow.audit]] rules of [workflow]"
                .to_owned(),
        );
    }
    Ok(report)
}

/// Rewrites `contents`: turns `status_mapping` into `[workflow].statuses` column aliases, wraps in a list a `[workflow.params]` value given
/// as a single value where the preset has a list of its kind, derives `[workflow]` from
/// `[github.issues.rules]` when the file has no `[workflow]` block yet, shadows with
/// `when = 'false'` the preset audit rules of every toggle that was off, and removes the rules
/// table. A second run changes nothing.
///
/// # Errors
///
/// [`MigrateError::Unaliasable`] when a renaming `status_mapping` has no `[workflow]` to carry
/// its aliases or names a status the workflow does not declare, [`MigrateError::Syntax`] or
/// [`MigrateError::Shape`] for text the old schema never accepted. Nothing is returned to write.
pub fn migrate(contents: &str) -> Result<Migration, MigrateError> {
    let mut doc = parse(contents)?;
    let mut notes = Vec::new();
    wrap_params(&mut doc, &wrappable(contents)?, &mut notes);
    if let Some(old) = rules(&doc).map(OldRules::read).transpose()? {
        if !doc.contains_key("workflow") {
            doc.insert("workflow", Item::Table(old.workflow(&mut notes)));
        }
        shadow_disabled(&mut doc, &old, &mut notes)?;
        drop_rules(&mut doc, &mut notes);
    }
    drop_status_mapping(&mut doc, &mut notes)?;
    let text = if notes.is_empty() {
        contents.to_owned()
    } else {
        doc.to_string()
    };
    Ok(Migration { text, notes })
}

fn parse(contents: &str) -> Result<DocumentMut, MigrateError> {
    contents
        .parse()
        .map_err(|error: toml_edit::TomlError| MigrateError::Syntax(error.to_string()))
}

/// The `[workflow.params]` values that are a single value where the preset has a list they fit
/// once wrapped.
fn wrappable(contents: &str) -> Result<Vec<String>, MigrateError> {
    let file: toml::Table =
        toml::from_str(contents).map_err(|error| MigrateError::Syntax(error.to_string()))?;
    Ok(file
        .get("workflow")
        .and_then(toml::Value::as_table)
        .map(wrappable_params)
        .unwrap_or_default())
}

/// Wraps each named param in a one-element list, keeping its comments.
fn wrap_params(doc: &mut DocumentMut, names: &[String], notes: &mut Vec<String>) {
    let Some(params) = doc
        .get_mut("workflow")
        .and_then(|workflow| workflow.get_mut("params"))
        .and_then(Item::as_table_like_mut)
    else {
        return;
    };
    for name in names {
        let Some(item) = params.get_mut(name) else {
            continue;
        };
        let Some(mut single) = item.as_value().cloned() else {
            continue;
        };
        let decor = std::mem::take(single.decor_mut());
        let mut list = Array::new();
        list.push_formatted(single);
        *list.decor_mut() = decor;
        *item = Item::Value(Value::Array(list));
        notes.push(format!(
            "[workflow.params] {name} -> a list, as the preset ships it"
        ));
    }
}

fn status_mapping(doc: &DocumentMut) -> Option<&Item> {
    doc.get("github")?.get("project")?.get("status_mapping")
}

fn rules(doc: &DocumentMut) -> Option<&Item> {
    doc.get("github")?.get("issues")?.get("rules")
}

/// Appends a `when = 'false'` shadow for each preset audit rule an off toggle switched off, unless
/// the file already has a local rule with that id.
fn shadow_disabled(
    doc: &mut DocumentMut,
    old: &OldRules,
    notes: &mut Vec<String>,
) -> Result<(), MigrateError> {
    let Some(workflow) = doc.get_mut("workflow").and_then(Item::as_table_mut) else {
        return Err(MigrateError::Shape(
            "[workflow] must be a table to receive [[workflow.audit]] shadows".to_owned(),
        ));
    };
    let shipped = workflow
        .get("extends")
        .and_then(Item::as_str)
        .map(preset_audit_ids)
        .unwrap_or_default();
    let audits = workflow
        .entry("audit")
        .or_insert(Item::ArrayOfTables(ArrayOfTables::new()))
        .as_array_of_tables_mut()
        .ok_or_else(|| {
            MigrateError::Shape("[workflow] audit must be an array of tables".to_owned())
        })?;
    for (toggle, ids) in THEMES {
        if old.toggles.get(toggle).copied() != Some(false) {
            continue;
        }
        for id in ids {
            let local = audits
                .iter()
                .any(|rule| rule.get("id").and_then(Item::as_str) == Some(id));
            if local || !shipped.iter().any(|shipped| shipped == id) {
                continue;
            }
            let mut rule = Table::new();
            rule.insert("id", value(*id));
            rule.insert("when", value("false"));
            rule.insert(
                "message",
                value(format!(
                    "disabled by tools config migrate: the old toggle {toggle} was false"
                )),
            );
            audits.push(rule);
            notes.push(format!(
                "{toggle} = false -> [[workflow.audit]] \"{id}\" shadowed with when = 'false'"
            ));
        }
    }
    if audits.is_empty() {
        workflow.remove("audit");
    }
    Ok(())
}

/// Removes `[github.issues.rules]`, and `[github.issues]` when nothing else is left in it.
fn drop_rules(doc: &mut DocumentMut, notes: &mut Vec<String>) {
    let Some(github) = doc.get_mut("github").and_then(Item::as_table_like_mut) else {
        return;
    };
    let empty = github
        .get_mut("issues")
        .and_then(Item::as_table_like_mut)
        .is_some_and(|issues| {
            issues.remove("rules");
            issues.is_empty()
        });
    if empty {
        github.remove("issues");
    }
    notes.push(
        "removed [github.issues.rules] (the audit runs the [[workflow.audit]] rules)".to_owned(),
    );
}

fn drop_status_mapping(doc: &mut DocumentMut, notes: &mut Vec<String>) -> Result<(), MigrateError> {
    let Some(mapping) = status_mapping(doc) else {
        return Ok(());
    };
    let pairs = mapping.as_table_like().ok_or_else(|| {
        MigrateError::Shape("[github.project.status_mapping] must be a table".to_owned())
    })?;
    let mut renames: Vec<(String, String)> = Vec::new();
    for (column, status) in pairs.iter() {
        let status = status.as_str().ok_or_else(|| {
            MigrateError::Shape(format!(
                "[github.project.status_mapping] \"{column}\" must be a string"
            ))
        })?;
        if column.trim().is_empty() || column.trim() == status.trim() {
            continue; // an empty column was ignored; an exact repeat of the name says nothing
        }
        if let Some((other, _)) = renames.iter().find(|(_, seen)| seen == status.trim()) {
            return Err(MigrateError::Unaliasable(format!(
                "[github.project.status_mapping] maps both \"{other}\" and \"{column}\" to \"{status}\"; a status has one board column"
            )));
        }
        renames.push((column.trim().to_owned(), status.trim().to_owned()));
    }
    if !renames.is_empty() {
        alias_statuses(doc, &renames, notes)?;
    }
    if let Some(project) = doc
        .get_mut("github")
        .and_then(|github| github.get_mut("project"))
        .and_then(Item::as_table_like_mut)
    {
        project.remove("status_mapping");
    }
    notes.push("removed [github.project.status_mapping] (see [workflow].statuses)".to_owned());
    Ok(())
}

/// Gives each `(column, status)` a `{ name, column }` entry in `[workflow].statuses`, writing the
/// preset's list out first when the file declares none.
fn alias_statuses(
    doc: &mut DocumentMut,
    renames: &[(String, String)],
    notes: &mut Vec<String>,
) -> Result<(), MigrateError> {
    let unaliasable = |reason: &str| {
        MigrateError::Unaliasable(format!(
            "[github.project.status_mapping] renames board columns ({}) but {reason}",
            renames
                .iter()
                .map(|(column, status)| format!("\"{column}\" = \"{status}\""))
                .collect::<Vec<_>>()
                .join(", ")
        ))
    };
    let workflow = doc
        .get_mut("workflow")
        .and_then(Item::as_table_like_mut)
        .ok_or_else(|| unaliasable("the file has no [workflow] block to carry the aliases"))?;
    if workflow.get("statuses").is_none() {
        let extends = workflow
            .get("extends")
            .and_then(Item::as_str)
            .unwrap_or_default()
            .to_owned();
        let names = preset_status_names(&extends);
        if names.is_empty() {
            return Err(unaliasable(
                "[workflow] declares no statuses and extends no builtin preset",
            ));
        }
        let list: Array = names.iter().collect();
        workflow.insert("statuses", value(list));
        notes.push(format!(
            "wrote [workflow].statuses from {extends} to carry the column aliases"
        ));
    }
    let statuses = workflow
        .get_mut("statuses")
        .and_then(Item::as_array_mut)
        .ok_or_else(|| unaliasable("[workflow].statuses is not a list"))?;
    for (column, status) in renames {
        let entry = statuses
            .iter_mut()
            .find(|entry| entry_name(entry) == Some(status.as_str()))
            .ok_or_else(|| {
                unaliasable(&format!(
                    "[workflow].statuses does not declare \"{status}\""
                ))
            })?;
        if let Some(table) = entry.as_inline_table_mut() {
            table.insert("column", column.as_str().into());
        } else {
            let mut table = InlineTable::new();
            table.insert("name", status.as_str().into());
            table.insert("column", column.as_str().into());
            *entry = Value::InlineTable(table);
        }
        notes.push(format!(
            "status \"{status}\" is read from and written to board column \"{column}\""
        ));
    }
    Ok(())
}

fn entry_name(entry: &Value) -> Option<&str> {
    match entry {
        Value::InlineTable(table) => table.get("name").and_then(Value::as_str),
        other => other.as_str(),
    }
}

/// The keys of `[github.issues.rules]` the migration reads.
struct OldRules {
    /// Every boolean toggle as written, by key.
    toggles: std::collections::BTreeMap<String, bool>,
    parent: bool,
    membership: bool,
    priority: bool,
    effort: bool,
    area_prefixes: Vec<String>,
    milestone_format: Option<String>,
}

impl OldRules {
    fn read(item: &Item) -> Result<Self, MigrateError> {
        let rules = item.as_table_like().ok_or_else(|| {
            MigrateError::Shape("[github.issues.rules] must be a table".to_owned())
        })?;
        let flag = |keys: &[&str], default: bool| -> Result<bool, MigrateError> {
            keys.iter()
                .find_map(|key| rules.get(key).map(|found| (key, found)))
                .map_or(Ok(default), |(key, found)| {
                    found.as_bool().ok_or_else(|| {
                        MigrateError::Shape(format!(
                            "[github.issues.rules] {key} must be a boolean"
                        ))
                    })
                })
        };
        let area_prefixes = match rules.get("area_prefixes") {
            None => DEFAULT_AREA_PREFIXES.map(str::to_owned).to_vec(),
            Some(found) => found
                .as_array()
                .and_then(|array| {
                    array
                        .iter()
                        .map(|entry| entry.as_str().map(str::to_owned))
                        .collect()
                })
                .ok_or_else(|| {
                    MigrateError::Shape(
                        "[github.issues.rules] area_prefixes must be a list of strings".to_owned(),
                    )
                })?,
        };
        let milestone_format = match rules.get("milestone_format") {
            None => None,
            Some(found) => Some(found.as_str().map(str::to_owned).ok_or_else(|| {
                MigrateError::Shape(
                    "[github.issues.rules] milestone_format must be a string".to_owned(),
                )
            })?),
        };
        let mut toggles = std::collections::BTreeMap::new();
        for (toggle, _) in THEMES {
            if rules.get(toggle).is_some() {
                toggles.insert(toggle.to_owned(), flag(&[toggle], true)?);
            }
        }
        for toggle in ["priority", "effort"] {
            toggles.insert(toggle.to_owned(), flag(&[toggle], false)?);
        }
        Ok(Self {
            toggles,
            parent: flag(&["parent", "require_parent"], true)?,
            membership: flag(&["membership"], true)?,
            priority: flag(&["priority"], false)?,
            effort: flag(&["effort"], false)?,
            area_prefixes,
            milestone_format: milestone_format.filter(|format| format != "semver"),
        })
    }

    fn workflow(&self, notes: &mut Vec<String>) -> Table {
        let standalone = !self.parent && !self.membership;
        let preset = if standalone { "tools" } else { "cosmo" };
        let mut workflow = Table::new();
        workflow.insert("extends", value(format!("builtin:{preset}")));
        notes.push(format!(
            "added [workflow] extends = \"builtin:{preset}\" (parent = {}, membership = {})",
            self.parent, self.membership
        ));

        let mut params = Table::new();
        if self.area_prefixes != DEFAULT_AREA_PREFIXES {
            let list: Array = self.area_prefixes.iter().collect();
            params.insert("area_prefix", value(list));
            notes.push("area_prefixes -> [workflow.params] area_prefix".to_owned());
        }
        if let Some(format) = &self.milestone_format {
            params.insert("milestone_format", value(format));
            notes.push(
                "milestone_format -> [workflow.params] milestone_format (read by the audit rules)"
                    .to_owned(),
            );
        }

        let mut facts = Table::new();
        let strict_cosmo = self.priority && self.effort;
        let relaxed = if standalone {
            self.priority || self.effort
        } else {
            !strict_cosmo
        };
        if relaxed {
            let mut terms = vec![BASE_GATE];
            if self.priority {
                terms.push(PRIORITY_TERM);
            }
            if self.effort {
                terms.push(EFFORT_TERM);
                if standalone {
                    params.insert("effort_limit", value(EFFORT_LIMIT));
                }
            }
            facts.insert("triaged", value(terms.join(" && ")));
            if let Some(mut key) = facts.key_mut("triaged") {
                key.leaf_decor_mut().set_prefix(format!(
                    "# Ready gate of the old toggles (priority = {}, effort = {}); \
                     builtin:cosmo alone requires both Priority and Effort.\n",
                    self.priority, self.effort
                ));
            }
            notes.push(format!(
                "priority = {}, effort = {} -> [workflow.facts] triaged shadows the preset gate",
                self.priority, self.effort
            ));
        }
        if !params.is_empty() {
            workflow.insert("params", Item::Table(params));
        }
        if !facts.is_empty() {
            workflow.insert("facts", Item::Table(facts));
        }
        workflow
    }
}

#[cfg(test)]
mod tests;
