// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! One use of a global: what publishes it, the record of the use and the facts that prove it
//! (`collect._script_dependency`, `_script_source_target`, `_script_alias_evidence`,
//! `_script_publication_evidence`).

use std::collections::{BTreeMap, HashMap};

use archkeel_facts::data::{
    BindingData, GapEffect, PlatformGlobalRead, TrojanHorseForm, TrojanHorseSite,
};
use archkeel_facts::envelope::Target;
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName};
use archkeel_facts::GapFact;

use crate::script_global::global_target;
use crate::script_project::{source_origin, stable_publication, Publisher};
use crate::script_records::{binding, global_id, import_record, GapRecord, Use};
use crate::script_state::{Probe, Run};
use crate::script_types::{key_form, ScriptAlias, ScriptGlobal};
use crate::source::Span;

/// ` has no unique unconditional publication` (`GapTitle.UNPUBLISHED_GLOBAL`).
const UNPUBLISHED: &str = " has no unique unconditional publication";

/// The aliases of a use: the alias that the use calls, and the alias that it reads or initializes.
pub(crate) type Aliases<'x> = (Option<&'x ScriptAlias>, Option<&'x ScriptAlias>);

impl<'a, 'p> Run<'a, 'p> {
    /// `_script_dependency`.
    pub(crate) fn dependency(
        &mut self,
        rel: &str,
        probe: &Probe,
        path: &[String],
        aliases: Aliases,
        publishers: &[Publisher<'a>],
    ) {
        let (alias_call, alias) = aliases;
        let module = self.module(rel);
        let evidence = self.sink.cite(rel, &probe.span);
        let first = path.first().map_or("", String::as_str);
        let stable = stable_publication(first, publishers, &self.writes);
        // A use that reads a patched member has no native proof (#1674).
        let patched = self.patched_use(rel, probe, path);
        if patched.is_none() && self.external_dependency(rel, probe, path, alias_call, publishers) {
            return;
        }
        if patched.is_none() && self.namespace_dependency(rel, probe, path, alias_call, publishers)
        {
            return;
        }
        let declared = stable_publication(first, publishers, &self.source_writes);
        let target_rel = publishers.first().map_or("", |(rel, _)| *rel);
        let publication = publishers.first().map(|(_, publication)| *publication);
        let target_module = if target_rel.is_empty() {
            first.to_owned()
        } else {
            self.module(target_rel)
        };
        let member = match path {
            [_, member] => Some(member.as_str()),
            _ => None,
        };
        let members = self.source_members(declared, publication, target_rel, member);
        let declared_member = members.len() == 1 && path.len() == 2;
        let initializer = alias.filter(|item| alias_call.is_none() && item.factory);
        if initializer.is_some() && declared_member {
            let reason = "Factory call effects and returned members are not statically bounded";
            let mut fact = GapFact::resolution(reason, &module);
            if let GapFact::SourceResolutionGap(data) = &mut fact {
                data.runtime_hazard = true;
            }
            self.sink.gaps.push(GapRecord::unknown_gap(
                reason,
                Some(&evidence),
                &module,
                fact,
            ));
        } else if initializer.is_some_and(|item| !item.complete) {
            self.sink.gap(
                "Factory result uses are not statically bounded",
                std::slice::from_ref(&evidence),
                &module,
            );
        }
        let known = declared_member && !alias_call.is_some_and(|item| item.factory);
        let entry = members.first().map(|(local, _)| local.as_str());
        let evidence_ids = match alias {
            Some(alias) => {
                self.alias_evidence(rel, probe, alias, target_rel, publication, declared)
            }
            None => vec![evidence],
        };
        let resolved = known
            && stable
            && !probe.scope_ambiguous
            && publication.zip(entry).is_some_and(|(publication, entry)| {
                publication
                    .members
                    .iter()
                    .any(|(_, local, _)| local == entry)
            });
        if let (true, Some(entry)) = (resolved, entry) {
            let target = format!("{target_module}.{entry}");
            self.sink
                .facts
                .module(&module)
                .resolution
                .insert(probe.key(), vec![target]);
        }
        let target_module =
            self.source_target(rel, probe, (path, patched), publishers, declared_member);
        let symbol = if known { entry } else { member };
        let record = Use {
            module: &module,
            kind: probe.kind,
            span: &probe.span,
            path,
            target_module: &target_module,
            target_package: None,
            symbol,
            known,
            evidence: evidence_ids,
            binding: alias_call.map(|alias| alias.name.as_str()),
            facts: self.sink.facts.fact_ids(&module, &probe.key()),
        };
        self.sink.imports.push(import_record(&record));
    }

    /// The members of the publication that the file declares as source: one `(local, span)` for
    /// each member of the name that the file does not rebind.
    fn source_members(
        &self,
        declared: bool,
        publication: Option<&'a ScriptGlobal>,
        target_rel: &str,
        member: Option<&str>,
    ) -> Vec<LocalMember<'a>> {
        let (true, Some(publication), Some(member)) = (declared, publication, member) else {
            return Vec::new();
        };
        let rebound = self.file(target_rel).map(|file| &file.rebound);
        publication
            .source_members
            .iter()
            .filter(|(published, local, _)| {
                published == member && !rebound.is_some_and(|names| names.contains(local))
            })
            .map(|(_, local, span)| (local.clone(), span))
            .collect()
    }

