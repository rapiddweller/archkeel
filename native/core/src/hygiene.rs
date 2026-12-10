// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Supply provenance documents to Eval and publish its contract hygiene rows (AD-466).

use std::collections::BTreeMap;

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
    models: Result<&ModelTree, Reason>,
    namespaces: &[String],
    sdk: &[String],
    path: &str,
) -> Found {
    let mut found = Found::default();
    let Some(usable) = usable else {
        return found;
    };
    let models = models.ok();
    if let Err(detail) = provenance(documents, &usable.root, models.is_some()) {
        found.provenance_gap(path, detail);
    }
    let owners = if usable.directories {
        archkeel_eval::Owners::Model
    } else {
        archkeel_eval::Owners::Declared
    };
    let rows = archkeel_eval::contract_hygiene(
        &usable.root,
        archkeel_eval::HygieneScope { namespaces, sdk },
        models,
        owners,
    );
    for (finding, action) in rows.findings {
        found.defect(path, finding, action);
    }
    for (family, codes) in rows.unread {
        found.gap(path, family, codes);
    }
    // An allowance inspection needs the same model as its rule (AD-1070).
    if models.is_some() {
        found.allowance_paths.push(path.to_owned());
    }
    // A marker-6 declaration that no check reads is a named UNKNOWN, one for each capability (S6a).
    // Active rules retire ONLY the specific declaration fields that Eval genuinely checks.
    let sig_covered = usable
        .root
        .rules()
        .iter()
        .any(|rule| matches!(rule, archkeel_contract::Rule::SignatureConformity(_)));
    let req_covered = usable
        .root
        .rules()
        .iter()
        .any(|rule| matches!(rule, archkeel_contract::Rule::CompleteRequires(_)));
    let signatures = usable.root.signatures();
    let types = usable.root.declared_types();
    let constants = usable.root.declared_constants();
    let retired = |hold: &archkeel_contract::Hold| match hold.field {
        "Operation.signature" | "Operation.async" => {
            sig_covered
                && hold.capability == archkeel_contract::SIGNATURE_CAPABILITY
                && signatures
                    .iter()
                    .any(|s| s.component == hold.component && s.operation == hold.item)
        }
        "DataType.fields" => {
            sig_covered
                && types.iter().any(|t| {
                    t.component == hold.component
                        && t.name == hold.item
                        && t.lifecycle.is_none()
                        && t.kind == archkeel_contract::DeclaredTypeKind::Record
                        && t.fields.iter().all(|f| !f.omittable)
                })
        }
        "DataType.values" => {
            sig_covered
                && types.iter().any(|t| {
                    t.component == hold.component
                        && t.name == hold.item
                        && t.lifecycle.is_none()
                        && t.kind == archkeel_contract::DeclaredTypeKind::Enumeration
                        && t.variants
                            .iter()
                            .all(|v| v.fields.iter().all(|f| !f.omittable))
                })
        }
        "DataType.methods" => {
            sig_covered
                && types.iter().any(|t| {
                    t.component == hold.component
                        && t.name == hold.item
                        && t.lifecycle.is_none()
                        && !t.methods.is_empty()
                })
        }
        "Constant.type" => {
            sig_covered
                && constants.iter().any(|c| {
                    c.component == hold.component && c.name == hold.item && c.lifecycle.is_none()
                })
        }
        "Grant.obligation" | "Grant.uses" => req_covered,
        // `Operation.errors`, `DataType.kind`, `*.lifecycle`, and `S4 layout` remain held.
        _ => false,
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
