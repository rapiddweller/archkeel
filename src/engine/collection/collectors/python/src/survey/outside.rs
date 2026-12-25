// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The code of the repository outside the scan that can write a module of the scan (#1522,
//! AD-770). Such a write changes a route: `app.lib.f = secret` in a script makes
//! `from app.lib import f` give a private function.
//!
//! The walk reads the source tree outside the scan modules. It does not enter `.git`, a symbolic
//! link, `__pycache__`, `node_modules`, a directory with a `CACHEDIR.TAG` (build output, AD-432) or
//! a `pyvenv.cfg` (installed packages). A test file (`is_test_source`) is not read: the stated
//! premise of the run covers test code, as it covers code outside the repository.
//!
//! - A Python file is read with the escape rule of AD-504 (`uses.rs`): a use of a module of the scan
//!   other than a load or call of an attribute escapes that module. A literal import call of a
//!   module of the scan escapes it and the packages above it.
//! - An import-system site in an outside file has unknown process reach.
//!   A hazard inferred only from a string is covered by the scope premise.
//! - An outside Python file that the collector cannot read, decode or parse leaves a gap.
//! - The walk does not search extension sources for dotted words (AD-2260 rules 6 and 10).
//!
//! An escape leaves a runtime window (AD-2210). A write that the repository does not show
//! (a name built at run time, code outside the repository) is the stated premise of the run.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use archkeel_facts::data::{
    GapData, GapEffect, OperationAnchor, RuntimeSite, RuntimeSiteKind, RuntimeWitness,
};
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::{FactId, ModuleName};
use archkeel_facts::pyminor::PyMinor;
use archkeel_facts::vocab::ResolutionDimension;
use archkeel_facts::{GapFact, Record};
use archkeel_source::paths::{is_cache_tag, join, CACHE_TAG};
use archkeel_source::{Entry, SourceTree};
use ruff_text_size::TextRange;

use super::binders::Binders;
use super::bound::Bound;
use super::hazards::IMPORT_SYSTEM;
use super::hazards_split::RootShadows;
use super::imports::Written;
use super::uses::Escapes;
use crate::discover::is_test_source;
use crate::module::{EvidenceMap, Module};
use crate::parse::parse;
use crate::source::{declared_encoding, decode, newlines};

/// The package of the names of the modules of the repository outside the scan. It is no Python
/// name, so it can be the name of no module of the scan.
const OUTSIDE: &str = "<outside>";

/// The directories that the walk does not enter by their name. Each file below a test directory
/// is a test source (`is_test_source`).
const SKIPPED: [&str; 6] = [
    ".git",
    "__pycache__",
    "node_modules",
    "test",
    "tests",
    "__tests__",
];

/// The files that prove a directory as build output or as installed packages.
const VENV_MARKER: &str = "pyvenv.cfg";

/// The legacy reason word identifies existing outside-file windows.
const WITHHELD: &str = "outside_file_withholds_symbols";

/// One site of a file outside the scan that can change the modules that it names (#1963).
pub(super) struct Withheld {
    file: String,
    line: Option<i64>,
    site: String,
    modules: Vec<String>,
    import_system: bool,
    operation: Option<RuntimeSite>,
}

/// The runtime effect of each outside-file site.
pub(super) fn gaps(withheld: &[Withheld]) -> Vec<Record<GapFact>> {
    let mut places = BTreeMap::<_, BTreeSet<&str>>::new();
    for found in withheld {
        let key = (
            found.file.as_str(),
            found.line,
            found.site.as_str(),
            found.import_system,
            found.operation.as_ref(),
        );
        places
            .entry(key)
            .or_default()
            .extend(found.modules.iter().map(String::as_str));
    }
    places
        .into_iter()
        .map(|((file, line, site, import_system, operation), modules)| {
            let count = BTreeSet::len(&modules);
            let unit = if count == 1 { "module" } else { "modules" };
            let at = line.map_or_else(|| file.to_owned(), |line| format!("{file}:{line}"));
            let prefix = format!("{WITHHELD}: {at} {site} names {count} {unit} of the scan");
            let reason = if import_system {
                format!("{WITHHELD}: {at} {site}; whole-scope hold for import edges and the window inventory because process reach is unknown")
            } else if operation.is_some() {
                format!("{prefix}; their namespaces can change at runtime")
            } else {
                format!("{prefix}; the operation is not known")
            };
            let legacy = format!("{prefix}; their symbol records are withheld");
            let anchor = match operation.map(|site| &site.witness) {
                Some(RuntimeWitness::ExactOperation { anchor, .. }) => anchor.as_str(),
                _ => "",
            };
            let id = FactId::new(stable_id("UNKNOWN", &[Part::Text(&legacy), Part::Text(anchor)]));
            let mut data = GapData::at(&reason, "");
            data.resolution_dimension = Some(ResolutionDimension::Imports);
            data.runtime_hazard = operation.is_some();
            data.window_inventory_incomplete = operation.is_none();
            data.runtime_site_kind = operation.map(|_| RuntimeSiteKind::DynamicImport);
            data.runtime_site = operation.cloned();
            data.file = Some(file.to_owned());
            data.line = line;
            data.effect = Some(if import_system {
                GapEffect::Edges {
                    sources: modules.into_iter().map(ModuleName::new).collect(),
                }
            } else {
                GapEffect::Symbols {
                    modules: modules.into_iter().map(ModuleName::new).collect(),
                }
            });
            let gap = GapFact::SourceResolutionGap(data);
            Record::unknown(id, &reason, None, "", gap)
        })
        .collect()
}

