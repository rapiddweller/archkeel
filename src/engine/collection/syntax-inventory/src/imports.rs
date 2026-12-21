// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Join written import names to exact file modules. No namespace search or type lookup.
use archkeel_facts::data::{GapData, GapEffect, ImportData};
use archkeel_facts::envelope::Target;
use archkeel_facts::identity::{package_of, stable_id, Part};
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName, PackageName};
use archkeel_facts::vocab::{Area, EvidenceClass};
use archkeel_facts::{GapFact, ImportFact, Record};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Imports {
    files: BTreeMap<String, Option<String>>,
    sites: Vec<(String, Option<String>, EvidenceId)>,
}

impl Imports {
    pub(super) fn declare(&mut self, name: &str, module: &str, path: &str) {
        self.files
            .entry(name.to_owned())
            .and_modify(|file| *file = None)
            .or_insert_with(|| (name == module).then(|| path.to_owned()));
    }

    pub(super) fn observe(&mut self, source: &str, target: Option<&str>, site: EvidenceId) {
        self.sites
            .push((source.to_owned(), target.map(str::to_owned), site));
    }

    pub(super) fn is_empty(&self) -> bool {
        self.files.is_empty() && self.sites.is_empty()
    }

    pub(super) fn finish(
        self,
        gaps: &mut Vec<Record<GapFact>>,
    ) -> (Vec<Record<ImportFact>>, Vec<Target>) {
        let mut records = Vec::new();
        let mut targets = Vec::new();
        for (source, name, site) in self.sites {
            let local = name
                .as_ref()
                .and_then(|name| self.files.get(name)?.as_ref().map(|file| (name, file)));
            let Some((module, file)) = local else {
                let reason = if name.is_some() {
                    "Written import has no unique matching local file module"
                } else {
                    "The syntax inventory cannot establish the import target"
                };
                let mut data = GapData::at(reason, &source);
                data.effect = Some(GapEffect::Edges {
                    sources: vec![ModuleName::new(&source)],
                });
                gaps.push(
                    Record::unknown_gap(
                        reason,
                        Some(site.as_str()),
                        &source,
                        GapFact::CollectionGap(data),
                    )
                    .1,
                );
                continue;
            };
            let id = FactId::new(stable_id(
                "IMPORT",
                &[
                    Part::Text(&source),
                    Part::Text(module),
                    Part::Text(site.as_str()),
                ],
            ));
            let mut data = ImportData::statement();
            data.specifier = None;
            data.type_only = None;
            data.source_module = ModuleName::new(&source);
            data.source_package = PackageName::new(package_of(&source));
            data.target_module = ModuleName::new(module);
            data.target_package = PackageName::new(package_of(module));
            data.module_level_import = true;
            targets.push(Target::Local {
                import_id: id.clone(),
                module: ModuleName::new(module),
                file: file.clone(),
                runtime_file: None,
                declaration_file: None,
            });
            let mut subjects = vec![source.clone(), module.clone()];
            subjects.sort();
            subjects.dedup();
            records.push(Record {
                id,
                evidence_class: EvidenceClass::Fact,
                area: Area::Source,
                title: format!("{source} imports {module}"),
                subjects,
                evidence_ids: vec![site],
                fact_ids: vec![],
                data: ImportFact::Import(data),
            });
        }
        (records, targets)
    }
}
