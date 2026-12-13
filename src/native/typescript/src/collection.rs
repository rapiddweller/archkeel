// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The state of one collection and the small helpers on it that every step shares: the evidence
//! that a step files, the gaps that it records and the test sources that a request removes.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use archkeel_facts::data::{
    GapEffect, RuntimeSite, RuntimeSiteKind, TrojanHorseForm, TrojanHorseSite,
};
use archkeel_facts::envelope::{Evidence, FileFact, Target};
use archkeel_facts::page_load::PageWrite;
use archkeel_facts::request::TypeScriptRequest;
use archkeel_facts::{GapFact, Record};

use crate::kept::Kept;
use crate::pytext::is_space;
use crate::references::Reference;
use crate::resolver::Resolver;
use crate::syntax::Parsers;
use crate::test_sources::is_test_source;
use archkeel_snapshot::Snapshot;

pub(crate) enum GapKind {
    Collection,
    Resolution,
    GlobalRead(Option<RuntimeSite>),
    ComputedImport(u32, Option<RuntimeSite>),
    RuntimeExport(Option<RuntimeSite>),
}

#[derive(Clone)]
pub(crate) struct Script {
    pub(crate) writes: Vec<PageWrite>,
    pub(crate) imports: Vec<Reference>,
}

pub(crate) struct Collection<'a> {
    pub(crate) request: &'a TypeScriptRequest,
    pub(crate) namespace: &'a str,
    pub(crate) roots: Vec<String>,
    pub(crate) snapshot: Snapshot,
    pub(crate) resolver: Resolver,
    pub(crate) parsers: Parsers,
    pub(crate) assembly: BTreeMap<String, crate::assembly::File>,
    pub(crate) assembly_page: Option<(String, Vec<u8>)>,
    pub(crate) assembly_complete: bool,
    /// A bundler is assumed to decide module loading, and the settings allow it.
    pub(crate) bundler: bool,
    /// Every file to read, in discovery order; a file added while walking is walked too.
    pub(crate) queue: Vec<String>,
    pub(crate) queued: HashSet<String>,
    pub(crate) excluded: BTreeSet<String>,
    pub(crate) gaps: BTreeMap<String, Record<GapFact>>,
    pub(crate) page_loads: Vec<archkeel_facts::page_load::PageLoad>,
    pub(crate) page_scripts: BTreeMap<(String, bool), Option<Script>>,
    /// What reaches an installed-package directory other than a `node_modules` search (AD-488).
    pub(crate) reach: BTreeSet<String>,
    pub(crate) evidence: BTreeMap<String, Evidence>,
    pub(crate) files: Vec<FileFact>,
    pub(crate) imports: Vec<crate::collected::ImportRecord>,
    pub(crate) targets: Vec<Target>,
    pub(crate) read: usize,
    pub(crate) kept: BTreeMap<String, Kept>,
    pub(crate) order: Vec<String>,
    pub(crate) sites: HashMap<String, crate::source::FileSite>,
    /// Each installed file that an import of the scan reaches, with the module and the evidence
    /// of that import (#1529).
    pub(crate) installed: Vec<(String, String, String)>,
}

