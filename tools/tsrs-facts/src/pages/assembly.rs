// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Publish fragment sites only when the page contains the exact measured assembly.

use super::{AssemblyRequest, Code, Effect, PageInput, Project, Result, State, inspect};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

#[derive(Deserialize)]
pub(super) struct ManifestInput {
    digest: String,
    manifest: Manifest,
}

#[derive(Deserialize)]
struct Manifest {
    artifact: String,
    prefix: String,
    separator: String,
    suffix: String,
    parts: Vec<String>,
}

#[derive(Serialize)]
pub(super) struct Assembly {
    complete: bool,
    fragments: BTreeMap<String, Fragment>,
}

#[derive(Serialize)]
struct Fragment {
    standalone: bool,
    effects: Vec<Effect>,
}

struct Part<'a> {
    name: &'a str,
    range: Range<u32>,
}

fn match_parts<'a>(
    project: &Project<'_>,
    request: &AssemblyRequest,
    page: &PageInput,
    manifest: &'a Manifest,
    artifact: &str,
) -> Option<Vec<Part<'a>>> {
    let State::Observed {
        loads,
        admission_incomplete: false,
        ..
    } = &page.state
    else {
        return None;
    };
    let html = project.page_text(&request.page)?;
    if html.contains('\0')
        || artifact.contains(['\r', '\0'])
        || artifact.contains("<!--")
        || artifact.to_ascii_lowercase().contains("</script")
    {
        return None;
    }
    let exact=loads.iter().filter(|script|matches!(&script.code,Code::Inline{body,..} if !script.module&&html.get(body.clone())==Some(artifact))).count();
    if exact != 1
        || project.selected.contains(&request.page)
        || !artifact.starts_with(&manifest.prefix)
    {
        return None;
    }
    let mut paths = BTreeSet::new();
    for file in [&request.page, &request.manifest, &manifest.artifact] {
        if !paths.insert(project.identity(file)) {
            return None;
        }
    }
    let mut start = manifest.prefix.len();
    let mut parts = Vec::new();
    for name in &manifest.parts {
        if !paths.insert(project.identity(name)) || !project.selected.contains(name) {
            return None;
        }
        if !parts.is_empty() {
            if !artifact.get(start..)?.starts_with(&manifest.separator) {
                return None;
            }
            start += manifest.separator.len();
        }
        let text = project.page_text(name)?;
        if !artifact.get(start..)?.starts_with(&text) {
            return None;
        }
        let end = start + text.len();
        parts.push(Part {
            name,
            range: u32::try_from(start).ok()?..u32::try_from(end).ok()?,
        });
        start = end;
    }
    (!parts.is_empty() && artifact.get(start..)? == manifest.suffix).then_some(parts)
}

pub(super) fn observe(
    project: &Project<'_>,
    request: &AssemblyRequest,
    pages: &BTreeMap<&str, &PageInput>,
    loaded: &BTreeSet<String>,
) -> Result<Assembly> {
    let fragment = |name: &str| Fragment {
        standalone: loaded.contains(&project.identity(name)),
        effects: Vec::new(),
    };
    let incomplete = || Assembly {
        complete: false,
        fragments: project
            .selected
            .iter()
            .map(|name| (name.clone(), fragment(name)))
            .collect(),
    };
    let Some(page) = pages.get(request.page.as_str()) else {
        return Ok(incomplete());
    };
    let Some(input) = page.assembly.as_ref() else {
        return Ok(incomplete());
    };
    if project.inputs.bytes(&request.manifest).is_none()
        || project.inputs.digest(&request.manifest).as_deref() != Some(input.digest.as_str())
    {
        return Ok(incomplete());
    }
    let Some(artifact) = project.page_text(&input.manifest.artifact) else {
        return Ok(incomplete());
    };
    let Some(parts) = match_parts(project, request, page, &input.manifest, &artifact) else {
        return Ok(incomplete());
    };
    let ranges: Vec<_> = parts.iter().map(|part| part.range.clone()).collect();
    let Some(mut evidence) = inspect(project, &artifact, false, Some(&ranges))? else {
        return Ok(incomplete());
    };
    let identities: BTreeSet<_> = parts.iter().map(|p| project.identity(p.name)).collect();
    let mut fragments: BTreeMap<_, _> = project
        .selected
        .iter()
        .filter(|p| identities.contains(&project.identity(p)))
        .map(|name| (name.clone(), fragment(name)))
        .collect();
    evidence.effects.sort_by_key(|e| e.operation.start);
    let mut parts = parts.into_iter().peekable();
    for mut effect in evidence.effects {
        let op = &mut effect.operation;
        while parts.peek().is_some_and(|p| p.range.end <= op.start) {
            parts.next();
        }
        let Some(part) = parts.peek() else {
            return Ok(incomplete());
        };
        if op.start < part.range.start || op.start >= op.end || op.end > part.range.end {
            return Ok(incomplete());
        }
        op.start -= part.range.start;
        op.end -= part.range.start;
        let Some(source) = project
            .program
            .get_source_file(&format!("/work/{}", part.name))
        else {
            return Ok(incomplete());
        };
        op.place = crate::site_range(source, op.start, op.end)?;
        fragments
            .get_mut(part.name)
            .ok_or("missing measured fragment")?
            .effects
            .push(effect);
    }
    Ok(Assembly {
        complete: true,
        fragments,
    })
}
