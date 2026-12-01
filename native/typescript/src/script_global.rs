// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The written name of a global, the gaps in its runtime binding, and the dependencies that a
//! `declare`, a vendored library or a namespace supplies.

use std::collections::BTreeSet;

use archkeel_facts::data::{BindingData, GapEffect, PlatformGlobalRead};
use archkeel_facts::envelope::Target;
use archkeel_facts::identity::{sha256_hex, stable_id, Part};
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName, PackageName};
use archkeel_facts::GapFact;

use crate::script_project::{Publisher, HOST_NAMES, LOADER_NAMES};
use crate::script_records::{binding, global_id, import_record, GapRecord, Use};
use crate::script_state::{leading_roots, Probe, Run};
use crate::script_types::ScriptAlias;
use crate::source::Span;
use crate::source_input::{is_window_name, FRAME_ROOTS};

/// Why a use has no native proof and the write that withholds it.
pub(crate) struct Withheld {
    pub(crate) reason: String,
    pub(crate) site: Option<(String, Span)>,
    pub(crate) observed_write: bool,
}

/// `Builtin` carries the written slot name. A separate window covers the value read from it.
pub(crate) fn global_target(identity: String, name: &str, reason: &str, slot: bool) -> Target {
    let import_id = FactId::new(identity);
    if slot {
        Target::Builtin {
            import_id,
            name: name.to_owned(),
        }
    } else {
        Target::Unresolved {
            import_id,
            specifier: name.to_owned(),
            reason: reason.to_owned(),
        }
    }
}

impl<'a, 'p> Run<'a, 'p> {
    pub(crate) fn withheld(&self, name: &str) -> Option<Withheld> {
        if let Some(cause) = Option::as_ref(&self.outside.incomplete) {
            return Some(Withheld {
                reason: format!("Script global {name} has no native proof: {cause}"),
                site: None,
                observed_write: false,
            });
        }
        if let Some((rel, span)) = crate::script_outside::Outside::withholds(&self.outside, name) {
            let named = crate::script_outside::Outside::named(&self.outside, name);
            let verb = if named { "is" } else { "can be" };
            let address = crate::script_outside::Outside::is_address(&self.outside, (rel, span));
            let reason = if address {
                format!("Script global {name} can be replaced by a code address in a data file")
            } else {
                format!("Script global {name} {verb} replaced by a file outside the scan roots")
            };
            return Some(Withheld {
                reason,
                site: Some((rel.clone(), span.clone())),
                observed_write: self.outside.observed_writer(name),
            });
        }
        None
    }

    /// The project has no competing publisher or declared vendor whose code can replace the name.
    fn global_stable(&self, name: &str, publishers: &[Publisher]) -> bool {
        self.stable_but_for_blockers(name, publishers) && !self.project.paths.blocks_all()
    }

    /// The name is stable but for a write of no known name (a direct form, or an amplifier form in
    /// a scan with a host entry).
    fn stable_but_for_blockers(&self, name: &str, publishers: &[Publisher]) -> bool {
        self.stable_in_sources(name, publishers)
            && crate::script_outside::Outside::withholds(&self.outside, name).is_none()
            && Option::is_none(&self.outside.incomplete)
    }

    fn stable_in_sources(&self, name: &str, publishers: &[Publisher]) -> bool {
        let paths = &self.project.paths;
        publishers.is_empty()
            && self.vendors.effects.is_empty()
            && !self.partial
            && !self.project.any_error
            && !paths.singles.contains_key(name)
    }

