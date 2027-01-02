// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The records of the edges between the modules of one crate: one `import` or `reexport` record
//! for each distinct path or proven dot call, and one gap for each path that the scan
//! cannot resolve. The resolution is in `modules.rs`.

use archkeel_facts::data::ImportData;
use archkeel_facts::envelope::Target;
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::{ModuleName, PackageName};
use archkeel_facts::{ImportFact, Record};

use crate::builder::{import_record, Builder};
use crate::modules::{Edge, Index, Outcome};
use crate::names::{self, published, with_name};
use crate::resolve::{Named, RELATIVE};
use crate::scan::{Reference, Via};
use crate::tree::Module;

impl Builder {
    pub(crate) fn module_edge(
        &mut self,
        index: &Index<'_>,
        module: &Module,
        reference: &Reference,
    ) -> Option<Named> {
        let frame = index.frame(&module.module)?;
        // A glob names a module, also by one name (`use child::*;`): an empty last name lets the
        // path end at that module, as `through_glob` does (AD-608).
        let mut glob = None;
        if matches!(reference.via, Via::Glob { .. }) {
            let mut names = reference.names.clone();
            names.push(String::new());
            glob = Some(Reference {
                names,
                ..reference.clone()
            });
        }
        let written = glob.as_ref().unwrap_or(reference);
        let found = index.resolve(frame, written);
        let end = match &found {
            Outcome::Edge(edge) => Some(Some(edge.module.as_str())),
            Outcome::Crate(_) => Some(None),
            Outcome::None | Outcome::Unknown(_) => None,
        };
        if let Some(end) = end {
            self.written_module(index, module, reference, index.written(frame, written), end);
        }
        match found {
            // Without compiler facts, nothing says what an unknown first name of a `use` is.
            Outcome::None
                if self.facts_missing.is_some()
                    && !matches!(reference.via, Via::Path)
                    && !RELATIVE.contains(&reference.root.as_str())
                    && !module.scan.shadows.contains(&reference.root) =>
            {
                let reason = format!("No crate or item gives the name {}", reference.root);
                self.unreadable(module, reference, &reason);
                None
            }
            // A path inside one crate that no module edge names: a local outcome.
            Outcome::None => {
                self.ended += 1;
                None
            }
            Outcome::Crate(named) => Some(named),
            Outcome::Unknown(reason) => {
                self.unreadable(module, reference, &reason);
                None
            }
            Outcome::Edge(edge) => {
                let item =
                    matches!(reference.via, Via::Path) && index.module_or_item(&edge).is_some();
                let edge = item
                    .then(|| index.item_of_parent(&edge))
                    .flatten()
                    .unwrap_or(edge);
                self.unread_export(index, module, reference, &edge);
                self.module_import(index, module, reference, &edge, false);
                None
            }
        }
    }

    fn unread_export(&mut self, index: &Index<'_>, m: &Module, r: &Reference, edge: &Edge) {
        if !self.incomplete_exports.contains(&edge.lexical) {
            return;
        }
        // A non-module binding only covers a direct leaf (`crate::y::f`), never a suffix or glob.
        let masked = edge.symbol.as_ref().is_some_and(|name| {
            !matches!(r.via, Via::Glob { .. })
                && !edge.has_tail
                && index
                    .frame(&edge.module)
                    .is_some_and(|t| t.has_binding(&edge.lexical, name))
        });
        if !masked {
            let reason = format!("Unread export in {}", edge.lexical);
            let evidence = self.cite(&m.rel, &r.site);
            self.edges_gap((&reason, &m.module), &[&m.module], Some(&evidence));
        }
    }

    /// The edge to the module that the path writes, when a re-export or an import there takes the
    /// path on to the module `end`, or to an outside crate (`None`). The modules between them are no direct use.
    pub(crate) fn written_module(
        &mut self,
        index: &Index<'_>,
        module: &Module,
        reference: &Reference,
        written: Outcome,
        end: Option<&str>,
    ) {
        let Outcome::Edge(edge) = written else {
            return;
        };
        if Some(edge.module.as_str()) == end {
            return;
        }
        self.unread_export(index, module, reference, &edge);
        // Preserve module-level import status for `#[cfg(...)] use` through a facade (#3263)
        // without marking the facade hop itself as a re-export, local binding, or glob.
        let via = if reference.via.is_module_level() {
            Via::Use {
                binding: None,
                reexport: false,
                block: false,
            }
        } else {
            Via::Path
        };
        let path = Reference {
            via,
            ..reference.clone()
        };
        // One written path is one outcome.
        let ended = self.ended;
        self.module_import(index, module, &path, &edge, true);
        self.ended = ended;
    }

