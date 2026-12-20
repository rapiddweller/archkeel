// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The test sources that a scan leaves out, and the gap of each import into one
//! (`explore_scope.ExcludedTests`).
//!
//! The walk has the rules of `Path.rglob("*")`: it lists a symlinked directory and does not enter
//! it. A path counts as a test as written and as resolved, so a link cannot hide a test source.

use std::collections::{HashMap, HashSet};

use archkeel_facts::data::GapData;
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::{FactId, ModuleName};
use archkeel_facts::vocab::{Area, ResolutionDimension};
use archkeel_facts::{GapFact, ImportFact, Record};
use archkeel_source::paths::join;
use archkeel_source::{Hidden, SourceTree};

use super::failures::record;
use crate::discover::{is_excluded_path, test_in_scope};
use crate::names::{below_root, module_for, scoped};

/// `NO_PRODUCTION_SOURCE`.
const NO_PRODUCTION_SOURCE: &str = "No production source files in scope after the test exclusion";

pub(super) struct Excluded {
    modules: HashSet<String>,
    prefixes: HashSet<String>,
    files: usize,
    /// The dangling `*.py` links of the walk. Python also judges the target of such a link
    /// (`resolve()` without a check); the native walk cannot read it, so each is a gap (L-30).
    dangling: Vec<String>,
    /// The minor version of the interpreter, for the module names (`names::module_for`).
    minor: PyMinor,
}

impl Excluded {
    /// `ExcludedTests.find`.
    pub(super) fn find(
        source_tree: &mut SourceTree,
        roots: &[String],
        namespace: &str,
        minor: PyMinor,
        excluded_paths: &[String],
    ) -> Self {
        let mut found = Self {
            minor,
            modules: HashSet::new(),
            prefixes: HashSet::new(),
            files: 0,
            dangling: Vec::new(),
        };
        for root in roots {
            if !source_tree.is_dir(root) {
                continue;
            }
            let source_root = root.trim_end_matches('/');
            let mut pending = vec![source_root.to_owned()];
            while let Some(directory) = pending.pop() {
                found.walk(
                    source_tree,
                    (source_root, &directory),
                    namespace,
                    excluded_paths,
                    &mut pending,
                );
            }
        }
        found
    }

    /// One directory of the walk: its test packages, its test files and the directories to enter.
    fn walk(
        &mut self,
        source_tree: &mut SourceTree,
        (source_root, directory): (&str, &str),
        namespace: &str,
        excluded_paths: &[String],
        pending: &mut Vec<String>,
    ) {
        let (files, directories) = source_tree.entries(directory);
        for name in &directories {
            let rel = join(directory, name);
            self.directory(source_tree, (source_root, &rel), namespace, excluded_paths);
            if !SourceTree::is_link(source_tree, &rel) {
                pending.push(rel);
            }
        }
        let sources = files.iter().chain(&directories);
        for name in sources.filter(|name| name.ends_with(".py")) {
            let rel = join(directory, name);
            if let Some(real) = source_tree.real(&rel) {
                self.file(source_root, &[rel, real], namespace, excluded_paths);
            }
        }
        // A dangling link: Python resolves it without a check, so it is judged as written.
        for entry in source_tree.hidden_entries(directory) {
            match entry {
                Hidden::Dangling(name) if name.ends_with(".py") => {
                    let rel = join(directory, &name);
                    self.file(
                        source_root,
                        std::slice::from_ref(&rel),
                        namespace,
                        excluded_paths,
                    );
                    self.dangling.push(rel);
                }
                _ => {}
            }
        }
    }

    fn directory(
        &mut self,
        source_tree: &mut SourceTree,
        (source_root, rel): (&str, &str),
        namespace: &str,
        excluded_paths: &[String],
    ) {
        let Some(real) = source_tree.real(rel) else {
            return;
        };
        let init = format!("{rel}/__init__.py");
        if Self::excluded_matches(&init, excluded_paths)
            || Self::excluded_matches(&format!("{real}/__init__.py"), excluded_paths)
        {
            self.prefixes
                .extend(module_name(source_root, &init, namespace, self.minor));
        }
    }

    /// One `*.py` path as written and as resolved: an excluded source adds its module names.
    fn file(
        &mut self,
        source_root: &str,
        paths: &[String],
        namespace: &str,
        excluded_paths: &[String],
    ) {
        if !paths
            .iter()
            .any(|path| Self::excluded_matches(path, excluded_paths))
        {
            return;
        }
        self.files += 1;
        for path in paths {
            self.modules
                .extend(module_name(source_root, path, namespace, self.minor));
        }
    }

