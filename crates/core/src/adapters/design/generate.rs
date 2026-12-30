//! Renders platform theme outputs from the DTCG token file using MiniJinja templates.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value as Json;

use super::extract::confine_path;
use super::tokens::EXTENSION;
use crate::domain::design::{Design, GeneratedOutput, OutputKind};

const STATUSES: [&str; 3] = ["differs", "match", "missing"];

/// A rendered platform output ready to write to disk or compare in `check`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedOutput {
    /// Output path relative to `tools.toml`.
    pub rel_path: String,
    /// Confined destination path on disk.
    pub resolved_path: PathBuf,
    /// Rendered UTF-8 bytes.
    pub bytes: Vec<u8>,
}

#[derive(Debug, Serialize)]
struct TemplateContext<'a> {
    platform: &'a str,
    themes: &'a [String],
    extensions: Json,
    groups: BTreeMap<String, BTreeMap<String, TokenContext>>,
}

#[derive(Debug, Serialize)]
struct TokenContext {
    key: String,
    name: Option<String>,
    collection: Option<String>,
    value: Json,
    resolved: Json,
    status: String,
    target: Option<String>,
    code: BTreeMap<String, Json>,
    extensions: Json,
}

/// Renders all declared outputs for the targeted platform(s) in memory without writing to disk.
///
/// # Errors
///
/// Returns an error if `--platform` is unknown or has no outputs, no platform declares outputs,
/// the token file cannot be read or parsed, any token lacks a valid `status`, a template/output
/// path escapes the repository root or targets `.git/`, or a template fails to compile or render.
pub fn render_all(
    root: &Path,
    design: &Design,
    platform_filter: Option<&str>,
) -> Result<Vec<RenderedOutput>, String> {
    let targets = select_platforms(design, platform_filter)?;
    let token_path = confine_path(root, &design.tokens)?;
    let token_text = std::fs::read_to_string(&token_path)
        .map_err(|error| format!("cannot read {}: {error}", design.tokens))?;
    let raw_tokens: Json =
        serde_json::from_str(&token_text).map_err(|error| format!("{}: {error}", design.tokens))?;

    let mut rendered = Vec::new();
    for platform in targets {
        let settings = &design.platforms[&platform];
        let context = build_context(&raw_tokens, &platform, &design.themes)?;
        for output in &settings.outputs {
            let bytes = match &output.kind {
                OutputKind::Template(template_rel) => {
                    render_template(root, &output.path, template_rel, &context)?
                }
                OutputKind::Emitter(emitter) => {
                    return Err(format!(
                        "output `{}`: unknown emitter `{emitter}`",
                        output.path
                    ));
                }
            };
            let resolved_path = confine_path(root, &output.path)?;
            rendered.push(RenderedOutput {
                rel_path: output.path.clone(),
                resolved_path,
                bytes,
            });
        }
    }
    Ok(rendered)
}

/// Renders all declared outputs for `tools design check` (skipping any platform whose token
/// statuses already failed validation), and reads any committed bytes on disk.
///
/// # Errors
///
/// Returns an error naming the failed output if template reading, path confinement, or rendering
/// fails.
pub fn render_for_check(
    root: &Path,
    design: &Design,
    skip_platforms: &BTreeSet<String>,
) -> Result<Vec<GeneratedOutput>, String> {
    let platforms: Vec<String> = design
        .platforms
        .iter()
        .filter(|(name, settings)| !settings.outputs.is_empty() && !skip_platforms.contains(*name))
        .map(|(name, _)| name.clone())
        .collect();
    if platforms.is_empty() {
        return Ok(Vec::new());
    }
    let token_path = confine_path(root, &design.tokens)?;
    let token_text = std::fs::read_to_string(&token_path)
        .map_err(|error| format!("cannot read {}: {error}", design.tokens))?;
    let raw_tokens: Json =
        serde_json::from_str(&token_text).map_err(|error| format!("{}: {error}", design.tokens))?;

    let mut out = Vec::new();
    for platform in platforms {
        let settings = &design.platforms[&platform];
        let context = build_context(&raw_tokens, &platform, &design.themes)?;
        for output in &settings.outputs {
            let expected = match &output.kind {
                OutputKind::Template(template_rel) => {
                    render_template(root, &output.path, template_rel, &context)?
                }
                OutputKind::Emitter(emitter) => {
                    return Err(format!(
                        "output `{}`: unknown emitter `{emitter}`",
                        output.path
                    ));
                }
            };
            let resolved_path = confine_path(root, &output.path)?;
            let actual = std::fs::read(&resolved_path).ok();
            out.push(GeneratedOutput {
                path: output.path.clone(),
                expected,
                actual,
            });
        }
    }
    Ok(out)
}

/// Renders every targeted output in memory and writes them to disk atomically (all renders and
/// path confinement checks succeed before any file or directory is written).
///
/// # Errors
///
/// Returns an error without writing any file if rendering or path confinement fails, or if
/// writing to disk fails.
pub fn generate(
    root: &Path,
    design: &Design,
    platform_filter: Option<&str>,
) -> Result<Vec<String>, String> {
    let outputs = render_all(root, design, platform_filter)?;
    let mut written = Vec::with_capacity(outputs.len());
    for output in outputs {
        if let Some(parent) = output
            .resolved_path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            std::fs::create_dir_all(parent).map_err(|error| {
                format!("cannot create directory for `{}`: {error}", output.rel_path)
            })?;
        }
        std::fs::write(&output.resolved_path, &output.bytes)
            .map_err(|error| format!("cannot write `{}`: {error}", output.rel_path))?;
        written.push(output.rel_path);
    }
    Ok(written)
}

