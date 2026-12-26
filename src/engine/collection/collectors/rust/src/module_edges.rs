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
use crate::resolve::Named;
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
        let leaves = match &found {
            Outcome::Crate(_) => true,
            Outcome::Edge(edge) => index
                .frame(&edge.module)
                .is_some_and(|target| target.module.crate_index != module.crate_index),
            Outcome::None | Outcome::Unknown(_) => false,
        };
        if let Some(edge) = leaves.then(|| index.provider(frame, written)).flatten() {
            self.named_on_the_way(index, module, reference, &edge);
        }
        match found {
            // A path inside one crate that no module edge names: a local outcome.
            Outcome::None => {
                self.ended += 1;
                None
            }
            Outcome::Crate(named) => Some(named),
            Outcome::Unknown(reason) => {
                self.unreadable(module, reference, reason);
                None
            }
            Outcome::Edge(mut edge) => {
                if matches!(reference.via, Via::Path) && index.module_or_item(&edge).is_some() {
                    if let Some((parent, name)) = edge.lexical.rsplit_once('.') {
                        if let Some(file) = index.file_of(parent) {
                            edge.module = file.to_owned();
                            edge.symbol = Some(name.to_owned());
                            edge.lexical = parent.to_owned();
                        }
                    }
                }
                for (lexical, name) in &edge.through {
                    if let Some(file) = index.file_of(lexical).filter(|file| *file != edge.module) {
                        let named = Edge {
                            module: file.to_owned(),
                            lexical: lexical.clone(),
                            symbol: Some(name.clone()),
                            level: edge.level,
                            through: Vec::new(),
                        };
                        self.named_on_the_way(index, module, reference, &named);
                    }
                }
                self.module_import(index, module, reference, &edge);
                None
            }
        }
    }

    /// The edge to a module that the path names before an import there takes it on.
    fn named_on_the_way(
        &mut self,
        index: &Index<'_>,
        module: &Module,
        reference: &Reference,
        edge: &Edge,
    ) {
        let path = Reference {
            via: Via::Path,
            ..reference.clone()
        };
        // One written path is one outcome.
        let ended = self.ended;
        self.module_import(index, module, &path, edge);
        self.ended = ended;
    }

    fn unreadable(&mut self, module: &Module, reference: &Reference, reason: String) {
        let evidence = self.cite(&module.rel, &reference.site);
        self.gap(&reason, Some(&evidence), &module.module);
        self.ended += 1;
    }

    fn module_import(
        &mut self,
        index: &Index<'_>,
        module: &Module,
        reference: &Reference,
        edge: &Edge,
    ) {
        let Some(target_rel) = index.rel(&edge.module) else {
            return;
        };
        if edge.module == module.module {
            self.ended += 1;
            return;
        }
        let form = "module";
        let key = (
            module.module.clone(),
            format!("module:{}", edge.module),
            reference.path.clone(),
        );
        if !self.seen.insert(key) {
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
                Part::Text(form),
                Part::Text(&edge.module),
                Part::Text(&reference.path),
            ],
        );
        let evidence = self.cite(&module.rel, site);
        let local = Target::local(identity.as_str(), edge.module.as_str(), target_rel);
        self.targets.push(local);
        let named = names::named(index, edge, &reference.via);
        let external = named.external_package();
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
    let (binding, reexport, block, glob) = match &reference.via {
        Via::Use {
            binding,
            reexport,
            block,
        } => (binding.clone(), *reexport, *block, false),
        Via::Glob { reexport, block } => (None, *reexport, *block, true),
        Via::Path => (None, false, true, false),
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
        module_level_import: !block,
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
