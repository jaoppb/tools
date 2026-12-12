//! The `version:` pins of a GitHub Actions workflow: the `with.version` input of the steps that
//! run a given action (`uses:`), read and rewritten line by line so comments, quoting and layout
//! survive. Only block-style YAML steps (`- uses: ...` with a `with:` mapping) are understood,
//! which is what workflows use.

/// Why a workflow's pins cannot be read or written.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WorkflowError {
    /// No step of the file runs one of the actions with a `with.version` input.
    #[error("{file}: no step with `uses` {uses} has a `with.version` input to pin")]
    NoSites {
        /// The workflow file.
        file: String,
        /// The `uses` values looked for, joined by `, `.
        uses: String,
    },
}

/// One `version:` value found in a workflow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Site {
    /// The 1-based line number.
    pub line: usize,
    /// The value, without quotes or a trailing comment.
    pub value: String,
}

struct Found {
    index: usize,
    /// Byte range of the value inside the line.
    start: usize,
    end: usize,
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}

fn blank(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed.is_empty() || trimmed.starts_with('#')
}

/// The `key: value` of a line whose key starts at `column`, as (key, value start, value end).
/// The value is unquoted and cut before a trailing ` #` comment.
fn entry(line: &str, column: usize) -> Option<(&str, usize, usize)> {
    let rest = line.get(column..)?;
    let (key, after) = rest.split_once(':')?;
    if key.is_empty() || key.contains([' ', '#', '"', '\'']) {
        return None;
    }
    let skipped = after.len() - after.trim_start().len();
    if !(after.is_empty() || after.starts_with(' ')) {
        return None;
    }
    let start = column + key.len() + 1 + skipped;
    let mut value = &line[start..];
    let mut end = line.len();
    if let Some(quote) = value.chars().next().filter(|c| matches!(c, '"' | '\''))
        && let Some(close) = value[1..].find(quote)
    {
        return Some((key, start + 1, start + 1 + close));
    }
    if let Some(comment) = value.find(" #") {
        end = start + comment;
        value = &line[start..end];
    }
    end -= value.len() - value.trim_end().len();
    Some((key, start, end))
}

fn locate(text: &str, uses: &[String]) -> Vec<Found> {
    let lines: Vec<&str> = text.lines().collect();
    let mut found = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        let dash = indent(line);
        let Some(item) = line.trim_start().strip_prefix("- ") else {
            continue;
        };
        // The keys of the step all start at this column.
        let column = dash + 2 + (item.len() - item.trim_start().len());
        let mut block: Vec<usize> = vec![at];
        for (index, next) in lines.iter().enumerate().skip(at + 1) {
            if !blank(next) && indent(next) <= dash {
                break;
            }
            block.push(index);
        }
        let key_at = |index: usize| -> Option<(&str, usize, usize)> {
            let text = lines[index];
            (indent(text) == column || index == at)
                .then(|| entry(text, column))
                .flatten()
        };
        let runs = block.iter().any(|index| {
            key_at(*index).is_some_and(|(key, start, end)| {
                key == "uses"
                    && uses
                        .iter()
                        .any(|wanted| *wanted == lines[*index][start..end])
            })
        });
        if !runs {
            continue;
        }
        let mut within = false;
        let mut level = None;
        for index in block {
            let text = lines[index];
            if blank(text) {
                continue;
            }
            if index == at || indent(text) <= column {
                within = key_at(index).is_some_and(|(key, _, _)| key == "with");
                continue;
            }
            if within {
                let level = *level.get_or_insert(indent(text));
                if indent(text) == level
                    && let Some(("version", start, end)) = entry(text, level)
                {
                    found.push(Found { index, start, end });
                }
            }
        }
    }
    found
}

/// The `with.version` values of the steps of `text` that run any of the `uses` actions.
///
/// # Errors
///
/// Returns [`WorkflowError::NoSites`] when there is none.
pub fn read(file: &str, text: &str, uses: &[String]) -> Result<Vec<Site>, WorkflowError> {
    let lines: Vec<&str> = text.lines().collect();
    let sites: Vec<Site> = locate(text, uses)
        .into_iter()
        .map(|site| Site {
            line: site.index + 1,
            value: lines[site.index][site.start..site.end].to_owned(),
        })
        .collect();
    if sites.is_empty() {
        return Err(WorkflowError::NoSites {
            file: file.to_owned(),
            uses: uses.join(", "),
        });
    }
    Ok(sites)
}

/// `text` with every `with.version` of the steps that run any of the `uses` actions set to
/// `value`.
///
/// # Errors
///
/// Returns [`WorkflowError::NoSites`] when there is none.
pub fn rewrite(
    file: &str,
    text: &str,
    uses: &[String],
    value: &str,
) -> Result<String, WorkflowError> {
    read(file, text, uses)?;
    let sites = locate(text, uses);
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    for site in sites {
        lines[site.index].replace_range(site.start..site.end, value);
    }
    let mut out = lines.join("\n");
    if text.ends_with('\n') {
        out.push('\n');
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "jobs:\n  tag:\n    steps:\n      - name: Checkout\n        uses: actions/checkout@v7\n        with:\n          version: keep\n\n      - name: Tag # c\n        id: push\n        uses: ./actions/release-tag\n        with:\n          mode: push\n          version: v0.4.0 # pinned\n\n      - uses: ./actions/release-tag\n        with:\n          version: \"v0.4.0\"\n      - name: Other\n        uses: ./\n        with:\n          version: v0.3.0\n";

    fn uses(list: &[&str]) -> Vec<String> {
        list.iter().map(|word| (*word).to_owned()).collect()
    }

    #[test]
    fn reads_the_versions_of_the_matching_steps_only() {
        let sites = read("w.yml", FILE, &uses(&["./actions/release-tag"])).unwrap();
        assert_eq!(
            sites,
            [
                Site {
                    line: 14,
                    value: "v0.4.0".into()
                },
                Site {
                    line: 18,
                    value: "v0.4.0".into()
                }
            ]
        );
        let both = read("w.yml", FILE, &uses(&["./actions/release-tag", "./"])).unwrap();
        assert_eq!(both.len(), 3);
        assert_eq!(both[2].value, "v0.3.0");
    }

    #[test]
    fn rewrites_keep_quotes_comments_and_other_lines() {
        let out = rewrite("w.yml", FILE, &uses(&["./actions/release-tag"]), "v0.5.0").unwrap();
        assert_eq!(
            out,
            FILE.replace("version: v0.4.0 # pinned", "version: v0.5.0 # pinned")
                .replace("version: \"v0.4.0\"", "version: \"v0.5.0\"")
        );
    }

    #[test]
    fn a_file_without_a_site_is_an_error() {
        assert!(matches!(
            read("w.yml", FILE, &uses(&["./nowhere"])),
            Err(WorkflowError::NoSites { .. })
        ));
        assert!(rewrite("w.yml", "name: x\n", &uses(&["./"]), "v1").is_err());
    }

    #[test]
    fn a_step_without_a_version_input_has_no_site() {
        let text = "steps:\n  - uses: ./\n    with:\n      other: 1\n  - uses: ./\n    with:\n      version: v1\n";
        let sites = read("w.yml", text, &uses(&["./"])).unwrap();
        assert_eq!(sites.len(), 1);
        assert_eq!(sites[0].line, 7);
    }
}