    /// Read the exact site and all observed writers for a platform rebinding window.
    pub(crate) fn platform_global(
        &self,
        rel: &str,
        probe: &Probe,
        path: &[String],
        publishers: &[Publisher<'a>],
    ) -> Option<Box<PlatformGlobalRead>> {
        let global = path.first()?;
        let roots = leading_roots(&probe.path);
        if !self.standard.contains(global)
            || self.project.bound_in_scripts.contains_key(global.as_str())
            || !self.stable_in_sources(global, publishers)
            || self.outside.incomplete.is_some()
            || self.outside.address.is_some()
            || probe.path.get(roots..)? != path
            || probe
                .path
                .iter()
                .take(roots)
                .any(|root| FRAME_ROOTS.contains(&root.as_str()))
        {
            return None;
        }
        let named_writers = self
            .outside
            .writers
            .get(&Some(global.clone()))
            .cloned()
            .unwrap_or_default();
        let writers: BTreeSet<_> = self
            .outside
            .writers
            .get(&None)
            .into_iter()
            .flatten()
            .chain(&named_writers)
            .cloned()
            .collect();
        if writers.is_empty() {
            return None;
        }
        let (statement, offset, scope) = probe.anchor?;
        let file = self.file(rel)?;
        let text = file
            .text
            .get(statement.start..statement.end)
            .filter(|text| !text.is_empty())?;
        let scope = scope.map(|at| crate::definitions::Scopes::qualified(&file.scopes, at));
        let content =
            serde_json::to_vec(&(scope, sha256_hex(text), offset, probe.kind.as_str(), path))
                .ok()?;
        Some(Box::new(PlatformGlobalRead {
            global: global.clone(),
            path: rel.to_owned(),
            anchor: sha256_hex(&content),
            writers,
            named_writers,
            source_blockers: self.source_blockers.clone(),
        }))
    }

    /// A standard global that only the named direct forms of the project keep from a proof: its
    /// gap is one of the gaps that the report states once under those forms (AD-540).
    pub(crate) fn behind_named_blockers(
        &mut self,
        (rel, probe): (&str, &Probe),
        name: &str,
        publishers: &[Publisher],
    ) -> bool {
        self.project.paths.blockers_named()
            && self.implicit_read(rel, probe, name)
            && self.stable_but_for_blockers(name, publishers)
    }

    /// A free identifier names a global slot even when a writer can replace its value.
    pub(crate) fn written_global_slot(&self, rel: &str, probe: &Probe, path: &[String]) -> bool {
        let Some(name) = path.first() else {
            return false;
        };
        probe.written_free
            && probe.path.as_slice() == path
            && self.implicit_read(rel, probe, name)
            && !self.partial
            && !self.project.any_error
            && !self.project.paths.blocks_all()
            && !self.project.bound_in_scripts.contains_key(name.as_str())
            && !self.outside.bindings.contains(name)
            && self.outside.incomplete.is_none()
            && self.outside.address.is_none()
            && self.vendors.effects.is_empty()
    }

    /// Keep a slot restriction beside a separate written dependency on a published value.
    pub(crate) fn record_global_slot(
        &mut self,
        probe: &Probe,
        path: &[String],
        module: &str,
        evidence: &str,
    ) {
        let Some(name) = path.first() else {
            return;
        };
        let mut record = import_record(&Use {
            module,
            kind: probe.kind,
            span: &probe.span,
            path,
            target_module: name,
            target_package: Some(name),
            symbol: None,
            known: false,
            evidence: vec![evidence.to_owned()],
            binding: None,
            facts: Vec::new(),
        });
        let use_id = global_id(module, probe.kind, &probe.span);
        record.id = FactId::new(stable_id("TSGLOBALSLOT", &[Part::Text(&use_id)]));
        self.sink.targets.push(Target::Builtin {
            import_id: record.id.clone(),
            name: name.to_owned(),
        });
        self.sink.imports.push(record);
    }

    /// The scan has no writer for this recognized read.
    pub(crate) fn unmodified_implicit(
        &self,
        rel: &str,
        probe: &Probe,
        name: &str,
        publishers: &[Publisher],
        written_slot: bool,
    ) -> bool {
        (written_slot || !probe.scope_ambiguous)
            && self.implicit_read(rel, probe, name)
            && self.global_stable(name, publishers)
            && !self.outside.bindings.contains(name)
    }

    /// A writer can change the outgoing effect of a read without changing its written name.
    pub(crate) fn implicit_window(
        &mut self,
        (rel, probe): (&str, &Probe),
        name: &str,
        (slot, publishers): (bool, &[Publisher]),
        module: &str,
        evidence: &str,
    ) -> Option<(String, GapRecord)> {
        let replaces = self.project.paths.singles.contains_key(name);
        if !slot || (!replaces && publishers.is_empty()) {
            return None;
        }
        let writer = match publishers {
            [(source, publication)] => Some((*source, &publication.span)),
            _ if replaces => self.writes.sole(name),
            _ => None,
        };
        let reason = format!("Script global {name} can be replaced by a scanned write");
        let mut fact = GapFact::resolution(&reason, module);
        if let GapFact::SourceResolutionGap(data) = &mut fact {
            data.runtime_hazard = true;
            data.effect = Some(GapEffect::Edges {
                sources: vec![ModuleName::new(module)],
            });
            data.file = Some(rel.to_owned());
            data.line = Some(probe.span.line);
        }
        let (id, mut record) = GapRecord::unknown_gap(&reason, Some(evidence), module, fact);
        if let Some((source, span)) = writer {
            record
                .evidence_ids
                .push(EvidenceId::new(self.sink.cite(source, span)));
        }
        Some((id, record))
    }

    /// One window for each scanned write of the global, at the write. The readers are evidence.
    pub(crate) fn scanned_writer_windows(
        &mut self,
        name: &str,
        module: &str,
        reader: &str,
    ) -> Vec<(String, GapRecord)> {
        let mut sites: Vec<(String, Span)> = self
            .source_set
            .iter()
            .filter(|(_, written, _)| *written == Some(name))
            .map(|(rel, _, span)| ((*rel).to_owned(), (*span).clone()))
            .collect();
        sites.sort_by(|a, b| (&a.0, a.1.line).cmp(&(&b.0, b.1.line)));
        let mut found = Vec::new();
        for (rel, span) in sites {
            let line = span.line.to_string();
            let id = stable_id(
                "UNKNOWN_GLOBAL_WRITE",
                &[Part::Text(&rel), Part::Text(&line), Part::Text(name)],
            );
            let reason = format!("Script global {name} can be replaced by a scanned write");
            let mut fact = GapFact::resolution(&reason, module);
            if let GapFact::SourceResolutionGap(data) = &mut fact {
                data.runtime_hazard = true;
                data.effect = Some(GapEffect::EveryModule);
                data.file = Some(rel.clone());
                data.line = Some(span.line);
            }
            let cited = self.sink.cite(&rel, &span);
            let mut record =
                GapRecord::unknown(FactId::new(id.clone()), &reason, Some(&cited), module, fact);
            record.evidence_ids.push(EvidenceId::new(reader));
            found.push((id, record));
        }
        found
    }

    /// `_script_declared_global`: the first `declare` of the name in the project, when nothing else
    /// binds or writes it.
    fn declared_global(&self, name: &str, publishers: &[Publisher]) -> Option<(&'a str, &'a Span)> {
        let declared = self.project.declared.get(name)?;
        let (rel, _) = self.project.files.get(declared.file)?;
        let free = !declared.bound_elsewhere && self.global_stable(name, publishers);
        free.then_some((*rel, declared.span))
    }

    /// Recognize implicit reads for diagnostics, including the direct forms that can replace them.
    fn implicit_read(&self, rel: &str, probe: &Probe, name: &str) -> bool {
        if self.standard.contains(name) && !self.project.bound_in_scripts.contains_key(name) {
            return true;
        }
        let file = self.file(rel);
        let at = (probe.span.line, probe.span.column);
        let read = file.is_some_and(|file| file.script.script.contained_reads.contains(&at));
        read && !is_window_name(name)
            && !HOST_NAMES.contains(&name)
            && !LOADER_NAMES.contains(&name)
            && !self.project.bound_anywhere.contains_key(name)
    }

    /// The written vendor dependency survives only if no other site can provide its name.
    fn vendor_package(&self, name: &str, publishers: &[Publisher]) -> Option<String> {
        let packages = self
            .vendors
            .packages
            .get(name)
            .map_or(&[][..], Vec::as_slice);
        let host = || HOST_NAMES.iter().copied();
        let writes = &self.vendors.writes;
        let collides = writes.contains(name) || host().any(|n| writes.contains(n));
        let paths = &self.project.paths;
        let bound = self.project.bound_anywhere.contains_key(name)
            || host().any(|n| self.project.bound_anywhere.contains_key(n));
        let written = paths.blocks_all()
            || paths.singles.contains_key(name)
            || host().any(|n| paths.singles.contains_key(n))
            || paths.loader_first;
        let blocked = !publishers.is_empty()
            || crate::script_outside::Outside::withholds(&self.outside, name).is_some()
            || packages.len() != 1
            || self.vendors.unbounded
            || collides
            || self.project.any_error
            || bound
            || written;
        if blocked {
            return None;
        }
        packages.first().cloned()
    }

    /// `_script_external_dependency`.
    pub(crate) fn external_dependency(
        &mut self,
        rel: &str,
        probe: &Probe,
        path: &[String],
        alias: Option<&ScriptAlias>,
        publishers: &[Publisher<'a>],
    ) -> bool {
        let module = self.module(rel);
        let identity = global_id(&module, probe.kind, &probe.span);
        let first = path.first().map_or("", String::as_str);
        let mut facts: Vec<String> = Vec::new();
        let package;
        if let Some((declared_rel, span)) = self.declared_global(first, publishers) {
            self.sink.targets.push(Target::Builtin {
                import_id: FactId::new(identity),
                name: first.to_owned(),
            });
            package = first.to_owned();
            // The declaration sits in another file, so it is a fact, not evidence of this record.
            facts.push(self.declaration_fact(declared_rel, span, first));
        } else if let Some(vendor) = self.vendor_package(first, publishers) {
            self.sink.targets.push(Target::External {
                import_id: FactId::new(identity),
                package: PackageName::new(vendor.clone()),
            });
            package = vendor;
        } else {
            return false;
        }
        let evidence = vec![self.sink.cite(rel, &probe.span)];
        let record = Use {
            module: &module,
            kind: probe.kind,
            span: &probe.span,
            path,
            target_module: &package,
            target_package: Some(&package),
            symbol: None,
            known: false,
            evidence,
            binding: alias.map(|alias| alias.name.as_str()),
            facts: self.fact_ids_with(&module, probe, facts),
        };
        self.sink.imports.push(import_record(&record));
        true
    }

    /// The facts that already prove a site, and `more`.
    fn fact_ids_with(&self, module: &str, probe: &Probe, more: Vec<String>) -> Vec<String> {
        let mut all = self.sink.facts.fact_ids(module, &probe.key());
        all.extend(more);
        all
    }

    /// `_script_declaration_fact`.
    fn declaration_fact(&mut self, rel: &str, span: &Span, name: &str) -> String {
        let module = self.module(rel);
        let parts = [
            Part::Text(&module),
            Part::Number(span.line),
            Part::Number(span.column),
            Part::Text(name),
        ];
        let identity = stable_id("SCRIPTDECLARATION", &parts);
        let evidence = vec![self.sink.cite(rel, span)];
        let data = BindingData {
            binding: Some(name.to_owned()),
            script_global: Some(name.to_owned()),
            ..BindingData::in_module(&module)
        };
        let title = format!("{module} declares script global {name}");
        self.sink
            .facts
            .publish(binding(identity.clone(), title, &module, evidence, data));
        identity
    }

    /// `_script_namespace_dependency`: a use of a namespace that one file declares.
    pub(crate) fn namespace_dependency(
        &mut self,
        rel: &str,
        probe: &Probe,
        path: &[String],
        alias: Option<&ScriptAlias>,
        publishers: &[Publisher<'a>],
    ) -> bool {
        let first = path.first().map_or("", String::as_str);
        let found = self
            .project
            .namespaces
            .get(first)
            .map_or(&[][..], Vec::as_slice);
        let [(source_at, namespace)] = found else {
            return false;
        };
        let paths = &self.project.paths;
        let blocked = self.project.any_error
            || paths.blocks_all()
            || self.project.bound_or_written_elsewhere(first, *source_at);
        if !publishers.is_empty() || blocked {
            return false;
        }
        let Some((source_rel, _)) = self.project.files.get(*source_at).copied() else {
            return false;
        };
        let module = self.module(rel);
        let target = self.module(source_rel);
        let identity = global_id(&module, probe.kind, &probe.span);
        let parts = [
            Part::Text(&target),
            Part::Text(&namespace.name),
            Part::Number(namespace.span.line),
        ];
        let proof = stable_id("SCRIPT_NAMESPACE_SOURCE", &parts);
        let evidence = vec![
            self.sink.cite(source_rel, &namespace.span),
            self.sink.cite(source_rel, &namespace.initialization),
        ];
        let data = BindingData {
            binding: Some(namespace.name.clone()),
            script_namespace: Some(namespace.name.clone()),
            ..BindingData::in_module(&target)
        };
        let record = binding(
            proof.clone(),
            "Script namespace source binding".to_owned(),
            &target,
            evidence,
            data,
        );
        self.sink.facts.publish(record);
        self.sink
            .facts
            .module(&module)
            .fact_ids
            .insert(probe.key(), vec![proof]);
        self.sink.targets.push(Target::Local {
            import_id: FactId::new(identity),
            module: ModuleName::new(target.clone()),
            file: source_rel.to_owned(),
            runtime_file: None,
            declaration_file: None,
        });
        if let Some(member) = path.get(1) {
            let reason =
                format!("Script namespace member {first}.{member} is not statically published");
            let cited = self.sink.cite(rel, &probe.span);
            self.sink.gap(&reason, &[cited], &module);
        }
        let evidence = vec![self.sink.cite(rel, &probe.span)];
        let single = path.len() == 1;
        let record = Use {
            module: &module,
            kind: probe.kind,
            span: &probe.span,
            path,
            target_module: &target,
            target_package: None,
            symbol: path.get(usize::from(!single)).map(String::as_str),
            known: single,
            evidence,
            binding: alias.map(|alias| alias.name.as_str()),
            facts: self.sink.facts.fact_ids(&module, &probe.key()),
        };
        self.sink.imports.push(import_record(&record));
        true
    }
}
