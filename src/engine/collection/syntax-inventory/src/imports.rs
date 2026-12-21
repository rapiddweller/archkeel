// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Join written import names to exact file modules. No namespace search or type lookup.
use archkeel_facts::data::{GapData, GapEffect, ImportData};
use archkeel_facts::envelope::Target;
use archkeel_facts::identity::{package_of, stable_id, Part};
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName, PackageName};
use archkeel_facts::vocab::Area;
use archkeel_facts::{GapFact, ImportFact, Record};
use std::collections::{BTreeMap, BTreeSet};

struct Site {
    source: String,
    name: Option<String>,
    evidence: EvidenceId,
}

#[derive(Default)]
pub(super) struct Imports {
    // A second declaration, even in a different file module, invalidates the link.
    files: BTreeMap<String, Option<String>>,
    pub(super) incomplete_packages: BTreeSet<Option<String>>,
    sites: Vec<Site>,
}

impl Imports {
    pub(super) fn declare(&mut self, name: &str, module: &str, path: &str) {
        self.files
            .entry(name.to_owned())
            .and_modify(|file| *file = None)
            .or_insert_with(|| (name == module).then(|| path.to_owned()));
    }

    pub(super) fn observe(&mut self, source: &str, target: Option<&str>, evidence: EvidenceId) {
        self.sites.push(Site {
            source: source.to_owned(),
            name: target.map(str::to_owned),
            evidence,
        });
    }

    pub(super) fn is_empty(&self) -> bool {
        self.files.is_empty() && self.sites.is_empty() && self.incomplete_packages.is_empty()
    }

    pub(super) fn finish(
        self,
        gaps: &mut Vec<Record<GapFact>>,
    ) -> (Vec<Record<ImportFact>>, Vec<Target>) {
        let mut records = Vec::new();
        let mut targets = Vec::new();
        for Site {
            source,
            name,
            evidence,
        } in self.sites
        {
            let Some(module) = name.as_deref() else {
                gaps.push(import_gap(&source, &evidence));
                continue;
            };
            let id = FactId::new(stable_id(
                "IMPORT",
                &[
                    Part::Text(&source),
                    Part::Text(module),
                    Part::Text(evidence.as_str()),
                ],
            ));
            let mut data = ImportData::statement();
            data.specifier = None;
            data.type_only = None;
            data.source_module = ModuleName::new(&source);
            data.source_package = PackageName::new(package_of(&source));
            data.target_module = ModuleName::new(module);
            let package = package_of(module);
            data.target_package = PackageName::new(package);
            data.module_level_import = true;
            let incomplete = !self.incomplete_packages.is_empty()
                && (self.incomplete_packages.contains(&None)
                    || self.incomplete_packages.contains(&Some(package.to_owned())));
            let target = if incomplete {
                Err("A gap can hide a declaration in the imported package")
            } else {
                self.files
                    .get(module)
                    .and_then(Option::as_ref)
                    .ok_or("Written import has no unique matching local file module")
            };
            targets.push(match target {
                Ok(file) => Target::Local {
                    import_id: id.clone(),
                    module: ModuleName::new(module),
                    file: file.clone(),
                    runtime_file: None,
                    declaration_file: None,
                },
                Err(reason) => {
                    let fact = GapFact::resolution(reason, &source);
                    let (_, mut gap) =
                        Record::unknown_gap(reason, Some(evidence.as_str()), &source, fact);
                    gap.gap_site_mut().1.effect = Some(GapEffect::Modules {
                        modules: vec![ModuleName::new(&source)],
                    });
                    gaps.push(gap);
                    Target::Unresolved {
                        import_id: id.clone(),
                        specifier: module.to_owned(),
                        reason: reason.to_owned(),
                    }
                }
            });
            let mut subjects = vec![source.clone(), module.to_owned()];
            subjects.sort();
            subjects.dedup();
            records.push(Record::fact(
                id,
                Area::Source,
                format!("{source} imports {module}"),
                subjects,
                vec![evidence],
                ImportFact::Import(data),
            ));
        }
        (records, targets)
    }
}

fn import_gap(source: &str, site: &EvidenceId) -> Record<GapFact> {
    let reason = "The syntax inventory cannot establish the import target";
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
