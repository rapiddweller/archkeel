// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Join written import names to exact file modules. No namespace search or type lookup.
use super::declaration::Declaration;
use super::evidence::cite;
use archkeel_facts::data::{GapData, GapEffect, ImportData};
use archkeel_facts::envelope::{Evidence, Target};
use archkeel_facts::identity::{package_of, stable_id, Part};
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName, PackageName};
use archkeel_facts::vocab::Area;
use archkeel_facts::{GapFact, ImportFact, Record};
use std::collections::{BTreeMap, BTreeSet};

struct Site {
    source: String,
    reference: Reference,
    evidence: Evidence,
}

pub(super) enum Reference {
    Import(String),
    Implicit(String),
    /// The type of a static import or of an import on demand.
    Type(String),
    /// A type written in full in the code. A type in scope can hide its package (JLS 6.4.2).
    Qualified(String),
    Gap(String),
}

#[derive(Default)]
pub(super) struct Names {
    // A second declaration, even in a different file module, invalidates the link.
    files: BTreeMap<String, Option<String>>,
    incomplete_packages: BTreeSet<Option<String>>,
    /// The simple names of the published types of every file, with member types.
    pub(super) types: BTreeSet<String>,
    pub(super) complete: bool,
}

impl Names {
    /// Keep a declaration without a written name: a top-level type name or a hidden package.
    pub(super) fn observe(&mut self, site: &Declaration, module: &str, path: &str) {
        match site {
            Declaration::ModuleName(name) => self.declare(name, module, path),
            Declaration::IncompleteNames(package) => {
                self.incomplete_packages.insert(package.clone());
            }
            _ => {}
        }
    }

    fn declare(&mut self, name: &str, module: &str, path: &str) {
        self.files
            .entry(name.to_owned())
            .and_modify(|file| *file = None)
            .or_insert_with(|| (name == module).then(|| path.to_owned()));
    }

    pub(super) fn is_empty(&self) -> bool {
        self.files.is_empty() && self.incomplete_packages.is_empty()
    }

    fn incomplete(&self, package: &str) -> bool {
        !self.incomplete_packages.is_empty()
            && (self.incomplete_packages.contains(&None)
                || self.incomplete_packages.contains(&Some(package.to_owned())))
    }

    /// The selected file that declares the top-level type `module`, or why none is certain.
    pub(super) fn target(
        &self,
        module: &str,
        selected: &[String],
    ) -> Result<&String, &'static str> {
        if self.incomplete(package_of(module)) {
            return Err("A gap can hide a declaration in the imported package");
        }
        self.files
            .get(module)
            .and_then(Option::as_ref)
            .filter(|path| selected.binary_search(path).is_ok())
            .ok_or("Written import has no unique matching local file module")
    }

    /// The top-level type that a type written in full names, if no project type hides its package.
    fn qualified<'w>(&self, written: &'w str, selected: &[String]) -> Option<&'w str> {
        let first = written.split('.').next()?;
        (!self.types.contains(first))
            .then(|| self.holder(written, selected))
            .flatten()
    }

    /// The top-level type that holds the type `written`, which can name a member type (JLS 6.7).
    fn holder<'w>(&self, written: &'w str, selected: &[String]) -> Option<&'w str> {
        let ends = written.match_indices('.').map(|(at, _)| at);
        let mut declared = ends
            .skip(1)
            .chain([written.len()])
            .map(|end| &written[..end])
            .filter(|name| self.files.contains_key(*name) || self.incomplete(package_of(name)));
        let holder = declared.next()?;
        // A type and a package of one name do not compile. Neither decides the target.
        (declared.next().is_none() && self.target(holder, selected).is_ok()).then_some(holder)
    }
}

/// The identity of the import fact for one written import.
pub(super) fn import_id(source: &str, module: &str, site: &EvidenceId) -> FactId {
    FactId::new(stable_id(
        "IMPORT",
        &[
            Part::Text(source),
            Part::Text(module),
            Part::Text(site.as_str()),
        ],
    ))
}

#[derive(Default)]
pub(super) struct Imports {
    sites: Vec<Site>,
}

impl Imports {
    pub(super) fn observe(&mut self, source: &str, reference: Reference, evidence: Evidence) {
        self.sites.push(Site {
            source: source.to_owned(),
            reference,
            evidence,
        });
    }