fn select_platforms(design: &Design, filter: Option<&str>) -> Result<Vec<String>, String> {
    match filter {
        Some(name) => {
            let Some(platform) = design.platforms.get(name) else {
                return Err(format!("unknown platform `{name}`"));
            };
            if platform.outputs.is_empty() {
                return Err(format!("platform `{name}` declares no outputs"));
            }
            Ok(vec![name.to_owned()])
        }
        None => {
            let platforms: Vec<String> = design
                .platforms
                .iter()
                .filter(|(_, platform)| !platform.outputs.is_empty())
                .map(|(name, _)| name.clone())
                .collect();
            if platforms.is_empty() {
                return Err("no platform in [design.platforms] declares any outputs".to_owned());
            }
            Ok(platforms)
        }
    }
}

fn build_context<'a>(
    raw_tokens: &Json,
    platform: &'a str,
    themes: &'a [String],
) -> Result<TemplateContext<'a>, String> {
    let Json::Object(root) = raw_tokens else {
        return Err("the token file must be a JSON object".to_owned());
    };
    let extensions = root
        .get("$extensions")
        .cloned()
        .unwrap_or_else(|| Json::Object(serde_json::Map::new()));
    let mut groups = BTreeMap::new();

    for (group_name, group_value) in root {
        if group_name.starts_with('$') {
            continue;
        }
        let Json::Object(group_obj) = group_value else {
            return Err(format!("group `{group_name}` must be an object"));
        };
        let mut group_map = BTreeMap::new();
        for (token_key, token_value) in group_obj {
            if token_key.starts_with('$') || !token_value.is_object() {
                continue;
            }
            if let Some(ctx) = build_token_context(token_key, token_value, platform)? {
                group_map.insert(token_key.clone(), ctx);
            }
        }
        groups.insert(group_name.clone(), group_map);
    }

    Ok(TemplateContext {
        platform,
        themes,
        extensions,
        groups,
    })
}

fn build_token_context(
    key: &str,
    body: &Json,
    platform: &str,
) -> Result<Option<TokenContext>, String> {
    let own = body.get("$extensions").and_then(|ext| ext.get(EXTENSION));
    let platform_map = own
        .and_then(|own| own.get("platforms"))
        .and_then(|platforms| platforms.get(platform));
    let status = platform_map
        .and_then(|mapping| mapping.get("status"))
        .and_then(Json::as_str);
    let Some(status) = status.filter(|status| STATUSES.contains(status)) else {
        return Err(format!(
            "{key}: {platform}.status must be one of {STATUSES:?}"
        ));
    };
    if status == "missing" {
        return Ok(None);
    }

    let name = own
        .and_then(|own| own.get("name"))
        .and_then(Json::as_str)
        .map(str::to_owned);
    let collection = own
        .and_then(|own| own.get("collection"))
        .and_then(Json::as_str)
        .map(str::to_owned);
    let target = platform_map
        .and_then(|mapping| mapping.get("target"))
        .and_then(Json::as_str)
        .map(str::to_owned);
    let code: BTreeMap<String, Json> = platform_map
        .and_then(|mapping| mapping.get("code"))
        .and_then(Json::as_object)
        .map(|code| {
            code.iter()
                .map(|(theme, value)| (theme.clone(), value.clone()))
                .collect()
        })
        .unwrap_or_default();

    let value = body.get("$value").cloned().unwrap_or(Json::Null);
    let resolved = resolve_value(&value, status, &code);
    let extensions = body
        .get("$extensions")
        .cloned()
        .unwrap_or_else(|| Json::Object(serde_json::Map::new()));

    Ok(Some(TokenContext {
        key: key.to_owned(),
        name,
        collection,
        value,
        resolved,
        status: status.to_owned(),
        target,
        code,
        extensions,
    }))
}

fn resolve_value(value: &Json, status: &str, code: &BTreeMap<String, Json>) -> Json {
    if status != "differs" {
        return value.clone();
    }
    let Json::Object(map) = value else {
        return value.clone();
    };
    let mut resolved = map.clone();
    for (theme, code_val) in code {
        if !code_val.is_null() {
            resolved.insert(theme.clone(), code_val.clone());
        }
    }
    Json::Object(resolved)
}

fn render_template(
    root: &Path,
    output_path: &str,
    template_rel: &str,
    context: &TemplateContext<'_>,
) -> Result<Vec<u8>, String> {
    let template_path = confine_path(root, template_rel)
        .map_err(|error| format!("output `{output_path}`: {error}"))?;
    let template_source = std::fs::read_to_string(&template_path).map_err(|error| {
        format!("output `{output_path}`: cannot read template `{template_rel}`: {error}")
    })?;

    let mut env = minijinja::Environment::new();
    env.set_undefined_behavior(minijinja::UndefinedBehavior::Strict);
    env.add_template(output_path, &template_source)
        .map_err(|error| format!("output `{output_path}` (template `{template_rel}`): {error}"))?;
    let tmpl = env
        .get_template(output_path)
        .map_err(|error| format!("output `{output_path}` (template `{template_rel}`): {error}"))?;
    let rendered = tmpl
        .render(minijinja::Value::from_serialize(context))
        .map_err(|error| format!("output `{output_path}` (template `{template_rel}`): {error}"))?;
    Ok(rendered.into_bytes())
}
