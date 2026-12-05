//! The Project settings and the repository node id, as `gh` printed them.

use serde::Deserialize;

use crate::adapters::github::error::GhError;
use crate::adapters::github::parse::bad_reply;
use crate::domain::Repo;
use crate::domain::project::{
    Color, FieldKind, FieldOption, Iteration, IterationConfig, Layout, ProjectField, ProjectState,
    ProjectView, ProjectWorkflow,
};

#[derive(Debug, Deserialize)]
struct Reply {
    data: Data,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Data {
    #[serde(alias = "user", alias = "organization")]
    repository_owner: Option<Owner>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Owner {
    project_v2: Option<RawProject>,
}

#[derive(Debug, Deserialize)]
struct Nodes<T> {
    nodes: Vec<Option<T>>,
}

impl<T> Nodes<T> {
    fn into_items(self) -> impl Iterator<Item = T> {
        self.nodes.into_iter().flatten()
    }
}

#[derive(Debug, Deserialize)]
struct RawProject {
    id: String,
    number: u32,
    title: String,
    fields: Nodes<RawField>,
    views: Nodes<RawView>,
    workflows: Nodes<RawWorkflow>,
    repositories: Nodes<RawRepository>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawField {
    id: String,
    name: String,
    data_type: String,
    #[serde(default)]
    options: Vec<RawOption>,
    #[serde(default)]
    multi_select_options: Vec<RawOption>,
    #[serde(default)]
    configuration: Option<RawIterationConfig>,
}

#[derive(Debug, Deserialize)]
struct RawOption {
    id: String,
    name: String,
    color: String,
    #[serde(default)]
    description: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawIterationConfig {
    start_day: String,
    duration: u32,
    #[serde(default)]
    iterations: Vec<RawIteration>,
    #[serde(default)]
    completed_iterations: Vec<RawIteration>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawIteration {
    id: String,
    title: String,
    start_date: String,
    duration: u32,
}

#[derive(Debug, Deserialize)]
struct RawView {
    name: String,
    layout: String,
    #[serde(default)]
    filter: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawWorkflow {
    name: String,
    enabled: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawRepository {
    name_with_owner: String,
}

/// The custom kind of a GitHub `dataType`, or the data type itself for a built-in field.
fn kind(data_type: &str) -> Result<FieldKind, String> {
    match data_type {
        "TEXT" => Ok(FieldKind::Text),
        "NUMBER" => Ok(FieldKind::Number),
        "DATE" => Ok(FieldKind::Date),
        "SINGLE_SELECT" => Ok(FieldKind::SingleSelect),
        "MULTI_SELECT" => Ok(FieldKind::MultiSelect),
        "ITERATION" => Ok(FieldKind::Iteration),
        other => Err(other.to_owned()),
    }
}

fn option(raw: RawOption) -> FieldOption {
    FieldOption {
        id: raw.id,
        name: raw.name,
        color: Color::parse(&raw.color).unwrap_or(Color::Gray),
        description: raw.description.unwrap_or_default(),
    }
}

fn iteration(raw: RawIteration) -> Iteration {
    Iteration {
        id: raw.id,
        title: raw.title,
        start_date: raw.start_date,
        duration: raw.duration,
    }
}

fn field(raw: RawField) -> ProjectField {
    let mut options = raw.options;
    options.extend(raw.multi_select_options);
    let (config, iterations) = match raw.configuration {
        Some(config) => {
            let iterations = config
                .completed_iterations
                .into_iter()
                .chain(config.iterations)
                .map(iteration)
                .collect();
            (
                Some(IterationConfig {
                    start_date: config.start_day,
                    duration: config.duration,
                }),
                iterations,
            )
        }
        None => (None, Vec::new()),
    };
    ProjectField {
        id: raw.id,
        name: raw.name,
        kind: kind(&raw.data_type),
        options: options.into_iter().map(option).collect(),
        iteration: config,
        iterations,
    }
}

fn layout(raw: &str) -> Option<Layout> {
    match raw {
        "BOARD_LAYOUT" => Some(Layout::Board),
        "TABLE_LAYOUT" => Some(Layout::Table),
        "ROADMAP_LAYOUT" => Some(Layout::Roadmap),
        _ => None,
    }
}

/// Reads the Project settings.
///
/// # Errors
///
/// [`GhError::BadReply`] when the reply cannot be read, or holds no Project (it does not exist or
/// the token cannot see it).
pub fn parse_project_settings(json: &str) -> Result<ProjectState, GhError> {
    let reply: Reply = serde_json::from_str(json).map_err(|error| bad_reply(&error))?;
    let project = reply
        .data
        .repository_owner
        .and_then(|owner| owner.project_v2)
        .ok_or_else(|| GhError::BadReply {
            reason: "the Project does not exist or the token cannot read it".into(),
        })?;
    Ok(ProjectState {
        id: project.id,
        number: project.number,
        title: project.title,
        fields: project.fields.into_items().map(field).collect(),
        views: project
            .views
            .into_items()
            .map(|view| ProjectView {
                layout: layout(&view.layout),
                name: view.name,
                filter: view.filter.unwrap_or_default(),
            })
            .collect(),
        workflows: project
            .workflows
            .into_items()
            .map(|workflow| ProjectWorkflow {
                name: workflow.name,
                enabled: workflow.enabled,
            })
            .collect(),
        repositories: project
            .repositories
            .into_items()
            .filter_map(|repository| Repo::parse(&repository.name_with_owner))
            .collect(),
    })
}

#[derive(Debug, Deserialize)]
struct RepositoryReply {
    data: RepositoryData,
}

#[derive(Debug, Deserialize)]
struct RepositoryData {
    repository: Option<RepositoryNode>,
}

#[derive(Debug, Deserialize)]
struct RepositoryNode {
    id: String,
}

/// Reads the node id of a repository.
///
/// # Errors
///
/// [`GhError::BadReply`] when the reply cannot be read or names no repository.
pub fn parse_repository_id(json: &str) -> Result<String, GhError> {
    let reply: RepositoryReply = serde_json::from_str(json).map_err(|error| bad_reply(&error))?;
    reply
        .data
        .repository
        .map(|repository| repository.id)
        .ok_or_else(|| GhError::BadReply {
            reason: "the repository does not exist or the token cannot read it".into(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SETTINGS: &str = r#"{"data":{"repositoryOwner":{"projectV2":{
        "id":"PVT_1","number":10,"title":"Tools",
        "fields":{"nodes":[
            {"id":"F1","name":"Title","dataType":"TITLE"},
            {"id":"F2","name":"Status","dataType":"SINGLE_SELECT","options":[
                {"id":"o1","name":"Todo","color":"GREEN","description":"Not started"}]},
            {"id":"F3","name":"Tags","dataType":"MULTI_SELECT","multiSelectOptions":[
                {"id":"m1","name":"ui","color":"BLUE","description":""}]},
            {"id":"F4","name":"Sprint","dataType":"ITERATION","configuration":{
                "startDay":"2026-01-05","duration":14,
                "iterations":[{"id":"i2","title":"Sprint 2","startDate":"2026-01-19","duration":14}],
                "completedIterations":[{"id":"i1","title":"Sprint 1","startDate":"2026-01-05","duration":14}]}},
            {"id":"F5","name":"Effort","dataType":"NUMBER"}
        ]},
        "views":{"nodes":[{"name":"View 1","layout":"TABLE_LAYOUT","filter":null}]},
        "workflows":{"nodes":[{"name":"Item closed","enabled":true}]},
        "repositories":{"nodes":[{"nameWithOwner":"jaoppb/tools"}]}
    }}}}"#;

    #[test]
    fn reads_every_part_of_the_settings() {
        let state = parse_project_settings(SETTINGS).expect("parses");
        assert_eq!(
            (state.id.as_str(), state.number, state.title.as_str()),
            ("PVT_1", 10, "Tools")
        );
        assert_eq!(state.fields[0].kind, Err("TITLE".to_owned()));
        assert!(state.fields[0].is_builtin());
        assert_eq!(state.fields[1].options[0].color, Color::Green);
        assert_eq!(state.fields[1].options[0].description, "Not started");
        assert_eq!(state.fields[2].kind, Ok(FieldKind::MultiSelect));
        assert_eq!(state.fields[2].options[0].name, "ui");
        let sprint = &state.fields[3];
        assert_eq!(sprint.iteration.as_ref().expect("configured").duration, 14);
        let ids: Vec<&str> = sprint.iterations.iter().map(|it| it.id.as_str()).collect();
        assert_eq!(ids, ["i1", "i2"]);
        assert_eq!(state.views[0].layout, Some(Layout::Table));
        assert_eq!(state.views[0].filter, "");
        assert!(state.workflows[0].enabled);
        assert_eq!(state.repositories, [Repo::new("jaoppb", "tools")]);
    }

    #[test]
    fn a_missing_project_names_the_problem() {
        let failure = parse_project_settings(r#"{"data":{"repositoryOwner":{"projectV2":null}}}"#)
            .expect_err("no project");
        assert!(failure.to_string().contains("does not exist"));
    }

    #[test]
    fn reads_a_repository_id() {
        assert_eq!(
            parse_repository_id(r#"{"data":{"repository":{"id":"R_1"}}}"#).expect("parses"),
            "R_1"
        );
        assert!(parse_repository_id(r#"{"data":{"repository":null}}"#).is_err());
    }
}
