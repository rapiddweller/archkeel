// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Supply provenance documents to Eval and publish its contract hygiene rows (AD-466).

use std::collections::BTreeMap;

use archkeel_contract::{policy, Contract};
use archkeel_facts::reason::GapKind;
use archkeel_model::{Hygiene, Model, Reason, Unsupported};

use crate::contract::Usable;
use crate::provenance::Documents;

type Finding = (GapKind, String, String, String);

/// What the hygiene of a run adds to the gaps of the core.
#[derive(Debug, Default)]
pub(crate) struct Found {
    pub(crate) allowance_path: Option<String>,
    pub(crate) rules: BTreeMap<String, Reason>,
    pub(crate) notes: BTreeMap<&'static str, String>,
}

impl Found {
    fn defect(
        &mut self,
        place: &str,
        (code, pointer, subject, claim): Finding,
        action: Option<&'static str>,
    ) {
        let id = format!("hygiene:{code}:{place}{pointer}:{subject}");
        let detail = format!("{place}{pointer} {subject}: {claim}");
        let mut found = Hygiene::keyed(code, detail, place, vec![subject]);
        if let Some(word) = action {
            found = found.acting(word);
        }
        self.rules.insert(id, Reason::Hygiene(found));
    }

    fn gap(&mut self, place: &str, family: &'static str, codes: &'static str) {
        self.rules.insert(
            format!("hygiene:{family}:{place}"),
            Reason::Unsupported(Unsupported::Hygiene(codes)),
        );
    }

    fn provenance_gap(&mut self, path: &str, detail: String) {
        let reason = Reason::Hygiene(Hygiene::new(GapKind::ReferenceProvenance, detail));
        self.rules
            .insert(format!("hygiene:provenance:{path}"), reason);
    }
}

/// A request without provenance documents cannot supply the hygiene inputs.
pub(crate) fn unread(usable: Option<&Usable>) -> Found {
    let mut found = Found::default();
    if usable.is_some() {
        let reason = Reason::Unsupported(Unsupported::HygieneInput);
        found.rules.insert("hygiene:request".to_owned(), reason);
    }
    found
}

/// Pass the contract inputs to Eval, then publish the returned rows.
pub(crate) fn check(
    documents: &Documents,
    usable: Option<&Usable>,
    model: Result<&Model, Reason>,
    namespaces: &[String],
    sdk: &[String],
    path: &str,
) -> Found {
    let mut found = Found::default();
    let Some(usable) = usable else {
        return found;
    };
    let model = model.ok();
    if let Err(detail) = provenance(documents, &usable.root, model.is_some()) {
        found.provenance_gap(path, detail);
    }
    let owners = if usable.directories {
        archkeel_eval::Owners::Model
    } else {
        archkeel_eval::Owners::Declared
    };
    let rows = archkeel_eval::contract_hygiene(
        &usable.root,
        namespaces,
        sdk,
        model,
        owners,
        &usable.holds,
    );
    if !rows.observations.is_empty() {
        found.notes.insert(
            "interface.usage_unknown",
            rows.observations
                .iter()
                .map(|message| format!("{path}{message}"))
                .collect::<Vec<_>>()
                .join("\n"),
        );
    }
    for ((directory, finding), action) in rows.findings {
        let file = directory.map(|dir| format!("{dir}/{}", policy::NODE_FILE));
        found.defect(file.as_deref().unwrap_or(path), finding, action);
    }
    for (family, codes) in rows.unread {
        found.gap(path, family, codes);
    }
    // An allowance inspection needs the same model as its rule (AD-1070).
    if model.is_some() {
        found.allowance_path = Some(path.to_owned());
    }
    found
}

/// Bind the document input. An unread file or invalid UTF-8 cannot supply graph text.
fn provenance(documents: &Documents, contract: &Contract, has_model: bool) -> Result<(), String> {
    let required = policy::provenance_paths(contract, true);
    let unread: Vec<_> = documents
        .unread()
        .intersection(&required)
        .map(String::as_str)
        .collect();
    if !unread.is_empty() {
        return Err(format!(
            "the core cannot read the provenance files {}: each must be a regular file inside \
             the repository, not a link",
            unread.join(", ")
        ));
    }
    if !has_model {
        return Ok(());
    }
    for reference in required {
        if documents.bytes(&reference).and_then(text).is_none() {
            return Err(format!(
                "the provenance document {reference} is not UTF-8 text"
            ));
        }
    }
    Ok(())
}

fn text(bytes: &[u8]) -> Option<&str> {
    std::str::from_utf8(bytes).ok()
}

/// Render Eval's allowance rows without reassessing a rule (AD-1070).
pub(crate) fn rule_allowances(
    place: &str,
    contract: &Contract,
    rows: &archkeel_eval::RunRows<'_>,
) -> BTreeMap<String, Reason> {
    let mut found = Found::default();
    let positions: BTreeMap<_, _> = contract
        .rules()
        .iter()
        .enumerate()
        .map(|(index, rule)| (archkeel_contract::head_of(rule).id().as_text(), index))
        .collect();
    for outcome in rows.rules() {
        let id = outcome.rule();
        let Some(position) = positions.get(id) else {
            continue;
        };
        for (field, index, entry) in outcome.unused_allowances() {
            found.defect(
                place,
                (
                    GapKind::UnusedAllowance,
                    format!("/rules/{position}/{field}/{index}"),
                    format!("{id} {field} \"{entry}\""),
                    "matches nothing: no subject of the rule uses this exception; delete it or correct it".to_owned(),
                ),
                None,
            );
        }
    }
    found.rules
}

#[cfg(test)]
#[path = "../tests/unit/hygiene_holds_tests.rs"]
mod holds_tests;
#[cfg(test)]
#[path = "../tests/unit/hygiene_tests.rs"]
mod tests;
