// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! What the tree reads from one contract: its record IDs, its provenance paths, the declarations
//! that an inside must not hold, and the copy with IDs in the scope of a parent.

use std::collections::BTreeSet;

use crate::document::Contract;
use crate::model_declarations::Declarations;
use crate::rule::{head_of, is_binding};

/// The key of a component in the scope of its parent.
pub(crate) fn scope_key(parent: &str, label: &str) -> String {
    if parent.is_empty() {
        label.to_owned()
    } else {
        format!("{parent}:{label}")
    }
}

/// Collection binds all citations. Only declarations and binding rules can hold verification.
pub fn provenance_paths(contract: &Contract, binding_only: bool) -> BTreeSet<String> {
    let mut lists: Vec<&Vec<String>> = contract
        .rules
        .iter()
        .filter(|rule| !binding_only || is_binding(rule))
        .map(|rule| &head_of(rule).provenance)
        .collect();
    if let Some(declarations) = &contract.declarations {
        declaration_provenance(declarations, &mut lists);
    }
    lists.into_iter().flatten().cloned().collect()
}

fn declaration_provenance<'a>(declarations: &'a Declarations, lists: &mut Vec<&'a Vec<String>>) {
    let d = declarations;
    if let Some(target) = &d.uml {
        lists.extend(target.entities.iter().map(|item| &item.provenance));
        lists.extend(target.relationships.iter().map(|item| &item.provenance));
        lists.extend(target.scopes.iter().map(|item| &item.provenance));
    }
    lists.push(&d.public_api_provenance);
}
