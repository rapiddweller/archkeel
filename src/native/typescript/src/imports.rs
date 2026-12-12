// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! One import record for each reference, with its target (`collect._references` and below).
//!
//! A reference that cannot be proven is an UNKNOWN gap, never a PASS: a computed specifier, a
//! setting that is not observed, a target that no rule covers.

use crate::http_get::{Observed, Site};
use archkeel_facts::data::RuntimeSite;
use archkeel_facts::envelope::Target;
use archkeel_facts::ids::EvidenceId;

use crate::collection::{Collection, GapKind};
use crate::installed::in_node_modules;
use crate::kept::Kept;
use crate::manifest::Lookup;
use crate::options::ModuleKind;
use crate::parse::{parse_for, Parsed};
use crate::references::{Form, Reference};
use crate::resolve::format_of;
use crate::source_input::{classify_file, classify_specifier, ModuleFormat, SourceKind};

fn runtime_gap(reference: &Reference, shadowed: bool, site: Option<RuntimeSite>) -> GapKind {
    match (reference.form, u32::try_from(reference.span.line), shadowed) {
        (Form::DynamicImport | Form::Require, Ok(line), false) => {
            GapKind::ComputedImport(line, site)
        }
        _ => GapKind::Resolution,
    }
}

impl Collection<'_> {
    /// Parse a file, report what it cannot prove, and record each of its references.
    pub(super) fn references(&mut self, rel: &str, module: &str, file_evidence: &str, text: &str) {
        let mut reach = self.resolver.options.reach();
        reach.own_package = self.resolver.own_package(&mut self.snapshot, rel);
        let real = self.snapshot.real(rel);
        let assembly = self.assembly.get(rel).or_else(|| {
            real.as_ref()
                .and_then(|real| self.assembly.values().find(|file| &file.real == real))
        });
        let mut parsed = parse_for(
            &mut self.parsers,
            rel,
            text.as_bytes(),
            reach,
            archkeel_snapshot::work::depth_limit(),
            assembly.map_or(
                self.request.resolver.assembly.is_none() || self.assembly_complete,
                |file| file.standalone,
            ),
            self.code_index.then(|| self.test_sources.contains(rel)),
        );
        if parsed.depth_limited {
            archkeel_snapshot::work::refuse_depth(rel);
            return;
        }
        if let Some(line) = parsed.first_error {
            let reason = format!("Syntax error in {rel}: unparseable construct at line {line}");
            self.gap(&reason, Some(file_evidence), module, GapKind::Collection);
        }
        for concern in &parsed.concerns {
            let evidence = self.cite(rel, &concern.span);
            self.gap(
                &concern.reason,
                Some(&evidence),
                module,
                GapKind::Collection,
            );
        }
        self.assembly_effects(rel, module);
        self.standalone_effects(rel, module, &parsed);
        for span in &parsed.syntax.exports.runtime_exports {
            let evidence = self.cite(rel, span);
            let site = parsed.runtime_site(span, module);
            self.gap(
                "Runtime export value is not bounded",
                Some(&evidence),
                module,
                GapKind::RuntimeExport(site),
            );
        }
        let format = format_of(&mut self.resolver, &mut self.snapshot, rel);
        let explicit = self.resolver.options.module;
        let suffix = classify_file(rel);
        self.order.push(rel.to_owned());
        self.kept
            .insert(rel.to_owned(), Kept::from_parsed(&mut parsed));
        let cjs = suffix.and_then(|suffix| suffix.format_hint()) == Some(ModuleFormat::Cjs)
            || explicit == Some(ModuleKind::CommonJs)
            || (format == Lookup::Hit(ModuleFormat::Cjs)
                && matches!(explicit, Some(ModuleKind::NodeNext | ModuleKind::Node16)));
        let mut handled = 0usize;
        for reference in &parsed.references {
            let evidence = self.cite(rel, &reference.span);
            let site = || parsed.runtime_site(&reference.span, module);
            if reference.form == Form::Require && (!cjs || parsed.shadows_require) {
                let reason = "Unproven or shadowed require call";
                let kind = runtime_gap(reference, parsed.shadows_require, site());
                self.gap(reason, Some(&evidence), module, kind);
            } else if reference.specifier.is_none() {
                let reason = format!("Computed {} cannot be resolved", reference.form.as_str());
                self.gap(
                    &reason,
                    Some(&evidence),
                    module,
                    runtime_gap(reference, false, site()),
                );
            } else {
                self.import(rel, module, reference, &evidence, &format);
            }
            handled += 1;
        }
        self.check_extracted(&parsed, handled, (rel, module, file_evidence));
        self.type_directives(&parsed, (rel, module), &format);
        record_http_gets(self, rel, module, parsed.http_gets);
    }

    fn assembly_effects(&mut self, rel: &str, module: &str) {
        let Some(assembly) = self.assembly.get(rel).cloned() else {
            return;
        };
        for (span, site) in assembly.writes {
            let evidence = self.cite(rel, &span);
            let site = site.map(|mut site| {
                site.caller = module.to_owned();
                site
            });
            self.gap(
                "Global write in a scanned module",
                Some(&evidence),
                module,
                GapKind::RuntimeExport(site),
            );
        }
        for (span, site) in assembly.dynamic {
            let evidence = self.cite(rel, &span);
            let site = site.map(|mut site| {
                site.caller = module.to_owned();
                site
            });
            self.gap(
                "Unbounded runtime operation in a scanned module",
                Some(&evidence),
                module,
                GapKind::RuntimeExport(site),
            );
        }
        for span in assembly.unresolved {
            let evidence = self.cite(rel, &span);
            self.gap(
                "global access not decided",
                Some(&evidence),
                module,
                GapKind::RuntimeExport(None),
            );
        }
    }

    /// A leading `/// <reference types="name" />` that the compiler honors (#686). The compiler
    /// reads the type package: first `@types/<name>`, then the package `name`. It is a type-only edge
    /// to the first one that the resolver proves in `node_modules`. Any other result is the gap
    /// "Unresolved triple-slash types reference": no package installed, a name that reaches a
    /// project file, a builtin, a `resolution-mode`, an unknown module format or a blocked option.
    /// (A directive after the first statement is not honored and never reaches here.)
    fn type_directives(
        &mut self,
        parsed: &Parsed,
        file: (&str, &str),
        format: &Lookup<ModuleFormat>,
    ) {
        let (rel, module) = file;
        for reference in &parsed.directives {
            if self.types_edge(rel, module, reference, format) {
                continue;
            }
            let name = reference.specifier.as_deref().unwrap_or("");
            let evidence = self.cite(rel, &reference.span);
            let reason = format!("Unresolved triple-slash types reference: {name}");
            self.gap(&reason, Some(&evidence), module, GapKind::Resolution);
        }
    }

    /// Record the edge of a `types` directive when the resolver proves a package; else `false`.
    fn types_edge(
        &mut self,
        rel: &str,
        module: &str,
        reference: &Reference,
        format: &Lookup<ModuleFormat>,
    ) -> bool {
        let name = reference.specifier.as_deref().unwrap_or("");
        let mode = match format {
            Lookup::Hit(format) => Some(*format),
            Lookup::Missing => None,
            Lookup::Unknown(_) => return false,
        };
        let rooted = self.resolver.options.type_roots_set;
        if name.is_empty() || rooted || reference.mode_override || self.resolver.blocked.is_some() {
            return false;
        }
        let mangled = name
            .strip_prefix('@')
            .map_or_else(|| name.to_owned(), |scoped| scoped.replacen('/', "__", 1));
        for specifier in [format!("@types/{mangled}"), name.to_owned()] {
            let class = classify_specifier(&specifier);
            if !class.npm_package() || class.builtin() {
                continue;
            }
            let found = self.resolver.resolve_classified(
                &mut self.snapshot,
                (&specifier, &class),
                rel,
                mode,
                false,
            );
            let found = match found {
                Lookup::Hit(found) => found,
                Lookup::Missing => continue,
                // A candidate that the resolver cannot decide may be the one that the compiler
                // picks: never fall through to the next one.
                Lookup::Unknown(_) => return false,
            };
            let declaration = classify_file(&found.path).and_then(|suffix| suffix.source_kind())
                == Some(SourceKind::Declaration);
            if !(found.external && in_node_modules(&found.path) && declaration) {
                return false;
            }
            let evidence = self.cite(rel, &reference.span);
            let edge = Reference {
                specifier: Some(specifier),
                ..reference.clone()
            };
            self.import(rel, module, &edge, &evidence, format);
            return true;
        }
        false
    }

    /// The invariant of the extraction: each import-bearing node of the tree has a record or a gap.
    /// A node in a repaired part of the file has the gap of the syntax error. Any other node that
    /// has neither is a gap of its own, so a node that the extraction lost can never read as a
    /// complete scan.
    fn check_extracted(&mut self, parsed: &Parsed, handled: usize, file: (&str, &str, &str)) {
        let (rel, module, evidence) = file;
        let lost = parsed.places.saturating_sub(handled);
        if lost > 0 && parsed.first_error.is_none() {
            let reason = format!(
                "unextracted: {lost} import-bearing node(s) of {rel} have no record and no gap"
            );
            self.gap(&reason, Some(evidence), module, GapKind::Collection);
        }
    }
}

fn record_http_gets(collection: &mut Collection<'_>, rel: &str, module: &str, sites: Vec<Site>) {
    for site in sites {
        let import = EvidenceId::new(collection.cite(rel, &site.import));
        let Some(record) = collection
            .imports
            .iter()
            .rev()
            .find(|row| row.evidence_ids.first() == Some(&import))
        else {
            continue;
        };
        if !collection.targets.iter().rev().any(|target| {
            matches!(target, Target::Builtin { import_id, name }
                if import_id == &record.id && name == &site.builtin)
        }) {
            continue;
        }
        let call = EvidenceId::new(collection.cite(rel, &site.call));
        collection.http_gets.push(Observed {
            module: module.to_owned(),
            caller: site.caller,
            call,
            import,
            url: site.url,
        });
    }
}
