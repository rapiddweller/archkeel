// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The import facts of one request, as `analyzer/typescript/collect.py` collects them.
//!
//! The files, inputs, coverage, file evidence, import records and import targets follow the
//! Python collector. The records are one for each statement. The expansion of a statement into one
//! record for each named binding (`_named_imports`), the symbols, the calls, the references, the
//! bindings and the constructs follow in the same reply, with the capability `inner-uml-v1`
//! (AD-340). The script globals belong to a later phase. It invents no evidence.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Write;

use archkeel_facts::envelope::{ExcludedSource, FileFact, Input, Provenance, Role};
use archkeel_facts::identity::module_identity;
use archkeel_facts::ids::ModuleName;
use archkeel_facts::request::TypeScriptRequest;
use archkeel_facts::{GapFact, Record, Section};

use crate::collected::Facts;
use crate::collection::{Collection, GapKind};
use crate::config::load_config;
use crate::kept::Pending;
use crate::options::Resolution;
use crate::records::write_reply;
use crate::resolver::Resolver;
use crate::syntax::Parsers;
use crate::test_sources::NO_PRODUCTION_SOURCE;
use archkeel_snapshot::paths::join;
use archkeel_snapshot::Snapshot;

const FEATURES: [&str; 4] = [
    "literal-imports",
    "relative-specifiers",
    "node-builtins",
    "local-runtime-closure",
];
// What the compiler's `trim()` removes (`collect._WHITESPACE`).
const COMPILER_SPACE: &str = " \t\n\u{b}\u{c}\r\u{a0}\u{1680}\u{2000}\u{2001}\u{2002}\u{2003}\u{2004}\u{2005}\u{2006}\u{2007}\u{2008}\u{2009}\u{200a}\u{2028}\u{2029}\u{202f}\u{205f}\u{3000}\u{feff}";

/// The reason of a project source under the scan roots that the TSConfig does not select.
const UNREAD: &str =
    "Source file under the scan roots is a code form that the collector does not read";
const UNSELECTED: &str = "Source file under the scan roots is not selected by the TSConfig";

/// The reply of one request, written into `out`: the imports, the symbols, the calls, the
/// references, the bindings and the constructs, with the capability `inner-uml-v1` (AD-340, PR
/// 4.3a-3d). The compressed bytes go to `out` as they are made.
pub fn reply(
    request: &TypeScriptRequest,
    provenance: Provenance,
    version: archkeel_facts::protocol::Version,
    out: impl Write,
) -> Result<(), String> {
    let (facts, pending) = gather(request, provenance, false);
    let done = write_reply(version, facts, &pending, out);
    drop(pending);
    done
}

/// The facts of a request for the unit tests: the targets, the gaps and the evidence.
#[cfg(test)]
pub(crate) fn collect(request: &TypeScriptRequest, provenance: Provenance) -> Facts {
    gather(request, provenance, false).0
}

