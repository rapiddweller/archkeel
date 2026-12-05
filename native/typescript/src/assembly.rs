// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Verify an assembled script against a selected page and map its operations to source files.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use archkeel_facts::data::RuntimeSite;
use archkeel_facts::identity::inside;
use archkeel_facts::request::TypeScriptAssembly;
use archkeel_snapshot::paths::{normpath, within};
use archkeel_snapshot::Snapshot;
use serde::Deserialize;

use crate::outside_page::{is_html, script_sources, PageScript};
use crate::source::{Source, Span};
use crate::syntax::{bounded_wrapper, Parsers};

#[derive(Clone)]
pub(crate) struct File {
    pub bytes: Vec<u8>,
    pub real: String,
    pub writes: Vec<(Span, Option<RuntimeSite>)>,
    pub dynamic: Vec<(Span, Option<RuntimeSite>)>,
    pub unresolved: Vec<Span>,
    pub standalone: bool,
}

pub(crate) struct Context {
    pub files: BTreeMap<String, File>,
    pub page: Vec<u8>,
    pub complete: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    artifact: String,
    prefix: String,
    separator: String,
    suffix: String,
    parts: Vec<String>,
}

struct Part {
    path: String,
    range: Range<usize>,
}

fn safe_path(path: &str) -> bool {
    !path.contains('\0') && path != "." && inside(path) && normpath(path) == path
}

pub(crate) fn read(
    snapshot: &mut Snapshot,
    parsers: &mut Parsers,
    request: &TypeScriptAssembly,
    roots: &[String],
    selected: &[String],
) -> Option<Context> {
    if !safe_path(&request.page)
        || !safe_path(&request.manifest)
        || !roots.iter().any(|root| within(root, &request.page))
        || !is_html(&request.page)
        || selected.contains(&request.page)
    {
        return None;
    }
    let manifest: Manifest = serde_json::from_slice(&snapshot.capture(&request.manifest)?).ok()?;
    if !safe_path(&manifest.artifact) || manifest.parts.is_empty() {
        return None;
    }
    let mut real_paths = BTreeSet::new();
    for path in [&request.manifest, &request.page, &manifest.artifact] {
        if !real_paths.insert(snapshot.real(path)?) {
            return None;
        }
    }
    let mut files = BTreeMap::new();
    let mut spans = Vec::new();
    let mut source = manifest.prefix.as_bytes().to_vec();
    let mut names = BTreeSet::new();
    for (index, name) in manifest.parts.iter().enumerate() {
        if !safe_path(name)
            || !selected.iter().any(|file| file == name)
            || !names.insert(name.clone())
            || *name == manifest.artifact
            || *name == request.page
        {
            return None;
        }
        let real = snapshot.real(name)?;
        if !real_paths.insert(real.clone()) {
            return None;
        }
        let bytes = snapshot.capture(name)?;
        std::str::from_utf8(&bytes).ok()?;
        if index != 0 {
            source.extend_from_slice(manifest.separator.as_bytes());
        }
        let start = source.len();
        source.extend_from_slice(&bytes);
        spans.push(Part {
            path: name.clone(),
            range: start..source.len(),
        });
        files.insert(
            name.clone(),
            File {
                bytes,
                real,
                writes: Vec::new(),
                dynamic: Vec::new(),
                unresolved: Vec::new(),
                standalone: false,
            },
        );
        if u64::try_from(source.len()).ok()? > archkeel_snapshot::MAX_FILE_BYTES {
            return None;
        }
    }
    source.extend_from_slice(manifest.suffix.as_bytes());
    if u64::try_from(source.len()).ok()? > archkeel_snapshot::MAX_FILE_BYTES
        || source.contains(&b'\r')
        || source.contains(&0)
        || source
            .windows(8)
            .any(|window| window.eq_ignore_ascii_case(b"</script"))
        || source.windows(4).any(|window| window == b"<!--")
        || snapshot.capture(&manifest.artifact)? != source
    {
        return None;
    }
    let page = snapshot.capture(&request.page)?;
    std::str::from_utf8(&page).ok()?;
    if page.contains(&0) {
        return None;
    }
    Some(page_context(
        parsers,
        source,
        spans,
        files,
        page,
        &manifest.artifact,
    ))
}

fn page_context(
    parsers: &mut Parsers,
    source: Vec<u8>,
    spans: Vec<Part>,
    mut files: BTreeMap<String, File>,
    page: Vec<u8>,
    artifact: &str,
) -> Context {
    let scripts = script_sources(&page);
    let matches = scripts
        .loaded
        .iter()
        .filter(|(_, script)| match script {
            PageScript::Inline {
                module: false,
                body,
                ..
            } => page.get(body.clone()) == Some(source.as_slice()),
            _ => false,
        })
        .count();
    let complete = !scripts.admission_incomplete
        && matches == 1
        && measure(parsers, &source, &spans, &mut files, artifact).is_some();
    if !complete {
        for file in files.values_mut() {
            file.writes.clear();
            file.dynamic.clear();
            file.unresolved.clear();
        }
    }
    Context {
        files,
        page,
        complete,
    }
}

fn measure(
    parsers: &mut Parsers,
    source: &[u8],
    spans: &[Part],
    files: &mut BTreeMap<String, File>,
    artifact: &str,
) -> Option<()> {
    let (tree, _) = parsers.parse(false, source)?;
    let root = tree.root_node();
    if archkeel_snapshot::work::depth_limit()
        .is_some_and(|limit| crate::parse::brackets_too_deep(root, limit))
    {
        archkeel_snapshot::work::refuse_depth(artifact);
        return None;
    }
    let ranges: Vec<_> = spans.iter().map(|part| part.range.clone()).collect();
    if root.has_error() || !bounded_wrapper(root, source, &ranges) {
        return None;
    }
    let writes = crate::outside_forms::writes_of(root, source, false);
    let accesses = crate::outside_forms::global_accesses(root, source, |node| {
        writes.iter().any(|write| {
            node.start_byte() >= write.target.start && node.end_byte() <= write.target.end
        })
    });
    for write in writes {
        let (part, mapped) = map(&write.span, spans, files)?;
        let site = crate::outside_forms::runtime_site(root, &write.span, source, &part.path);
        let file = files.get_mut(&part.path)?;
        if write.dynamic {
            file.dynamic.push((mapped, site));
        } else if write.opaque {
            file.dynamic.push((mapped.clone(), site));
            file.unresolved.push(mapped);
        } else {
            file.writes.push((mapped, site));
        }
    }
    for span in accesses {
        let (part, mapped) = map(&span, spans, files)?;
        files.get_mut(&part.path)?.unresolved.push(mapped);
    }
    Some(())
}

fn map<'a>(
    span: &Span,
    parts: &'a [Part],
    files: &BTreeMap<String, File>,
) -> Option<(&'a Part, Span)> {
    let mut owners = parts.iter().filter(|part| {
        span.bytes.start >= part.range.start
            && span.bytes.end <= part.range.end
            && span.bytes.start < span.bytes.end
    });
    let part = owners.next()?;
    if owners.next().is_some() {
        return None;
    }
    let file = files.get(&part.path)?;
    let bytes = (span.bytes.start - part.range.start)..(span.bytes.end - part.range.start);
    Some((part, Source::new(&file.bytes).byte_span(bytes)))
}

#[cfg(test)]
#[path = "assembly_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "assembly_identity_tests.rs"]
mod identity_tests;