    pub(crate) fn unreadable(&mut self, module: &Module, reference: &Reference, reason: &str) {
        let evidence = self.cite(&module.rel, &reference.site);
        self.import_gap(reason, &evidence, &module.module);
    }

    /// The `use` items stay edges. A path through them is no edge: it can name each `target`.
    pub(crate) fn unclear(&mut self, (module, rel): (&str, &str), path: &Reference, target: &str) {
        let name = &path.path;
        let reason =
            format!("More than one import gives the first name of {name}: it can name {target}");
        let evidence = self.cite(rel, &path.site);
        self.pair_gap(&reason, &evidence, module, target);
        self.ended += 1;
    }

    fn module_import(
        &mut self,
        index: &Index<'_>,
        module: &Module,
        reference: &Reference,
        edge: &Edge,
        end_recorded: bool,
    ) {
        let Some(target_rel) = index.rel(&edge.module) else {
            return;
        };
        if edge.module == module.module {
            self.ended += 1;
            return;
        }
        if reference.unclear {
            return self.unclear((&module.module, &module.rel), reference, &edge.module);
        }
        let key = (
            module.module.clone(),
            format!("module:{}", edge.module),
            reference.path.clone(),
        );
        if !self.record_import_key(key, reference.via.is_module_level()) {
            self.ended += 1;
            return;
        }
        let site = &reference.site;
        let identity = stable_id(
            "IMP",
            &[
                Part::Text(&module.module),
                Part::Number(site.line),
                Part::Number(site.column),
                Part::Text("module"),
                Part::Text(&edge.module),
                Part::Text(&reference.path),
            ],
        );
        let evidence = self.cite(&module.rel, site);
        let local = Target::local(identity.as_str(), edge.module.as_str(), target_rel);
        self.targets.push(local);
        let named = names::named(index, edge, &reference.via);
        // The end of the path has its own record, so its origin is no open question here.
        let external = named.external_package().filter(|_| !end_recorded);
        if let Some(package) = external {
            self.external_origin(&module.module, &evidence, package);
        }
        let mut record = with_name(
            module_record(index, module, reference, edge, &identity, evidence),
            named,
        );
        record.import_mut().published_as = published(index, &module.module, reference);
        // AD-622: a binary target reaches the library of its own package through the index
        // (`resolve::classify`): the path crosses crates when the target is another target.
        let target_of = |name: &str| index.frame(name).map(|frame| frame.module.target.as_str());
        let other = target_of(&edge.module).is_some_and(|at| at != module.target);
        record.import_mut().other_crate = other.then_some(true);
        self.imports.push(record);
        self.ended += 1;
    }
}

fn module_record(
    index: &Index<'_>,
    module: &Module,
    reference: &Reference,
    edge: &Edge,
    identity: &str,
    evidence: String,
) -> Record<ImportFact> {
    let (binding, reexport, glob) = match &reference.via {
        Via::Use {
            binding, reexport, ..
        } => (binding.clone(), *reexport, false),
        Via::Glob { reexport, .. } => (None, *reexport, true),
        Via::Path => (None, false, false),
    };
    let data = ImportData {
        source_module: ModuleName::new(&module.module),
        source_package: PackageName::new(module.package()),
        target_module: ModuleName::new(&edge.module),
        target_package: PackageName::new(
            index
                .frame(&edge.module)
                .map_or("", |frame| frame.module.package()),
        ),
        symbol: if glob { None } else { edge.symbol.clone() },
        binding,
        specifier: Some(reference.path.clone()),
        relative_level: edge.level,
        reexport,
        module_level_import: reference.via.is_module_level(),
        written_binding: Some(true),
        ..ImportData::statement()
    };
    let subjects = vec![module.module.clone(), edge.module.clone()];
    let at = (module.module.as_str(), reference.path.as_str());
    let fact = if reexport {
        ImportFact::Reexport(data)
    } else {
        ImportFact::Import(data)
    };
    import_record((identity, evidence), at, subjects, fact)
}

#[cfg(test)]
#[path = "../tests/unit/module_edges_tests.rs"]
mod tests;
