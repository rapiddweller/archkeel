// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Follows construct callables across static imports.

use archkeel_facts::data::PlainConstructData;
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::FactId;
use archkeel_facts::vocab::{Area, EvidenceClass};
use archkeel_facts::{ConstructFact, ImportFact, Record};
use std::collections::{BTreeMap, BTreeSet};

use super::super::support::Construct;

/// A module that binds a name to a construct callable hands it to its importers: `from helper import
/// c` can name `typing.cast` that `helper` imports under another name, and `c(int, 1)` there shows no
/// form. The names go along the static import chain, and each importer gets the record (#1537). A
/// value that passes through a call or an object is dynamic code and not followed.
pub(super) fn through_imports(
    mut exports: BTreeMap<String, BTreeMap<String, BTreeSet<Construct>>>,
    imports: &[Record<ImportFact>],
) -> Vec<Record<ConstructFact>> {
    let mut found: BTreeMap<(String, Construct), &Record<ImportFact>> = BTreeMap::new();
    loop {
        let mut grown = false;
        for record in imports {
            let data = ImportFact::data(&record.data);
            let (source, target) = (data.source_module.as_str(), data.target_module.as_str());
            if source == target || !exports.contains_key(source) || !exports.contains_key(target) {
                continue;
            }
            for (bound, constructs) in imported(&exports[target], data) {
                grown |= bind(&mut exports, source, bound, &constructs);
                found.extend(
                    constructs
                        .into_iter()
                        .map(|c| ((source.to_owned(), c), record)),
                );
            }
        }
        if !grown {
            return found
                .into_iter()
                .map(|((module, construct), record)| unseen_by_import(&module, construct, record))
                .collect();
        }
    }
}

/// The importer binds the name to the constructs, so its own importers get them too. True when the
/// export of the importer grew.
fn bind(
    exports: &mut BTreeMap<String, BTreeMap<String, BTreeSet<Construct>>>,
    source: &str,
    bound: Option<String>,
    constructs: &BTreeSet<Construct>,
) -> bool {
    let (Some(name), Some(names)) = (bound, exports.get_mut(source)) else {
        return false;
    };
    let mine = names.entry(name).or_default();
    let before = mine.len();
    mine.extend(constructs.iter().copied());
    mine.len() > before
}

/// The names that an import binds and the constructs that each stands for. A module import and a star
/// import take every name of the target.
fn imported(
    target: &BTreeMap<String, BTreeSet<Construct>>,
    data: &archkeel_facts::data::ImportData,
) -> Vec<(Option<String>, BTreeSet<Construct>)> {
    match data.symbol.as_deref() {
        Some("*") => target
            .iter()
            .map(|(name, constructs)| (Some(name.clone()), constructs.clone()))
            .collect(),
        Some(symbol) => target
            .get(symbol)
            .map(|constructs| {
                let bound = data.binding.clone().unwrap_or_else(|| symbol.to_owned());
                (Some(bound), constructs.clone())
            })
            .into_iter()
            .collect(),
        None => vec![(None, target.values().flatten().copied().collect())],
    }
}

fn unseen_by_import(
    module: &str,
    construct: Construct,
    import: &Record<ImportFact>,
) -> Record<ConstructFact> {
    let word = construct.word();
    let id = stable_id(
        "CONSTRUCT",
        &[
            Part::Text(module),
            Part::Text("unseen_form_import"),
            Part::Text(word),
        ],
    );
    Record {
        id: FactId::new(id),
        evidence_class: EvidenceClass::Fact,
        area: Area::Constructs,
        title: format!("{module} imports a module in which a form can hide {word}"),
        subjects: vec![module.to_owned()],
        evidence_ids: import.evidence_ids.clone(),
        fact_ids: Vec::new(),
        data: ConstructFact::UnseenForm(PlainConstructData {
            construct: word.to_owned(),
            owner: module.to_owned(),
        }),
    }
}