    /// Add facts to the proofs of a site, once each (`dict.fromkeys`).
    fn add_fact_ids(&mut self, module: &str, probe: &Probe, ids: Vec<String>) {
        let key = probe.key();
        let mut all = self.sink.facts.fact_ids(module, &key);
        for id in ids {
            if !all.contains(&id) {
                all.push(id);
            }
        }
        self.sink.facts.module(module).fact_ids.insert(key, all);
    }

    fn source_target(
        &mut self,
        rel: &str,
        probe: &Probe,
        (path, patched): (&[String], Option<Withheld>),
        publishers: &[Publisher<'a>],
        known: bool,
    ) -> String {
        let module = self.module(rel);
        let identity = global_id(&module, probe.kind, &probe.span);
        let evidence = self.sink.cite(rel, &probe.span);
        let first = path.first().map_or("", String::as_str);
        let slot = self.written_global_slot(rel, probe, path);
        let origin = source_origin(first, publishers, &self.source_writes);
        let written = !origin
            && !probe.scope_ambiguous
            && patched.is_none()
            && self.written_dependency(first, publishers);
        if let (true, Some((target_rel, publication))) = (origin || written, publishers.first()) {
            if slot {
                self.record_global_slot(probe, path, &module, &evidence);
                let window = self.implicit_window(
                    (rel, probe),
                    first,
                    (slot, publishers),
                    &module,
                    &evidence,
                );
                self.sink.gaps.extend(window);
            }
            if written {
                let reason = format!("Script global {first}{UNPUBLISHED}");
                self.sink
                    .gap(&reason, std::slice::from_ref(&evidence), &module);
            }
            let target = self.module(target_rel);
            let proof = self.publication_evidence(target_rel, publication);
            self.add_fact_ids(&module, probe, vec![proof]);
            self.sink.targets.push(Target::Local {
                import_id: FactId::new(identity),
                module: ModuleName::new(target.clone()),
                file: (*target_rel).to_owned(),
                runtime_file: None,
                declaration_file: None,
            });
            if let (Some(member), false) = (path.get(1), known || written) {
                let reason =
                    format!("Script global member {first}.{member} is not statically published");
                self.sink.gap(&reason, &[evidence], &module);
            }
            return target;
        }
        let platform = patched
            .is_none()
            .then(|| Run::platform_global(self, rel, probe, path, publishers))
            .flatten();
        if let Some(found) = patched.or_else(|| self.withheld(first)) {
            let target = global_target(identity, first, &found.reason, slot);
            self.withheld_target(&module, target, evidence, (found, platform));
            return first.to_owned();
        }
        let reason = format!("Script global {first}{UNPUBLISHED}");
        let quiet = self.unmodified_implicit(rel, probe, first, publishers, slot);
        let target = global_target(identity, first, &reason, slot || quiet);
        self.sink.targets.push(target);
        if Self::behind_named_blockers(self, (rel, probe), first, publishers) {
            self.sink.blocked.push((first.to_owned(), evidence));
        } else if let Some(window) =
            self.implicit_window((rel, probe), first, (slot, publishers), &module, &evidence)
        {
            self.sink.gaps.push(window);
        } else if !quiet {
            self.sink
                .unpublished
                .entry(reason)
                .or_default()
                .insert(evidence);
        }
        first.to_owned()
    }

    /// One gap for each direct form that keeps the free standard names from a proof, in place of
    /// one gap for each use (AD-540). The reason is the same for the same form and module, so a
    /// baseline accepts it by its key. The first gap cites each blocked use, so that no unresolved
    /// import stays without a gap; its `message` counts them.
    pub(crate) fn state_blockers(&mut self) {
        let blocked = std::mem::take(&mut self.sink.blocked);
        let names: std::collections::BTreeSet<&str> =
            blocked.iter().map(|(name, _)| name.as_str()).collect();
        let detail = format!(
            "{} uses of {} free standard names depend on it",
            blocked.len(),
            names.len()
        );
        let project = self.project;
        for (at, (file, span, form)) in project.paths.named_blockers().iter().enumerate() {
            if blocked.is_empty() {
                break;
            }
            let Some((rel, _)) = project.files.get(*file).copied() else {
                continue;
            };
            let module = self.module(rel);
            let reason = format!(
                "A form that can write any global keeps every free standard name from a proof: {form}"
            );
            let node = self.sink.cite(rel, span);
            let mut fact = GapFact::resolution(&reason, &module);
            if let GapFact::SourceResolutionGap(data) = &mut fact {
                data.runtime_hazard = true;
                data.message = Some(blocker_message(&detail, form));
                // AD-564: the form can write any global, so no module proves that a free name
                // is the standard one: the code of every module is unknown, its files are not.
                data.effect = Some(GapEffect::EveryModule);
                data.trojan_horse = key_trojan_horse(form, span.line);
            }
            let (id, mut record) = GapRecord::unknown_gap(&reason, Some(&node), &module, fact);
            if at == 0 {
                let uses = blocked
                    .iter()
                    .map(|(_, evidence)| EvidenceId::new(evidence));
                record.evidence_ids.extend(uses);
            }
            self.sink.gaps.push((id, record));
        }
    }

    /// `_script_alias_evidence`: the evidence and the facts that an alias gives a use.
    pub(crate) fn alias_evidence(
        &mut self,
        rel: &str,
        probe: &Probe,
        alias: &ScriptAlias,
        target_rel: &str,
        publication: Option<&ScriptGlobal>,
        stable: bool,
    ) -> Vec<String> {
        let module = self.module(rel);
        let evidence = vec![
            self.sink.cite(rel, &probe.span),
            self.sink.cite(rel, &alias.span),
        ];
        let parts = [
            Part::Text(&module),
            Part::Number(alias.span.line),
            Part::Number(alias.span.column),
            Part::Text(&alias.name),
        ];
        let mut proofs = vec![stable_id("SCRIPTALIAS", &parts)];
        if let (true, Some(publication)) = (stable, publication) {
            proofs.push(self.publication_evidence(target_rel, publication));
        }
        let entry = self.sink.facts.module(&module);
        entry.evidence.insert(probe.key(), evidence.clone());
        entry.fact_ids.insert(probe.key(), proofs);
        evidence
    }

    /// `_script_publication_evidence`: the binding that says a file publishes a global.
    fn publication_evidence(&mut self, rel: &str, publication: &ScriptGlobal) -> String {
        let module = self.module(rel);
        let parts = [
            Part::Text(&module),
            Part::Number(publication.span.line),
            Part::Number(publication.span.column),
            Part::Text(&publication.name),
        ];
        let identity = stable_id("SCRIPTPUBLICATION", &parts);
        let mut evidence = vec![self.sink.cite(rel, &publication.span)];
        for (_, _, span) in &publication.source_members {
            let member = self.sink.cite(rel, span);
            if !evidence.contains(&member) {
                evidence.push(member);
            }
        }
        let data = BindingData {
            binding: Some(publication.name.clone()),
            script_global: Some(publication.name.clone()),
            ..BindingData::in_module(&module)
        };
        let title = format!("{module} publishes script global {}", publication.name);
        let record = binding(identity.clone(), title, &module, evidence, data);
        self.sink.facts.publish(record);
        identity
    }
}

impl<'a, 'p> Run<'a, 'p> {
    /// Why the native proof of `name` is withheld, and the write that withholds it: a file of
    /// the repository outside the scan roots that replaces the global (#1546), or a member patch of
    /// the global in a scanned file (#1674).
    fn withheld(&self, name: &str) -> Option<Withheld> {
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

    /// A member patch that a use can read (#1674): a patch of the member that the use names, a
    /// patch whose key is no literal, or any patch for a use of the global as a whole. The written
    /// member itself is no read of the patched value.
    fn patched_use(&self, rel: &str, probe: &Probe, path: &[String]) -> Option<Withheld> {
        let first = path.first()?;
        // The use reads at or below the written path, or it holds an object above it.
        let used = path.get(1..).unwrap_or_default();
        let touches = |written: &[String]| written.starts_with(used) || used.starts_with(written);
        let scanned: Vec<_> = HashMap::get(&self.project.paths.patched, first.as_str())
            .into_iter()
            .flatten()
            .filter_map(|(at, patch)| Some((self.project.files.get(*at)?.0, *patch)))
            .collect();
        // A name of a written target is the write, no read of the patched value.
        let place = (probe.span.line, probe.span.column);
        let written = scanned
            .iter()
            .any(|(patch_rel, patch)| *patch_rel == rel && patch.target.contains(&place));
        for (patch_rel, patch) in scanned.iter().filter(|_| !written) {
            if touches(&patch.path) {
                let reason = format!("Script global {first} is patched by a member write");
                return Some(Withheld {
                    reason,
                    site: Some(((*patch_rel).to_owned(), patch.span.clone())),
                    observed_write: true,
                });
            }
        }
        let outside = BTreeMap::get(&self.outside.patches, first.as_str());
        for (member, site) in outside.into_iter().flatten() {
            if touches(member) {
                let reason =
                    format!("Script global {first} is patched by a file outside the scan roots");
                return Some(Withheld {
                    reason,
                    site: Some(site.clone()),
                    observed_write: true,
                });
            }
        }
        None
    }

    /// Keep a written target when known, and cite the write that leaves its runtime value open.
    fn withheld_target(
        &mut self,
        module: &str,
        target: Target,
        evidence: String,
        (found, platform): (Withheld, Option<Box<PlatformGlobalRead>>),
    ) {
        let written = matches!(&target, Target::Builtin { .. });
        self.sink.targets.push(target);
        let mut fact = GapFact::resolution(&found.reason, module);
        let runtime = found.observed_write && self.outside.incomplete.is_none();
        if let GapFact::SourceResolutionGap(data) = &mut fact {
            data.runtime_hazard = runtime;
            data.platform_global = platform;
            data.effect = (runtime && written).then(|| GapEffect::Edges {
                sources: vec![ModuleName::new(module)],
            });
        }
        let (id, mut record) = GapRecord::unknown_gap(&found.reason, Some(&evidence), module, fact);
        if let Some((rel, span)) = found.site {
            let write = self.sink.cite(&rel, &span);
            Vec::push(&mut record.evidence_ids, EvidenceId::new(&write));
            if let (true, GapFact::SourceResolutionGap(data)) = (runtime, &mut record.data) {
                data.file = Some(rel);
                data.line = Some(span.line);
            }
        }
        Vec::push(&mut self.sink.gaps, (id, record));
    }
}

/// Why a use has no native proof, and the write that withholds it, if the write is citable.
struct Withheld {
    reason: String,
    site: Option<(String, Span)>,
    observed_write: bool,
}

/// A member that the file declares: its local name and where.
pub(crate) type LocalMember<'a> = (String, &'a crate::source::Span);

/// What the user can do about the gap of a run-time key (#1504). The scan proves a number key and
/// a literal key, and a contract cannot declare the reach of such a key while its gap blocks the
/// free standard names (AD-664).
const KEY_REMEDY: &str =
    "to remove this gap, use a number key or a literal key at this line, or accept the gap in a \
     baseline";

/// The message of a blocker gap: the count of the uses that depend on it and, for a run-time
/// key, what the user can do.
fn blocker_message(detail: &str, form: &str) -> String {
    if form == key_form() {
        format!("{detail}; {KEY_REMEDY}")
    } else {
        detail.to_owned()
    }
}

/// AD-664: a run-time key is a trojan horse site; a contract can name it by its line.
fn key_trojan_horse(form: &str, line: i64) -> Option<TrojanHorseSite> {
    (form == key_form()).then(|| TrojanHorseSite {
        form: Some(TrojanHorseForm::ComputedKey),
        site_name: None,
        line: u32::try_from(line).unwrap_or(0),
        line_only: false,
        scope: None,
        statement: None,
        binding: None,
        exposed_to: Vec::new(),
    })
}
