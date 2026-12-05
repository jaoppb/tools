//! The real [`SettingsPort`]: the Project settings read and written through `gh`.

use serde_json::{Value, json};

use crate::adapters::github::error::GhError;
use crate::adapters::github::parse::{
    parse_created_project, parse_owner_projects, parse_project_settings, parse_projects_owner,
    parse_repository_id,
};
use crate::adapters::github::query;
use crate::adapters::github::runner::GhRunner;
use crate::adapters::github::target::Target;
use crate::application::{CreatePort, SettingsError, SettingsPort};
use crate::domain::Repo;
use crate::domain::project::{
    FieldDiff, FieldKind, IterationConfig, Layout, OptionWrite, ProjectState, ViewSpec, Visibility,
};

/// The REST API version that can create Project views.
const VIEWS_API_VERSION: &str = "2026-03-10";

/// Reads and writes the settings of one Project through a `gh` runner.
#[derive(Debug, Clone)]
pub struct GhProjectSettings {
    runner: GhRunner,
    target: Target,
}

impl GhProjectSettings {
    /// The Project of `target`, reached through the installed `gh`.
    #[must_use]
    pub fn new(target: Target) -> Self {
        Self::with_runner(GhRunner::default(), target)
    }

    /// The Project of `target`, reached through this runner.
    #[must_use]
    pub const fn with_runner(runner: GhRunner, target: Target) -> Self {
        Self { runner, target }
    }

    fn read_state(&self) -> Result<ProjectState, GhError> {
        self.target.required_project()?;
        let reply = self
            .runner
            .graphql(&query::project_settings(&self.target), &[])?;
        parse_project_settings(&reply)
    }

    fn write(&self, what: &str, result: Result<String, GhError>) -> Result<(), SettingsError> {
        result
            .map(|_| ())
            .map_err(|error| SettingsError::Write(format!("failed to {what}: {error}")))
    }
}

impl GhProjectSettings {
    /// `POST <owner>/projectsV2/<number>/views`, the owner being `users/<id>` or `orgs/<login>`.
    fn views_endpoint(&self) -> Result<String, GhError> {
        let login = self.target.owner();
        let account = self.runner.rest_get(&format!("users/{login}"))?;
        let owner = parse_projects_owner(&account, login)?;
        Ok(format!(
            "{owner}/projectsV2/{}/views",
            self.target.required_project()?
        ))
    }
}

impl GhProjectSettings {
    fn owner_projects(&self) -> Result<(String, Vec<(u32, String)>), GhError> {
        let reply = self
            .runner
            .graphql(&query::owner_projects(&self.target), &[])?;
        parse_owner_projects(&reply)
    }
}

impl CreatePort for GhProjectSettings {
    fn numbers_titled(&self, title: &str) -> Result<Vec<u32>, SettingsError> {
        let (_, projects) = self.owner_projects().map_err(|error| {
            SettingsError::Read(format!(
                "cannot list the Projects of {}: {error}",
                self.target.owner()
            ))
        })?;
        Ok(projects
            .into_iter()
            .filter(|(_, existing)| existing == title)
            .map(|(number, _)| number)
            .collect())
    }

    fn create(&self, title: &str) -> Result<u32, SettingsError> {
        let created = self.owner_projects().and_then(|(owner, _)| {
            let fields = [format!("owner={owner}"), format!("title={title}")];
            let reply = self.runner.graphql(query::CREATE_PROJECT, &fields)?;
            parse_created_project(&reply)
        });
        created.map_err(|error| {
            SettingsError::Write(format!("failed to create the Project '{title}': {error}"))
        })
    }
}

impl SettingsPort for GhProjectSettings {
    fn read(&self) -> Result<ProjectState, SettingsError> {
        self.read_state().map_err(|error| {
            SettingsError::Read(format!(
                "cannot read Project #{} of {}: {error}; create the Project (or grant the token access to it), then rerun",
                self.target.project().unwrap_or_default(),
                self.target.owner()
            ))
        })
    }

    fn set_title(&self, project: &ProjectState, title: &str) -> Result<(), SettingsError> {
        let fields = [format!("project={}", project.id), format!("title={title}")];
        self.write(
            &format!("set the Project title to '{title}'"),
            self.runner.graphql(query::UPDATE_PROJECT_TITLE, &fields),
        )
    }

    fn set_visibility(
        &self,
        project: &ProjectState,
        visibility: Visibility,
    ) -> Result<(), SettingsError> {
        let input = json!({ "projectId": project.id, "public": visibility.is_public() });
        self.write(
            &format!("make the Project {visibility}"),
            self.runner
                .graphql_json(query::SET_PROJECT_VISIBILITY, &json!({ "input": input })),
        )
    }

