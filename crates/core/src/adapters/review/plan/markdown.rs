//! Extracts a [`PlanIssue`] from Markdown by walking its `pulldown-cmark` AST over fixed headings,
//! so wrapping, bullet and checkbox style and emphasis never reach the snapshot.

use std::collections::BTreeSet;

use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};

use crate::domain::review::plan::{PlanIssue, normalise};

/// Why a Markdown body has no snapshot.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ExtractError {
    /// A required section is absent.
    #[error("missing required section `{0}`")]
    Missing(&'static str),
    /// A section appears twice.
    #[error("duplicate section `{0}`")]
    Duplicate(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Section {
    Description,
    Dependencies,
    DefinitionOfDone,
    NonGoals,
    GrillDecisions,
    TouchedFiles,
}

impl Section {
    const ALL: [Self; 6] = [
        Self::Description,
        Self::Dependencies,
        Self::DefinitionOfDone,
        Self::NonGoals,
        Self::GrillDecisions,
        Self::TouchedFiles,
    ];

    fn of(heading: &str) -> Option<Self> {
        match normalise(heading.trim_end_matches(':')).as_str() {
            "description" => Some(Self::Description),
            "dependencies" => Some(Self::Dependencies),
            "definition of done" => Some(Self::DefinitionOfDone),
            "non-goals" | "non goals" | "out of scope" => Some(Self::NonGoals),
            "grill decisions" => Some(Self::GrillDecisions),
            "touched files" => Some(Self::TouchedFiles),
            _ => None,
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Description => "Description",
            Self::Dependencies => "Dependencies",
            Self::DefinitionOfDone => "Definition of Done",
            Self::NonGoals => "Non-goals",
            Self::GrillDecisions => "Grill decisions",
            Self::TouchedFiles => "Touched files",
        }
    }

    const fn required(self) -> bool {
        matches!(
            self,
            Self::Description | Self::Dependencies | Self::DefinitionOfDone
        )
    }
}

/// What one section holds: its whole text, and its list items.
#[derive(Debug, Default)]
struct Body {
    text: String,
    items: Vec<String>,
}

/// Extracts the plan of issue `id` from the Markdown `body`.
///
/// # Errors
///
/// [`ExtractError::Missing`] names a required section the body lacks, and
/// [`ExtractError::Duplicate`] one it has twice.
pub fn extract(id: &str, body: &str) -> Result<PlanIssue, ExtractError> {
    let bodies = sections(body)?;
    let get = |section: Section| bodies.iter().find(|(s, _)| *s == section).map(|(_, b)| b);
    for section in Section::ALL {
        if section.required() && get(section).is_none() {
            return Err(ExtractError::Missing(section.name()));
        }
    }
    let items = |section: Section| -> BTreeSet<String> {
        get(section)
            .map(|b| b.items.iter().map(|i| normalise(i)).collect())
            .unwrap_or_default()
    };
    Ok(PlanIssue {
        id: id.to_owned(),
        scope: get(Section::Description).map_or_else(String::new, |b| normalise(&b.text)),
        non_goals: items(Section::NonGoals),
        acceptance_criteria: items(Section::DefinitionOfDone),
        grill_decisions: items(Section::GrillDecisions),
        dependencies: get(Section::Dependencies)
            .map(|b| dependencies(&b.text))
            .unwrap_or_default(),
        touched_files: get(Section::TouchedFiles)
            .map(|b| {
                b.items
                    .iter()
                    .map(|path| path.trim().to_owned())
                    .filter(|path| !path.is_empty())
                    .collect()
            })
            .unwrap_or_default(),
    })
}

fn sections(markdown: &str) -> Result<Vec<(Section, Body)>, ExtractError> {
    let options = Options::ENABLE_TASKLISTS | Options::ENABLE_STRIKETHROUGH;
    let mut found: Vec<(Section, Body)> = Vec::new();
    let mut current: Option<usize> = None;
    let mut heading: Option<String> = None;
    let mut open_items: Vec<String> = Vec::new();
    for event in Parser::new_ext(markdown, options) {
        match event {
            Event::Start(Tag::Heading {
                level: HeadingLevel::H2 | HeadingLevel::H3,
                ..
            }) => {
                heading = Some(String::new());
            }
            Event::End(TagEnd::Heading(HeadingLevel::H2 | HeadingLevel::H3)) => {
                current = match heading.take().as_deref().and_then(Section::of) {
                    Some(section) if found.iter().any(|(s, _)| *s == section) => {
                        return Err(ExtractError::Duplicate(section.name()));
                    }
                    Some(section) => {
                        found.push((section, Body::default()));
                        Some(found.len() - 1)
                    }
                    None => None,
                };
            }
            Event::Text(text) | Event::Code(text) => {
                if let Some(title) = heading.as_mut() {
                    title.push_str(&text);
                } else if let Some(at) = current {
                    found[at].1.text.push_str(&text);
                    if let Some(item) = open_items.last_mut() {
                        item.push_str(&text);
                    }
                }
            }
            Event::SoftBreak | Event::HardBreak => space(&mut found, current, &mut open_items),
            Event::End(TagEnd::Paragraph) => space(&mut found, current, &mut open_items),
            Event::Start(Tag::Item) => open_items.push(String::new()),
            Event::End(TagEnd::Item) => {
                let item = open_items.pop().unwrap_or_default();
                if let Some(at) = current
                    && !item.trim().is_empty()
                {
                    found[at].1.items.push(item);
                }
                space(&mut found, current, &mut open_items);
            }
            _ => (),
        }
    }
    Ok(found)
}

fn space(found: &mut [(Section, Body)], current: Option<usize>, items: &mut [String]) {
    if let Some(at) = current {
        found[at].1.text.push(' ');
        if let Some(item) = items.last_mut() {
            item.push(' ');
        }
    }
}

/// `#12`, `12` and `owner/repo#12` in `text`, as `#12` or `owner/repo#12`.
fn dependencies(text: &str) -> BTreeSet<String> {
    text.split(|c: char| c.is_whitespace() || c == ',')
        .map(|word| word.trim_matches(|c: char| ".;:()[]".contains(c)))
        .filter_map(|word| {
            let number = word.strip_prefix('#').unwrap_or(word);
            if !number.is_empty() && number.chars().all(|c| c.is_ascii_digit()) {
                return Some(format!("#{number}"));
            }
            let (repo, number) = word.split_once('#')?;
            (repo.contains('/') && !number.is_empty() && number.chars().all(|c| c.is_ascii_digit()))
                .then(|| word.to_owned())
        })
        .collect()
}