/// The files of the repository that the walk reads.
#[derive(Default)]
struct Files {
    python: Vec<String>,
    native: Vec<String>,
}

/// The sources and the witnesses of writes outside the scan.
pub(super) struct Outside {
    pub(super) modules: Vec<Module>,
    pub(super) binders: Vec<Binders>,
    pub(super) bounds: Vec<Bound>,
    pub(super) written: HashSet<String>,
    pub(super) withheld: Vec<Withheld>,
    pub(super) unread: Vec<Record<GapFact>>,
    pub(super) shadows: RootShadows,
}

impl Outside {
    pub(super) fn add_hazards(&mut self, scan: &[Module], imports: &mut [Written]) {
        let names = scan.iter().map(|module| module.name.clone()).collect();
        let (literals, hazards) = super::hazards_split::split(
            (&self.modules, &self.binders, &self.bounds),
            imports,
            &self.shadows,
        );
        // A resource anchor imports its package like a written import and hands out no module.
        for (index, load) in literals.iter().filter(|(_, load)| load.returned.is_some()) {
            let hit = reached(&load.target, &names);
            let module = &self.modules[*index];
            self.withheld.extend(site_of(
                module,
                "import call",
                (&load.range, Some(load.scope.as_str())),
                &hit,
                false,
            ));
            self.written.extend(hit);
        }
        // The full set bounds the missing import evidence. It is not a set of observed targets.
        let scope: Vec<String> = names.into_iter().collect();
        for (index, site) in hazards
            .iter()
            .filter(|(_, site)| site.kind == IMPORT_SYSTEM)
        {
            let module = &self.modules[*index];
            self.withheld.extend(site_of(
                module,
                &site.detail,
                (&site.range, None),
                &scope,
                true,
            ));
        }
    }

    pub(super) fn escape_gaps(
        &mut self,
        escapes: Vec<Escapes>,
        evidence: &mut EvidenceMap,
    ) -> Vec<Record<GapFact>> {
        let mut gaps = Vec::new();
        let covered = HashMap::new();
        for (module, escape) in self.modules.iter().zip(escapes) {
            if escape.modules.is_empty() {
                continue;
            }
            self.written.extend(escape.modules.iter().cloned());
            if !escape.unmeasured.is_empty() {
                self.withheld.push(Withheld {
                    file: module.rel.clone(),
                    line: None,
                    site: "use of a module".to_owned(),
                    modules: escape.unmeasured.iter().cloned().collect(),
                    import_system: false,
                    operation: None,
                });
            }
            gaps.extend(escape.gaps(&covered, evidence, Some(OUTSIDE)));
        }
        gaps
    }
}

/// Read files outside the scan once.
pub(super) fn inspect(
    source_tree: &mut SourceTree,
    (roots, selected): (&[String], &[String]),
    excluded_paths: &[String],
) -> Outside {
    let selected: HashSet<&str> = selected.iter().map(String::as_str).collect();
    let files = walk(source_tree, &selected, excluded_paths);
    let roots: HashSet<String> = roots
        .iter()
        .map(|root| {
            root.trim_start_matches("./")
                .trim_end_matches('/')
                .to_owned()
        })
        .collect();
    let paths = selected
        .iter()
        .copied()
        .chain(files.python.iter().chain(&files.native).map(String::as_str));
    let mut shadows = RootShadows::default();
    paths.for_each(|rel| shadows.add_path(&roots, rel));
    let mut outside = Vec::new();
    let mut unread = Vec::new();
    for rel in &files.python {
        match read(source_tree, rel, Vec::len(&outside)) {
            Ok(module) => outside.push(module),
            Err(reason) => unread.push(super::failures::file_gap(rel, &reason, reason.clone())),
        }
    }
    let binders: Vec<Binders> = outside
        .iter()
        .map(|module| Binders::of(&module.tree))
        .collect();
    let bounds: Vec<_> = outside
        .iter()
        .map(|module| Bound::of(&module.tree.body))
        .collect();
    Outside {
        modules: outside,
        binders,
        bounds,
        written: HashSet::new(),
        withheld: Vec::new(),
        unread,
        shadows,
    }
}

fn reached(text: &str, names: &HashSet<String>) -> Vec<String> {
    let parts: Vec<&str> = text.split('.').collect();
    let Some(module) = (1..=parts.len())
        .rev()
        .map(|count| parts[..count].join("."))
        .find(|prefix| names.contains(prefix.as_str()))
    else {
        return Vec::new();
    };
    let below = format!("{module}.");
    names
        .iter()
        .filter(|name| {
            name.starts_with(&below) || module.starts_with(&format!("{name}.")) || **name == module
        })
        .cloned()
        .collect()
}