    fn link(&self, project: &ProjectState, repo: &Repo) -> Result<(), SettingsError> {
        let what = format!("link {}/{}", repo.owner(), repo.name());
        let id = self
            .runner
            .graphql(&query::repository_id(&self.target, repo), &[])
            .and_then(|reply| parse_repository_id(&reply))
            .map_err(|error| SettingsError::Write(format!("failed to {what}: {error}")))?;
        let fields = [
            format!("project={}", project.id),
            format!("repository={id}"),
        ];
        self.write(&what, self.runner.graphql(query::LINK_PROJECT, &fields))
    }

    fn create_view(&self, project: &ProjectState, view: &ViewSpec) -> Result<(), SettingsError> {
        let what = format!("create view '{}'", view.name);
        let body = view_body(project, view)
            .map_err(|reason| SettingsError::Write(format!("failed to {what}: {reason}")))?;
        let posted = self.views_endpoint().and_then(|endpoint| {
            self.runner
                .rest_post_versioned(&endpoint, &body.to_string(), VIEWS_API_VERSION)
        });
        self.write(&what, posted)
    }

    fn apply_field(&self, project: &ProjectState, diff: &FieldDiff) -> Result<(), SettingsError> {
        match diff {
            FieldDiff::Delete { id, name, .. } => self.write(
                &format!("delete field '{name}'"),
                self.runner
                    .graphql(query::DELETE_PROJECT_FIELD, &[format!("field={id}")]),
            ),
            _ => match field_input(&project.id, diff) {
                Some((mutation, input)) => self.write(
                    &diff.to_string(),
                    self.runner
                        .graphql_json(mutation, &json!({ "input": input })),
                ),
                None => Ok(()),
            },
        }
    }
}

/// The mutation and its `input` for a field create or update; `None` for anything else.
#[must_use]
pub(crate) fn field_input(project: &str, diff: &FieldDiff) -> Option<(&'static str, Value)> {
    match diff {
        FieldDiff::Create(field) => {
            let mut input = json!({
                "projectId": project,
                "dataType": data_type(field.kind),
                "name": field.name,
            });
            if field.kind.has_options() && !field.options.is_empty() {
                let options: Vec<Value> = field
                    .options
                    .iter()
                    .map(|option| {
                        json!({
                            "name": option.name,
                            "color": option.color.unwrap_or(crate::domain::project::Color::Gray).as_str(),
                            "description": option.description.clone().unwrap_or_default(),
                        })
                    })
                    .collect();
                input[options_key(field.kind)] = Value::Array(options);
            }
            if let Some(config) = &field.iteration {
                input["iterationConfiguration"] = iteration(config, &[]);
            }
            Some((query::CREATE_PROJECT_FIELD, input))
        }
        FieldDiff::Update {
            id,
            desired,
            options,
            iteration: config,
            ..
        } => {
            let mut input = json!({ "fieldId": id, "name": desired.name });
            if let Some(options) = options {
                input[options_key(desired.kind)] =
                    Value::Array(options.iter().map(option_write).collect());
            }
            if let Some((config, iterations)) = config {
                let kept: Vec<Value> = iterations
                    .iter()
                    .map(|it| {
                        json!({
                            "id": it.id,
                            "title": it.title,
                            "startDate": it.start_date,
                            "duration": it.duration,
                        })
                    })
                    .collect();
                input["iterationConfiguration"] = iteration(config, &kept);
            }
            Some((query::UPDATE_PROJECT_FIELD, input))
        }
        _ => None,
    }
}

/// The REST body that creates `view`, its fields named by their numeric ids.
pub(crate) fn view_body(project: &ProjectState, view: &ViewSpec) -> Result<Value, String> {
    let id = |name: &str| -> Result<u64, String> {
        project
            .fields
            .iter()
            .find(|field| field.name.eq_ignore_ascii_case(name))
            .and_then(|field| field.database_id)
            .ok_or_else(|| format!("field '{name}' is not on the Project"))
    };
    let layout = match view.layout {
        Layout::Board => "board",
        Layout::Table => "table",
        Layout::Roadmap => "roadmap",
    };
    let mut body = json!({ "name": view.name, "layout": layout });
    if let Some(filter) = &view.filter {
        body["filter"] = json!(filter);
    }
    if let Some(fields) = &view.visible_fields {
        let ids = fields
            .iter()
            .map(|name| id(name))
            .collect::<Result<Vec<_>, _>>()?;
        body["visible_fields"] = json!(ids);
    }
    if let Some(sort) = &view.sort_by {
        let pairs = sort
            .iter()
            .map(|criterion| Ok(json!([id(&criterion.field)?, criterion.direction.as_str()])))
            .collect::<Result<Vec<_>, String>>()?;
        body["sort_by"] = Value::Array(pairs);
    }
    if let Some(group) = &view.group_by {
        body["group_by"] = json!([id(group)?]);
    }
    if let Some(column) = &view.vertical_group_by {
        body["vertical_group_by"] = json!([id(column)?]);
    }
    Ok(body)
}

