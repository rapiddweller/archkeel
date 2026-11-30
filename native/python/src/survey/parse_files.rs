// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Reading the selected files of a scan: decode, parse and name each module, and a record for each
//! file that does not read, is shadowed or is unseen.

use std::collections::HashSet;

use archkeel_facts::pyminor::PyMinor;
use archkeel_facts::vocab::ExceptionName;
use archkeel_facts::{GapFact, Record};
use archkeel_snapshot::Snapshot;

use super::failures::{self, early, NOT_FOUND};
use crate::discover::{self, Unseen};
use crate::module::Module;
use crate::names;
use crate::parse::{parse, ParseFailure as Failure};
use crate::source::{decode, newlines};

pub(super) struct Parsed {
    pub(super) modules: Vec<Module>,
    /// The failures in the order of the selection, the shadowed modules and the unseen files.
    pub(super) gaps: Vec<Record<GapFact>>,
    pub(super) files_read: u64,
}

/// `parse_unshadowed`: the modules of the selected files that the import system can reach and
/// that read, decode, parse and have a module name; a record for each other file.
pub(super) fn parse_unshadowed(
    snapshot: &mut Snapshot,
    scope: &discover::Scope,
    (namespace, roots): (&str, &[String]),
    minor: PyMinor,
) -> Parsed {
    let shadowed = names::shadowed_in(&scope.selected, namespace, roots, minor);
    let skipped: HashSet<&str> = shadowed.iter().map(|item| item.file.as_str()).collect();
    let mut parsed = Parsed {
        modules: Vec::new(),
        gaps: Vec::new(),
        files_read: 0,
    };
    let mut unseen: Vec<Unseen> = scope
        .unseen
        .iter()
        .filter(|item| !matches!(item, Unseen::Missing(_)))
        .cloned()
        .collect();
    for rel in scope
        .selected
        .iter()
        .filter(|rel| !skipped.contains(rel.as_str()))
    {
        let Some(raw) = snapshot.read(rel) else {
            match unread(snapshot, rel) {
                Ok(failure) => parsed.gaps.push(failures::failure(rel, &failure)),
                Err(item) => unseen.push(item),
            }
            continue;
        };
        parsed.files_read += 1;
        match parsed_module(rel, &raw, (namespace, roots), minor) {
            Ok(module) => parsed.modules.push(module),
            Err(failure) => parsed.gaps.push(failures::failure(rel, &failure)),
        }
    }
    parsed.gaps.extend(shadowed.iter().map(failures::shadowed));
    for item in &unseen {
        let rel = item.path();
        let reason = item
            .reason(snapshot)
            .unwrap_or_else(|| format!("Source unseen: {rel}"));
        let gap = if matches!(item, Unseen::Generated(_)) {
            failures::file_gap(rel, "generated_source_excluded", reason)
        } else {
            failures::unseen(rel, &reason)
        };
        parsed.gaps.push(gap);
    }
    parsed
}

/// Why a selected file did not read: the failure of Python, or a file that the native
/// collector does not see (over the size limit, AD-367 point 4).
fn unread(snapshot: &mut Snapshot, rel: &str) -> Result<Failure, Unseen> {
    if snapshot.size_gap(rel).is_some() {
        return Err(Unseen::Oversized(rel.to_owned()));
    }
    if snapshot.is_dir(rel) {
        return Ok(early(ExceptionName::IsADirectoryError, "Is a directory"));
    }
    if snapshot.real(rel).is_none() {
        return Ok(early(ExceptionName::FileNotFoundError, NOT_FOUND));
    }
    Ok(early(
        ExceptionName::OsError,
        "the native collector cannot read the file",
    ))
}

/// Decode, parse and name one file, in the order of `parse_sources`.
fn parsed_module(
    rel: &str,
    raw: &[u8],
    (namespace, roots): (&str, &[String]),
    minor: PyMinor,
) -> Result<Module, Failure> {
    crate::source::declared_encoding(raw).map_err(|name| {
        let message = format!("source_encoding: the file declares the encoding {name}");
        early(ExceptionName::SyntaxError, &message)
    })?;
    let decode_error = || early(ExceptionName::UnicodeDecodeError, "UnicodeDecodeError");
    let text = newlines(decode(raw).ok_or_else(decode_error)?);
    let tree = parse(&text, minor)?;
    let name = names::scoped(rel, namespace, roots, minor)
        .ok_or_else(|| early(ExceptionName::ValueError, "ValueError"))?;
    Ok(Module::new(rel.to_owned(), name, text.into_owned(), tree))
}

/// The parsed modules of a request and their binders, as the survey reads them (the dump of
/// the definition table, AD-377).
#[cfg(feature = "dump")]
pub(crate) struct Modules {
    pub minor: PyMinor,
    pub modules: Vec<Module>,
    pub binders: Vec<super::binders::Binders>,
    pub gaps: Vec<Record<GapFact>>,
}
#[cfg(feature = "dump")]
pub(crate) fn modules(prepared: &crate::requirement::Prepared) -> Result<Modules, String> {
    let request: &archkeel_facts::request::PythonRequest = &prepared.request;
    let mut snapshot = Snapshot::new(&request.snapshot.root);
    let minor: PyMinor = prepared.interpreter.version.minor();
    let mut scope = discover::scope(
        &mut snapshot,
        &request.scope.roots,
        archkeel_facts::request::PythonRequest::excludes_test_sources(request),
    );
    scope.exclude_generated(
        request
            .resolver
            .exclude_generated_sources
            .as_deref()
            .unwrap_or_default(),
    );
    let naming = (
        String::as_str(&request.scope.namespace),
        Vec::as_slice(&request.scope.roots),
    );
    let parsed = parse_unshadowed(&mut snapshot, &scope, naming, minor);
    let binders = parsed
        .modules
        .iter()
        .map(|module| super::binders::Binders::of(&module.tree))
        .collect();
    Ok(Modules {
        minor,
        modules: parsed.modules,
        binders,
        gaps: parsed.gaps,
    })
}