/// The site of `module` that names `hit`, or `None` when it names no module of the scan.
fn site_of(
    module: &Module,
    site: &str,
    (range, item): (&TextRange, Option<&str>),
    hit: &[String],
    import_system: bool,
) -> Option<Withheld> {
    let modules: Vec<String> = hit
        .iter()
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let operation = (|| {
        let item = item?;
        let expression = super::statement::normalize(module.source_of(range)?);
        let anchor = OperationAnchor::of(item, &expression)?;
        let effect = serde_json::to_string(&(expression, &modules)).ok()?;
        RuntimeSite::exact(&module.rel, OUTSIDE, anchor, &effect)
    })();
    (import_system || !modules.is_empty()).then(|| Withheld {
        file: module.rel.clone(),
        line: Some(module.location(range).line),
        site: site.to_owned(),
        modules,
        import_system,
        operation,
    })
}

fn read(source_tree: &mut SourceTree, rel: &str, index: usize) -> Result<Module, String> {
    let raw = source_tree.read(rel).ok_or_else(|| {
        source_tree
            .size_gap(rel)
            .unwrap_or_else(|| format!("Cannot read outside Python source: {rel}"))
    })?;
    declared_encoding(&raw).map_err(|name| {
        format!("Cannot decode outside Python source: {rel} declares encoding {name}")
    })?;
    let text = decode(&raw)
        .map(newlines)
        .ok_or_else(|| format!("Cannot decode outside Python source as UTF-8: {rel}"))?;
    let tree = parse(&text, PyMinor::Py314).map_err(|failure| {
        format!(
            "Cannot parse outside Python source: {rel}:{}: {}",
            failure.line, failure.message
        )
    })?;
    let name = format!("{OUTSIDE}.f{index}");
    Ok(Module::new(rel.to_owned(), name, text.into_owned(), tree))
}

/// True when the directory holds a regular `CACHEDIR.TAG` with the valid signature: the rule of the
/// repository walk (AD-432). An empty tag, a wrong one or a directory of that name skips nothing.
fn has_cache_tag(
    source_tree: &mut SourceTree,
    names: &HashMap<&str, Entry>,
    directory: &str,
) -> bool {
    names.get(CACHE_TAG) == Some(&Entry::File)
        && source_tree
            .read(&join(directory, CACHE_TAG))
            .is_some_and(|raw| is_cache_tag(&raw))
}

/// Outside fixture containers and malformed script fixtures (e.g. `*.scr.py`) hold test data,
/// never production modules or importable scripts that alter scanned bindings.
fn is_outside_fixture(rel: &str) -> bool {
    let mut parts = rel
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".");
    let Some(name) = parts.next_back() else {
        return false;
    };
    name.ends_with(".scr.py")
        || parts.any(|part| matches!(part, "fixtures" | "__fixtures__" | "testdata"))
}

/// The Python files and the compiled module files of the source tree outside the scan modules.
fn walk(
    source_tree: &mut SourceTree,
    selected: &HashSet<&str>,
    excluded_paths: &[String],
) -> Files {
    let mut files = Files::default();
    let mut pending = vec![String::new()];
    while let Some(directory) = pending.pop() {
        let Some(entries) = source_tree.listing(if String::is_empty(&directory) {
            "."
        } else {
            &directory
        }) else {
            continue;
        };
        let names: HashMap<&str, Entry> = entries
            .iter()
            .map(|(n, e)| (String::as_str(n), *e))
            .collect();
        if names.get(VENV_MARKER) == Some(&Entry::File)
            || has_cache_tag(source_tree, &names, &directory)
        {
            continue;
        }
        for (name, entry) in &entries {
            let rel = join(&directory, name);
            let real = source_tree.real(&rel);
            if crate::discover::is_excluded_path(&rel, excluded_paths)
                || real
                    .as_deref()
                    .is_some_and(|r| crate::discover::is_excluded_path(r, excluded_paths))
            {
                continue;
            }
            let skip_outside = is_test_source(&rel)
                || is_outside_fixture(&rel)
                || real
                    .as_deref()
                    .is_some_and(|r| is_test_source(r) || is_outside_fixture(r));
            match entry {
                Entry::Directory if !SKIPPED.contains(&String::as_str(name)) => pending.push(rel),
                Entry::File if !selected.contains(String::as_str(&rel)) && !skip_outside => {
                    files.add(rel);
                }
                _ => {}
            }
        }
    }
    files.python.sort();
    files.native.sort();
    files
}

impl Files {
    fn add(&mut self, rel: String) {
        if rel.ends_with(".py") || rel.ends_with(".pyw") {
            self.python.push(rel);
        } else if rel.ends_with(".so") || rel.ends_with(".pyd") {
            // Only the file name is read: a compiled module can shadow a standard module.
            self.native.push(rel);
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/survey/outside_tests.rs"]
mod tests;