const fn data_type(kind: FieldKind) -> &'static str {
    match kind {
        FieldKind::Text => "TEXT",
        FieldKind::Number => "NUMBER",
        FieldKind::Date => "DATE",
        FieldKind::SingleSelect => "SINGLE_SELECT",
        FieldKind::MultiSelect => "MULTI_SELECT",
        FieldKind::Iteration => "ITERATION",
    }
}

const fn options_key(kind: FieldKind) -> &'static str {
    match kind {
        FieldKind::MultiSelect => "multiSelectOptions",
        _ => "singleSelectOptions",
    }
}

fn option_write(option: &OptionWrite) -> Value {
    let mut value = json!({
        "name": option.name,
        "color": option.color.as_str(),
        "description": option.description,
    });
    if let Some(id) = &option.id {
        value["id"] = Value::String(id.clone());
    }
    value
}

fn iteration(config: &IterationConfig, iterations: &[Value]) -> Value {
    json!({
        "startDate": config.start_date,
        "duration": config.duration,
        "iterations": iterations,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::project::{Color, FieldSpec, OptionSpec};

    #[test]
    fn a_view_body_names_fields_by_their_numeric_ids() {
        let mut project = ProjectState::new("PVT", 10, "Tools");
        let mut status =
            crate::domain::project::ProjectField::new("S", "Status", FieldKind::SingleSelect);
        status.database_id = Some(71);
        let mut effort =
            crate::domain::project::ProjectField::new("E", "Effort", FieldKind::Number);
        effort.database_id = Some(72);
        project.fields = vec![status, effort];
        let mut view = ViewSpec::new("Board", Layout::Board);
        view.filter = Some("is:open".into());
        view.visible_fields = Some(vec!["Effort".into()]);
        view.sort_by = Some(vec![crate::domain::project::SortBy {
            field: "effort".into(),
            direction: crate::domain::project::Direction::Desc,
        }]);
        let body = view_body(&project, &view.for_creation()).expect("resolves");
        assert_eq!(
            body,
            json!({
                "name": "Board",
                "layout": "board",
                "filter": "is:open",
                "visible_fields": [72],
                "sort_by": [[72, "desc"]],
                "vertical_group_by": [71],
            })
        );
        view.group_by = Some("Nope".into());
        assert!(view_body(&project, &view).is_err());
    }

    #[test]
    fn a_created_select_field_carries_its_options_with_defaults() {
        let mut field = FieldSpec::new("Priority", FieldKind::SingleSelect)
            .with_options(vec![OptionSpec::named("P0")]);
        field.options[0].color = Some(Color::Red);
        let (mutation, input) = field_input("PVT", &FieldDiff::Create(field)).expect("a create");
        assert_eq!(mutation, query::CREATE_PROJECT_FIELD);
        assert_eq!(
            input,
            json!({
                "projectId": "PVT",
                "dataType": "SINGLE_SELECT",
                "name": "Priority",
                "singleSelectOptions": [{ "name": "P0", "color": "RED", "description": "" }],
            })
        );
    }

    #[test]
    fn an_update_keeps_option_ids_and_renames() {
        let diff = FieldDiff::Update {
            id: "F".into(),
            current_name: "Tags".into(),
            desired: FieldSpec::new("Labels2", FieldKind::MultiSelect),
            changes: Vec::new(),
            options: Some(vec![
                OptionWrite {
                    id: Some("o1".into()),
                    name: "ui".into(),
                    color: Color::Blue,
                    description: "d".into(),
                },
                OptionWrite {
                    id: None,
                    name: "api".into(),
                    color: Color::Gray,
                    description: String::new(),
                },
            ]),
            iteration: None,
        };
        let (mutation, input) = field_input("PVT", &diff).expect("an update");
        assert_eq!(mutation, query::UPDATE_PROJECT_FIELD);
        assert_eq!(
            input,
            json!({
                "fieldId": "F",
                "name": "Labels2",
                "multiSelectOptions": [
                    { "id": "o1", "name": "ui", "color": "BLUE", "description": "d" },
                    { "name": "api", "color": "GRAY", "description": "" },
                ],
            })
        );
    }

    #[test]
    fn an_iteration_update_passes_the_iterations_through() {
        let diff = FieldDiff::Update {
            id: "F".into(),
            current_name: "Sprint".into(),
            desired: FieldSpec::new("Sprint", FieldKind::Iteration),
            changes: Vec::new(),
            options: None,
            iteration: Some((
                IterationConfig {
                    start_date: "2026-01-05".into(),
                    duration: 7,
                },
                vec![crate::domain::project::Iteration {
                    id: "i1".into(),
                    title: "Sprint 1".into(),
                    start_date: "2026-01-05".into(),
                    duration: 14,
                }],
            )),
        };
        let (_, input) = field_input("PVT", &diff).expect("an update");
        assert_eq!(
            input["iterationConfiguration"],
            json!({
                "startDate": "2026-01-05",
                "duration": 7,
                "iterations": [{ "id": "i1", "title": "Sprint 1", "startDate": "2026-01-05", "duration": 14 }],
            })
        );
    }
}
