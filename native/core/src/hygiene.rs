// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Supply provenance documents to Eval and publish its contract hygiene rows (AD-466).

use std::collections::BTreeMap;
use std::iter;

use archkeel_contract::{policy, Contract};
use archkeel_facts::reason::GapKind;
use archkeel_model::{Hygiene, ModelTree, Reason, Unsupported};

use crate::contract::Usable;
use crate::provenance::Documents;

type Finding = (GapKind, String, String, String);

/// What the hygiene of a run adds to the gaps of the core.
#[derive(Debug, Default)]
pub(crate) struct Found {
    pub(crate) allowance_paths: Vec<String>,
    pub(crate) rules: BTreeMap<String, Reason>,
    pub(crate) notes: BTreeMap<&'static str, String>,
}

impl Found {
    fn of(_usable: Option<&Usable>) -> Found {
        Found::default()
    }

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
    let mut found = Found::of(usable);
    if usable.is_some() {
        let reason = Reason::Unsupported(Unsupported::HygieneInput);
        found.rules.insert("hygiene:request".to_owned(), reason);
    }
    found
}

/// Pass the root and mount inputs to Eval, then publish the returned rows.
pub(crate) fn check(
    documents: &Documents,
    usable: Option<&Usable>,
    models: Result<&ModelTree, Reason>,
    namespaces: &[String],
    sdk: &[String],
    path: &str,
) -> Found {
    let mut found = Found::of(usable);
    let Some(usable) = usable else {
        return found;
    };
    let models = models.ok();
    if let Err(detail) = provenance(documents, &usable.root, models.is_some()) {
        found.provenance_gap(path, detail);
    }
    let contracts = iter::once((path, &usable.root));
    let owners = if usable.directories {
        archkeel_eval::Owners::Model
    } else {
        archkeel_eval::Owners::Declared
    };
    for (place, contract) in contracts {
        let rows = archkeel_eval::contract_hygiene(
            contract,
            archkeel_eval::HygieneScope { namespaces, sdk },
            models,
            owners,
        );
        for (finding, action) in rows.findings {
            found.defect(place, finding, action);
        }
        for (family, codes) in rows.unread {
            found.gap(place, family, codes);
        }
        // An allowance inspection needs the same model as its rule (AD-1070).
        if models.is_some() {
            found.allowance_paths.push(place.to_owned());
        }
    }
    // A marker-6 declaration that no check reads is a named UNKNOWN, one for each capability (S6a).
    // A `signature_conformity` rule decides the declared signatures: its own row holds them when it cannot.
    let covered = usable
        .root
        .rules()
        .iter()
        .any(|rule| matches!(rule, archkeel_contract::Rule::SignatureConformity(_)));
    // Only the signature and async holds of an operation that declares a signature: errors stay held.
    let signatures = usable.root.signatures();
    let retired = |hold: &archkeel_contract::Hold| {
        covered
            && hold.capability == archkeel_contract::SIGNATURE_CAPABILITY
            && matches!(hold.field, "Operation.signature" | "Operation.async")
            && signatures
                .iter()
                .any(|s| s.component == hold.component && s.operation == hold.item)
    };
    let capabilities: std::collections::BTreeSet<&'static str> = usable
        .holds
        .iter()
        .filter(|hold| !retired(hold))
        .map(|hold| hold.capability)
        .collect();
    for capability in capabilities {
        found.gap(path, capability, capability);
    }
    found
}

/// Bind the document input. An unread file or invalid UTF-8 cannot supply graph text.
fn provenance(documents: &Documents, contract: &Contract, has_model: bool) -> Result<(), String> {
    let unread = documents.unread();
    if !unread.is_empty() {
        let paths: Vec<&str> = unread.iter().map(String::as_str).collect();
        return Err(format!(
            "the core cannot read the provenance files {}: each must be a regular file inside \
             the repository, not a link",
            paths.join(", ")
        ));
    }
    if !has_model {
        return Ok(());
    }
    for reference in policy::provenance_paths(contract) {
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
    paths: &[String],
    rows: &archkeel_eval::RunRows<'_>,
) -> BTreeMap<String, Reason> {
    let mut found = Found::default();
    for (place, (model, outcomes)) in paths.iter().zip(rows.rules()) {
        for (position, (rule, outcome)) in model.contract().rules().iter().zip(outcomes).enumerate()
        {
            let id = archkeel_contract::head_of(rule).id().as_text();
            for (field, index, entry) in outcome.unused_allowances() {
                found.defect(place, (
                    GapKind::UnusedAllowance,
                    format!("/rules/{position}/{field}/{index}"),
                    format!("{id} {field} \"{entry}\""),
                    "matches nothing: no subject of the rule uses this exception; delete it or correct it".to_owned(),
                ), None);
            }
        }
    }
    found.rules
}

#[cfg(test)]
#[path = "hygiene_holds_tests.rs"]
mod holds_tests;
#[cfg(test)]
#[path = "hygiene_tests.rs"]
mod tests;