pub(crate) fn gather(
    request: &TypeScriptRequest,
    provenance: Provenance,
    live: bool,
) -> (Facts, Pending) {
    let test_sources = request.resolver.test_sources.as_deref().unwrap_or_default();
    let roots: Vec<String> = request
        .scope
        .roots
        .iter()
        .map(|root| join(".", root))
        .collect();
    let mut snapshot = Snapshot::new(&request.snapshot.root);
    let config = load_config(&mut snapshot, &request.resolver.tsconfig, &roots);
    let mut resolver = Resolver::new(config.options, config.partial);
    if config.partial && resolver.options.unmodeled.is_empty() {
        if let Some(reason) = config.partial_reason {
            resolver.blocked = Some(crate::manifest::Unknown::new(reason));
        }
    }
    let bundler = request.resolver.bundler
        && resolver.blocked.is_none()
        && resolver.options.resolution() == Resolution::Bundler;
    let partial = config.partial;
    let reach = config.reach;
    let listed = select_tests(config.files, test_sources, &mut snapshot);
    let mut collection = Collection {
        request,
        namespace: &request.scope.namespace,
        roots: roots.clone(),
        snapshot,
        resolver,
        parsers: Parsers::new(),
        test_sources: test_sources.iter().map(String::as_str).collect(),
        code_index: request.resolver.test_sources.is_some(),
        assembly: BTreeMap::new(),
        assembly_page: None,
        assembly_complete: false,
        bundler,
        queue: Vec::new(),
        queued: HashSet::new(),
        excluded: Default::default(),
        gaps: BTreeMap::new(),
        page_loads: Vec::new(),
        http_gets: Vec::new(),
        page_scripts: BTreeMap::new(),
        reach: reach.into_iter().collect(),
        evidence: BTreeMap::new(),
        files: Vec::new(),
        imports: Vec::new(),
        targets: Vec::new(),
        read: 0,
        kept: BTreeMap::new(),
        order: Vec::new(),
        sites: HashMap::new(),
        installed: Vec::new(),
    };
    collection.queue = listed
        .iter()
        .filter(|rel| !collection.excluded_test(rel))
        .cloned()
        .collect();
    collection.queued = collection.queue.iter().cloned().collect();
    collection.configure_assembly(live);
    for rel in &listed {
        if collection.excluded_test(rel) {
            collection.excluded.insert(rel.clone());
        }
    }
    if request.excludes_test_sources() && !listed.is_empty() && collection.queue.is_empty() {
        collection
            .snapshot
            .problems
            .insert(NO_PRODUCTION_SOURCE.to_owned());
    }
    if request.resolver.bundler && !collection.bundler && collection.resolver.blocked.is_none() {
        collection.gap(
            "Bundler mode requires moduleResolution bundler",
            None,
            "",
            GapKind::Resolution,
        );
    }
    let mut index = 0;
    while index < collection.queue.len() {
        let rel = collection.queue[index].clone();
        collection.file(&rel);
        index += 1;
    }
    Collection::package_closure(&mut collection);
    collection.unselected(live);
    let problems: Vec<String> = collection.snapshot.problems.iter().cloned().collect();
    for problem in problems {
        collection.gap(&problem, None, "", GapKind::Collection);
    }
    let scope = roots
        .iter()
        .map(|root| {
            if collection.snapshot.is_dir(root) {
                format!("{root}/**")
            } else {
                root.clone()
            }
        })
        .collect();
    let symbols = crate::symbols::build(&mut collection);
    let http_gets = crate::http_get::finish(std::mem::take(&mut collection.http_gets), &symbols);
    let mut files = collection.files;
    files.sort_by(|left, right| left.rel_path.cmp(&right.rel_path));
    let mut selected_files = collection.queue;
    selected_files.sort();
    let gaps: Vec<Record<GapFact>> = collection.gaps.into_values().collect();
    let mut imports = collection.imports;
    imports.sort_by(|left, right| left.id.cmp(&right.id));
    let mut features = FEATURES.to_vec();
    if collection.bundler {
        features.push("bundler-mode-v1");
    }
    let pending = Pending {
        code_index: collection.code_index,
        kept: collection.kept,
        sites: collection.sites,
        bundler: collection.bundler,
        partial,
    };
    let facts = Facts {
        provenance,
        git_head: request.snapshot.git_head.clone(),
        dirty: serde_json::to_value(&request.snapshot.dirty).unwrap_or_default(),
        scope,
        sections: vec![
            Section::Imports(imports),
            Section::Symbols(symbols),
            Section::Unknowns(gaps.clone()),
        ],
        features,
        constructs: Vec::new(),
        inputs: collection.snapshot.inputs(|path, digest, selected| Input {
            path: path.to_owned(),
            digest: digest.to_owned(),
            role: Role::of_read(selected),
        }),
        files,
        imports: collection.targets,
        selected_files,
        excluded_sources: collection
            .excluded
            .into_iter()
            .map(|path| ExcludedSource {
                module: module_identity(collection.namespace, &path)
                    .ok()
                    .map(ModuleName::new),
                path,
            })
            .collect(),
        files_read: collection.read,
        gaps,
        page_loads: collection.page_loads,
        http_gets,
        evidence: collection.evidence.into_values().collect(),
    };
    (facts, pending)
}

fn select_tests(
    mut files: Vec<String>,
    test_sources: &[String],
    snapshot: &mut Snapshot,
) -> Vec<String> {
    if !test_sources.is_empty() {
        files.extend(
            test_sources
                .iter()
                .filter(|rel| !crate::installed::installed(snapshot, rel))
                .cloned(),
        );
        files.sort();
        files.dedup();
    }
    files
}

