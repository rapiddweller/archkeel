// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The whole parsed contract.

use crate::model::{Component, ContractDigest};
use crate::model_declarations::Declarations;
use crate::premises::PremiseName;
use crate::rule::Rule;
use crate::version::ContractVersion;

record!(
    pub(crate),
    /// One parsed contract. Its digest is the SHA-256 of the bytes: the contract identity of a run.
    Contract {
        /// The schema version of the contract.
        version: ContractVersion,
        /// The URL of the JSON schema that the contract names, if any.
        schema: Option<String>,
        /// The components of the contract.
        components: Vec<Component>,
        /// The rules of the contract.
        rules: Vec<Rule>,
        /// The declarations that are not rules.
        declarations: Option<Declarations>,
        /// The digest of the contract file.
        digest: ContractDigest,
        /// The signatures that the marker-6 nodes declare. The Model relates them to the observed signatures.
        #[serde(skip)]
        signatures: Vec<crate::node6_signatures::DeclaredSignature>,
    }
);

/// The names of the premises that `contract` declares, in contract order.
pub fn declared_premises(contract: &Contract) -> Vec<PremiseName> {
    let mut names: Vec<PremiseName> = Vec::new();
    if let Some(declarations) = &contract.declarations {
        for premise in &declarations.premises {
            names.push(premise.name);
        }
    }
    names
}

/// The contract ID of a named premise, if the contract declares it.
pub fn declared_premise_id(contract: &Contract, name: PremiseName) -> Option<&str> {
    contract
        .declarations
        .as_ref()?
        .premises
        .iter()
        .find(|premise| premise.name == name)
        .map(|premise| premise.id.as_text())
}