    /// `ExcludedTests.match`: the first name that is an excluded module or in an excluded package.
    fn matched<'n>(&self, names: &'n [String]) -> Option<&'n String> {
        names.iter().find(|name| {
            self.modules.contains(*name)
                || self.prefixes.iter().any(|prefix| {
                    name.as_str() == prefix
                        || name
                            .strip_prefix(prefix.as_str())
                            .is_some_and(|r| r.starts_with('.'))
                })
        })
    }

    fn excluded_matches(path: &str, excluded_paths: &[String]) -> bool {
        test_in_scope(path, excluded_paths) || is_excluded_path(path, excluded_paths)
    }

    /// `ExcludedTests.gaps`: the gap of each import into an excluded test source, and one gap when
    /// the exclusion left no source.
    pub(super) fn gaps(
        &self,
        imports: &[Record<ImportFact>],
        bindings: &HashMap<&str, HashSet<String>>,
        no_source: bool,
    ) -> Vec<Record<GapFact>> {
        let mut gaps = Vec::new();
        for import in imports {
            let data = import.payload().data();
            let target = data.target_module.as_str();
            let mut names = vec![target.to_owned()];
            let bound = |symbol: &str| bindings.get(target).is_some_and(|set| set.contains(symbol));
            let symbol = data.symbol.as_deref().filter(|symbol| *symbol != "*");
            if let Some(symbol) = symbol.filter(|symbol| !bound(symbol)) {
                names.push(format!("{target}.{symbol}"));
            }
            if let Some(excluded) = self.matched(&names) {
                gaps.push(import_gap(import, data.source_module.as_str(), excluded));
            }
        }
        if self.files > 0 && no_source {
            gaps.push(empty_scope_gap());
        }
        let mut dangling: Vec<&String> = self.dangling.iter().collect();
        dangling.sort();
        gaps.extend(dangling.into_iter().map(|rel| dangling_gap(rel)));
        gaps
    }
}

/// `_module_names`: the module name of a path, or its name under the source root.
fn module_name(source_root: &str, path: &str, namespace: &str, minor: PyMinor) -> Option<String> {
    if namespace.is_empty() {
        return scoped(path, namespace, &[source_root.to_owned()], minor);
    }
    if let Some(name) = module_for(path, namespace, minor) {
        return Some(name);
    }
    let rest = below_root(path, source_root)?;
    let mut parts: Vec<&str> = rest.split('/').collect();
    let last = parts.pop()?;
    // `with_suffix("")` keeps the name of a dot file such as `.py`.
    parts.push(if last.len() > 3 {
        &last[..last.len() - 3]
    } else {
        last
    });
    if parts.last() == Some(&"__init__") {
        parts.pop();
    }
    (!parts.is_empty()).then(|| parts.join("."))
}

fn import_gap(import: &Record<ImportFact>, source_module: &str, excluded: &str) -> Record<GapFact> {
    let parts = [
        Part::Text("excluded test import"),
        Part::Text(import.fact_id().as_str()),
        Part::Text(excluded),
    ];
    let mut data = GapData::at("Import target is an excluded test source", source_module);
    data.source_module = Some(ModuleName::new(source_module));
    data.resolution_dimension = Some(ResolutionDimension::Imports);
    let head = (
        stable_id("UNKNOWN", &parts),
        Area::Source,
        format!(
            "{source_module} imports {excluded}, an excluded test source. If {excluded} is \
             production code, declare your test sources in scan.exclude. See excluded_sources \
             for the excluded files."
        ),
    );
    let fact_ids = vec![FactId::new(import.fact_id().as_str())];
    let gap = GapFact::SourceResolutionGap(data);
    record(
        head,
        vec![source_module.to_owned()],
        import.evidence_ids.clone(),
        fact_ids,
        gap,
    )
}

/// L-30: the test exclusion cannot judge a dangling link, so the scope is never full.
fn dangling_gap(rel: &str) -> Record<GapFact> {
    let parts = [Part::Text("dangling test link"), Part::Text(rel)];
    let title = format!("Test exclusion cannot judge the dangling link {rel}");
    let head = (stable_id("UNKNOWN", &parts), Area::Source, title.clone());
    let gap = GapFact::CollectionGap(GapData::at(&title, ""));
    record(head, vec![rel.to_owned()], Vec::new(), Vec::new(), gap)
}

fn empty_scope_gap() -> Record<GapFact> {
    let parts = [Part::Text(NO_PRODUCTION_SOURCE), Part::Text("")];
    let head = (
        stable_id("UNKNOWN", &parts),
        Area::Source,
        NO_PRODUCTION_SOURCE.to_owned(),
    );
    let gap = GapFact::CollectionGap(GapData::at(NO_PRODUCTION_SOURCE, ""));
    record(head, Vec::new(), Vec::new(), Vec::new(), gap)
}

#[cfg(test)]
#[path = "../../tests/unit/survey/excluded_tests.rs"]
mod tests;
use archkeel_facts::pyminor::PyMinor;