impl Collection<'_> {
    fn configure_assembly(&mut self, live: bool) {
        let Some(assembly) = self.request.resolver.assembly.clone() else {
            return;
        };
        let context = live
            .then(|| {
                crate::assembly::read(
                    &mut self.snapshot,
                    &mut self.parsers,
                    &assembly,
                    &self.roots,
                    &self.queue,
                )
            })
            .flatten();
        let (reason, page) = if let Some(context) = context {
            let complete = context.complete;
            self.assembly_complete = complete;
            self.assembly = context.files;
            self.assembly_page = Some((assembly.page.clone(), context.page));
            (
                if complete {
                    "Runtime dispatch coverage for the assembled context is incomplete"
                } else {
                    "The declared assembly context is incomplete"
                },
                true,
            )
        } else {
            ("The declared assembly context is incomplete", false)
        };
        for rel in self.queue.iter().filter(|_| !self.assembly_complete) {
            if self.assembly.contains_key(rel) {
                continue;
            }
            if let (Some(real), Some(bytes)) = (self.snapshot.real(rel), self.snapshot.capture(rel))
            {
                self.assembly.insert(
                    rel.clone(),
                    crate::assembly::File {
                        bytes,
                        real,
                        writes: Vec::new(),
                        dynamic: Vec::new(),
                        unresolved: Vec::new(),
                        standalone: false,
                    },
                );
            }
        }
        if page {
            self.page_loads(&assembly.page);
        }
        self.gap(reason, None, "", GapKind::RuntimeExport(None));
    }

    /// AD-488: each project source under the scan roots that the collection did not read is a
    /// coverage gap. The TSConfig can drop a file that holds an import, so silence could pass a
    /// rule. A test source that a 9.0.0 request removes is not a gap (AD-313). `reach` makes a
    /// package of an installed-package directory project source.
    fn unselected(&mut self, live: bool) {
        let roots = self.roots.clone();
        let reach = std::mem::take(&mut self.reach);
        for rel in crate::unselected::project_sources(&mut self.snapshot, &roots, &reach) {
            if live
                && crate::outside_page::is_html(&rel)
                && self
                    .assembly_page
                    .as_ref()
                    .is_none_or(|(page, _)| page != &rel)
            {
                self.page_loads(&rel);
            }
            if live && crate::outside_page::is_html(&rel) {
                continue;
            }
            if self.queued.contains(&rel) {
                continue;
            }
            if self.excluded_test(&rel) {
                self.excluded.insert(rel);
                continue;
            }
            let module = module_identity(self.namespace, &rel).unwrap_or_default();
            let Some(reason) = self.unread_reason(&rel) else {
                continue;
            };
            self.gap(&reason, None, &module, GapKind::Collection);
        }
    }

    /// The reason of the gap for a project source that the collection did not read, or `None` for
    /// a page that holds no script element (#1528).
    fn unread_reason(&mut self, rel: &str) -> Option<String> {
        let Some(form) = crate::unselected::unread_form(rel) else {
            return Some(format!("{UNSELECTED}: {rel}"));
        };
        let silent = crate::unselected::is_page(rel)
            && self
                .snapshot
                .read(rel)
                .is_some_and(|text| !crate::unselected::page_with_code(&text));
        (!silent).then(|| format!("{UNREAD}: {rel}: {form}"))
    }

    fn file(&mut self, rel: &str) {
        let content = self
            .assembly
            .get(rel)
            .map(|file| file.bytes.clone())
            .or_else(|| self.snapshot.read(rel));
        let Some(content) = content else {
            let reason = self
                .snapshot
                .size_gap(rel)
                .unwrap_or_else(|| format!("Unreadable selected source: {rel}"));
            self.gap(&reason, None, "", GapKind::Collection);
            return;
        };
        let Ok(module) = module_identity(self.namespace, rel) else {
            self.gap(
                &format!("Source path has no module identity: {rel}"),
                None,
                "",
                GapKind::Collection,
            );
            return;
        };
        self.read += 1;
        self.snapshot.select(rel);
        let text = String::from_utf8_lossy(&content);
        let directory = match archkeel_snapshot::paths::dirname(rel) {
            "" => ".",
            directory => directory,
        };
        for name in crate::unselected::reference_types(&text) {
            let candidates = crate::unselected::type_candidates(directory, &name);
            self.reach.extend(candidates);
        }
        let evidence = self.file_evidence(rel, &text);
        self.files.push(FileFact::of(
            (rel, &module),
            text.trim_matches(|c| COMPILER_SPACE.contains(c)).is_empty(),
            evidence.clone(),
        ));
        self.references(rel, &module, &evidence, &text);
    }
}

#[path = "import_record.rs"]
mod import_record;

#[path = "import_target.rs"]
mod import_target;

#[path = "imports.rs"]
mod imports;

#[path = "package_closure.rs"]
mod package_closure;

#[cfg(test)]
#[path = "collect_tests.rs"]
pub(crate) mod tests;