impl Collection<'_> {
    pub(crate) fn standalone_effects(
        &mut self,
        rel: &str,
        module: &str,
        parsed: &crate::parse::Parsed,
    ) {
        for span in &parsed.global_writes {
            let evidence = self.cite(rel, span);
            let site = parsed.runtime_site(span, module);
            self.gap(
                "Global write in a scanned module",
                Some(&evidence),
                module,
                GapKind::RuntimeExport(site),
            );
        }
        for span in &parsed.dynamic_operations {
            let evidence = self.cite(rel, span);
            let site = parsed.runtime_site(span, module);
            self.gap(
                "Unbounded runtime operation in a scanned module",
                Some(&evidence),
                module,
                GapKind::RuntimeExport(site),
            );
        }
        for access in &parsed.global_accesses {
            let evidence = self.cite(rel, &access.span);
            self.gap(
                "global access not decided",
                Some(&evidence),
                module,
                match access.kind {
                    crate::outside_forms::AccessKind::Unresolved => GapKind::Resolution,
                    crate::outside_forms::AccessKind::Plain => GapKind::GlobalRead(None),
                    crate::outside_forms::AccessKind::BrowserMember => {
                        GapKind::GlobalRead(parsed.runtime_site(&access.span, module))
                    }
                },
            );
        }
    }

    pub(crate) fn mark_standalone(&mut self, path: &str) {
        let Some(real) = self.snapshot.real(path) else {
            return;
        };
        let names: Vec<_> = self
            .assembly
            .iter()
            .filter(|(_, file)| !file.standalone && real == file.real)
            .map(|(name, _)| name.clone())
            .collect();
        for name in names {
            let Some(file) = self.assembly.get_mut(&name) else {
                continue;
            };
            file.standalone = true;
            let bytes = file.bytes.clone();
            if !self.kept.contains_key(&name) {
                continue;
            }
            let parsed = crate::parse::parse_for(
                &mut self.parsers,
                &name,
                &bytes,
                self.resolver.options.reach(),
                archkeel_snapshot::work::depth_limit(),
                true,
            );
            if parsed.depth_limited {
                archkeel_snapshot::work::refuse_depth(&name);
                continue;
            }
            if let Ok(module) = archkeel_facts::identity::module_identity(self.namespace, &name) {
                self.standalone_effects(&name, &module, &parsed);
            }
        }
    }

    /// A 9.0.0 request removes test sources, by their path or by their real path.
    pub(crate) fn excluded_test(&mut self, rel: &str) -> bool {
        self.request.excludes_test_sources()
            && (is_test_source(rel)
                || self
                    .snapshot
                    .real(rel)
                    .is_some_and(|real| is_test_source(&real)))
    }

    /// `source_records.file_evidence`: line 1 shows the file; an empty first line cites line 0.
    pub(crate) fn file_evidence(&mut self, rel: &str, text: &str) -> String {
        let first = text
            .split('\n')
            .next()
            .unwrap_or("")
            .trim_end_matches(is_space);
        let (line, column) = if first.is_empty() { (0, 0) } else { (1, 0) };
        self.keep(Evidence::at(rel, line, line, column, first))
    }

    /// `collect._cite`: file one source location as evidence.
    pub(crate) fn cite(&mut self, rel: &str, span: &crate::source::Span) -> String {
        self.keep(Evidence::at(
            rel,
            span.line,
            span.end_line,
            span.column,
            &span.excerpt,
        ))
    }

    /// `collect._gap`: one UNKNOWN record; the same reason, evidence and module give one record.
    pub(crate) fn gap(
        &mut self,
        reason: &str,
        evidence: Option<&str>,
        module: &str,
        kind: GapKind,
    ) {
        let mut fact = match kind {
            GapKind::Collection => GapFact::collection(reason, module),
            GapKind::GlobalRead(_)
            | GapKind::Resolution
            | GapKind::ComputedImport(..)
            | GapKind::RuntimeExport(_) => GapFact::resolution(reason, module),
        };
        if let (
            GapKind::RuntimeExport(site) | GapKind::GlobalRead(site),
            GapFact::SourceResolutionGap(data),
        ) = (&kind, &mut fact)
        {
            let read = matches!(kind, GapKind::GlobalRead(_));
            data.effect = Some(if read {
                GapEffect::GlobalRead
            } else {
                GapEffect::EveryModule
            });
            data.runtime_hazard = site.is_some();
            data.window_inventory_incomplete = !read && site.is_none();
            data.runtime_site = site.clone();
            data.runtime_site_kind = site.as_ref().map(|_| RuntimeSiteKind::TypescriptRuntime);
        }
        if let (GapKind::ComputedImport(line, site), GapFact::SourceResolutionGap(data)) =
            (kind, &mut fact)
        {
            // An unknown module can run code that changes bindings elsewhere.
            data.effect = Some(GapEffect::EveryModule);
            data.window_inventory_incomplete = site.is_none();
            data.runtime_site_kind = site.as_ref().map(|_| RuntimeSiteKind::DynamicImport);
            data.runtime_site = site;
            data.trojan_horse = data.runtime_site.as_ref().map(|_| TrojanHorseSite {
                form: Some(TrojanHorseForm::Loader),
                site_name: None,
                line,
                line_only: true,
                scope: None,
                statement: None,
                binding: None,
                exposed_to: Vec::new(),
            });
        }
        let (id, record) = Record::unknown_gap(reason, evidence, module, fact);
        self.gaps.entry(id).or_insert(record);
    }

    /// File one piece of evidence and give its id.
    fn keep(&mut self, evidence: Evidence) -> String {
        let id = evidence.id.as_str().to_owned();
        self.evidence.insert(id.clone(), evidence);
        id
    }
}