    pub(super) fn is_empty(&self) -> bool {
        self.sites.is_empty()
    }

    pub(super) fn finish(
        self,
        names: &Names,
        selected: &[String],
        gaps: &mut Vec<Record<GapFact>>,
        sites: &mut BTreeMap<String, Evidence>,
    ) -> (Vec<Record<ImportFact>>, Vec<Target>) {
        let mut records = Vec::new();
        let mut targets = Vec::new();
        // Parser recovery can repeat a gap at the same place.
        let mut seen = BTreeSet::new();
        let incomplete = |package: &str| names.incomplete(package);
        for Site {
            source,
            reference,
            evidence,
        } in self.sites
        {
            let module = match &reference {
                Reference::Import(name) => name.as_str(),
                // A link without a proven target adds nothing: its site has its own gap.
                Reference::Type(name) => match names.holder(name, selected) {
                    Some(module) => module,
                    None => continue,
                },
                Reference::Qualified(name) => match names.qualified(name, selected) {
                    Some(module) => module,
                    None => continue,
                },
                Reference::Gap(reason) => {
                    let site = cite(sites, evidence);
                    let first = seen.insert((site.as_str().to_owned(), reason.clone()));
                    gaps.extend(first.then(|| import_gap(&source, &site, reason)));
                    continue;
                }
                // A package can span scan parts. File paths do not prove package membership.
                Reference::Implicit(name)
                    if !names.complete
                        || incomplete(package_of(name))
                        || names
                            .files
                            .get(name)
                            .is_some_and(|path| path.as_ref() != Some(&evidence.file)) =>
                {
                    let reason = format!("A simple name can refer to {name} without an import");
                    gaps.push(import_gap(&source, &cite(sites, evidence), &reason));
                    continue;
                }
                Reference::Implicit(_) => continue,
            };
            let evidence = cite(sites, evidence);
            let (id, record) = import_record(&source, module, &evidence);
            records.push(record);
            match names.target(module, selected) {
                Ok(file) => targets.push(local(id, module, file)),
                Err(reason) => {
                    let fact = GapFact::resolution(reason, &source);
                    let (_, mut gap) =
                        Record::unknown_gap(reason, Some(evidence.as_str()), &source, fact);
                    gap.gap_site_mut().1.effect = Some(GapEffect::Modules {
                        modules: vec![ModuleName::new(&source)],
                    });
                    gaps.push(gap);
                    targets.push(Target::Unresolved {
                        import_id: id,
                        specifier: module.to_owned(),
                        reason: reason.to_owned(),
                    });
                }
            }
            // A member type also depends on the type that its name passes. The gap stays: a
            // supertype can declare the member.
            let holder = names.holder(module, selected).filter(|h| *h != module);
            if let Some((holder, Ok(file))) = holder.map(|h| (h, names.target(h, selected))) {
                let (id, record) = import_record(&source, holder, &evidence);
                records.push(record);
                targets.push(local(id, holder, file));
            }
        }
        (records, targets)
    }
}

fn import_record(source: &str, module: &str, site: &EvidenceId) -> (FactId, Record<ImportFact>) {
    let id = import_id(source, module, site);
    let data = ImportData::module_level(source, module, PackageName::new(package_of(module)));
    let mut subjects = vec![source.to_owned(), module.to_owned()];
    subjects.sort();
    subjects.dedup();
    let record = Record::fact(
        id.clone(),
        Area::Source,
        format!("{source} imports {module}"),
        subjects,
        vec![site.clone()],
        ImportFact::Import(data),
    );
    (id, record)
}

fn local(import_id: FactId, module: &str, file: &str) -> Target {
    Target::Local {
        import_id,
        module: ModuleName::new(module),
        file: file.to_owned(),
        runtime_file: None,
        declaration_file: None,
    }
}

fn import_gap(source: &str, site: &EvidenceId, reason: &str) -> Record<GapFact> {
    let mut data = GapData::at(reason, source);
    data.effect = Some(GapEffect::Edges {
        sources: vec![ModuleName::new(source)],
    });

    Record::unknown_gap(
        reason,
        Some(site.as_str()),
        source,
        GapFact::CollectionGap(data),
    )
    .1
}
