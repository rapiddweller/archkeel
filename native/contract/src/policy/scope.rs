// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! What the tree reads from one contract: its record IDs, its provenance paths, the declarations
//! that an inside must not hold, and the copy with IDs in the scope of a parent.

use std::collections::BTreeSet;

use crate::document::Contract;
use crate::model::RuleHead;
use crate::model_declarations::Declarations;
use crate::rule::Rule;

/// The key of a component in the scope of its parent.
pub(crate) fn scope_key(parent: &str, label: &str) -> String {
    if parent.is_empty() {
        label.to_owned()
    } else {
        format!("{parent}:{label}")
    }
}

fn head(rule: &Rule) -> &RuleHead {
    crate::rule::head_of(rule)
}

/// Each repository path that the contract cites. The core
/// reads and binds each of these files (AD-466).
pub fn provenance_paths(contract: &Contract) -> BTreeSet<String> {
    let mut lists: Vec<&Vec<String>> = contract.components.iter().map(|c| &c.provenance).collect();
    lists.extend(contract.rules.iter().map(|rule| &head(rule).provenance));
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
