// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The script analysis as a step of the collection: it reads every file that the collection has
//! kept, and adds its import records, targets and gaps to the collection (`_script_dependencies`).

use std::collections::HashSet;

use crate::collection::{Collection, GapKind};
use crate::script_project::{Project, Write, WriteIndex};
use crate::script_records::{ScriptFacts, UNBOUNDED_EFFECT};
use crate::script_state::Run;
use crate::script_types::FreshReceiver;
use crate::script_vendor::{self, Setting};
use crate::source::Span;
use crate::std_globals::standard_globals;

impl Collection<'_> {
    /// `_script_dependencies` and the runtime effects: run the analysis, take what it found into
    /// the collection, and give the facts that the later records read.
    pub(super) fn script_dependencies(&mut self, partial: bool) -> (ScriptFacts, bool) {
        let kept = std::mem::take(&mut self.kept);
        let order = std::mem::take(&mut self.order);
        let options = self.resolver.options.clone();
        let setting = Setting {
            environment: &self.script,
            options: &options,
            partial,
        };
        let vendors = script_vendor::read(&mut self.snapshot, &mut self.parsers, &setting);
        let outside = crate::script_outside::read(
            &mut self.snapshot,
            &mut self.parsers,
            &self.roots,
            &self.preload_files,
        );
        let project = Project::new(&order, &kept, options.scripts_are_global());
        let dependency_scope = project
            .files
            .iter()
            .any(|(_, file)| file.script.dependency_scope);
        let all: Vec<Write> = Run::global_writes(&project);
        let writes = WriteIndex::new(all.iter().copied());
        let seen: HashSet<_> = kept_source_writes(&project).into_iter().collect();
        let source_writes = WriteIndex::new(seen.iter().copied());
        let map_written = !writes.unwritten("Map")
            || !source_writes.unwritten("Map")
            || !outside.generated.is_empty()
            || outside.incomplete.is_some()
            || outside.withholds("Map").is_some();
        let fresh: HashSet<_> = project
            .files
            .iter()
            .flat_map(|(rel, file)| {
                file.script
                    .script
                    .fresh_writes
                    .iter()
                    .filter_map(|((name, span), receiver)| {
                        (!map_written || *receiver != FreshReceiver::PlatformMap).then_some((
                            *rel,
                            name.as_deref(),
                            span,
                        ))
                    })
            })
            .collect();
        let source_blockers = if project.paths.blocks_all() {
            project
                .files
                .iter()
                .filter(|(_, file)| {
                    let script = &file.script.script;
                    script.amplified
                        || script.host_entry
                        || script
                            .write_paths
                            .iter()
                            .chain(&script.top_level_write_paths)
                            .any(Vec::is_empty)
                })
                .map(|(rel, _)| (*rel).to_owned())
                .collect()
        } else {
            Default::default()
        };
        let mut run = Run {
            project: &project,
            partial,
            standard: standard_globals(&options),
            vendors,
            outside,
            writes,
            source_writes,
            violation_writes: (!fresh.is_empty())
                .then(|| WriteIndex::new(seen.difference(&fresh).copied())),
            source_set: seen,
            source_blockers,
            sink: Default::default(),
        };
        let import_sites: HashSet<_> = self
            .sites
            .values()
            .map(crate::source::FileSite::key)
            .collect();
        run.analyze(&import_sites);
        let pending = std::mem::take(&mut self.pending_effects);
        run.effects(&all, pending);
        let mut sink = run.sink;
        sink.facts.generated_copies = !Vec::is_empty(&run.outside.generated);
        self.kept = kept;
        self.order = order;
        self.take(sink, dependency_scope)
    }

    /// Take the imports, targets and gaps of the analysis into the collection.
    fn take(
        &mut self,
        sink: crate::script_records::Sink,
        dependency_scope: bool,
    ) -> (ScriptFacts, bool) {
        self.imports.extend(sink.imports);
        self.targets.extend(sink.targets);
        for (id, record) in sink.gaps {
            self.gaps.entry(id).or_insert(record);
        }
        (sink.facts, dependency_scope)
    }

    /// The part of `_file` that reports the writes of a script that nothing can bound: a gap for a
    /// write that the source writes name, a pending effect for the others.
    pub(super) fn script_file_effects(
        &mut self,
        rel: &str,
        module: &str,
        file: &crate::kept_script::ScriptFile,
    ) {
        if !file.mode.is_script() {
            return;
        }
        // The unnamed source writes, once: a search of the list for each write is quadratic.
        let unnamed: HashSet<&Span> = file
            .script
            .source_writes
            .iter()
            .filter(|(name, _)| name.is_none())
            .map(|(_, span)| span)
            .collect();
        for (name, span) in &file.script.writes {
            if name.is_some() {
                continue;
            }
            if unnamed.contains(span) {
                let evidence = self.cite(rel, span);
                self.gap(
                    UNBOUNDED_EFFECT,
                    Some(&evidence),
                    module,
                    GapKind::Resolution,
                );
            } else {
                self.pending_effects.push((rel.to_owned(), span.clone()));
            }
        }
    }
}

/// `(rel, name, span)` of the source writes of every file.
fn kept_source_writes<'a>(project: &Project<'a>) -> Vec<Write<'a>> {
    let mut found = Vec::new();
    for (rel, file) in &project.files {
        let listed = file.script.script.source_writes.iter();
        found.extend(listed.map(|(name, span)| (*rel, name.as_deref(), span)));
    }
    found
}
