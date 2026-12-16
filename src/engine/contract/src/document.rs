// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The whole parsed contract.

use crate::effect::{construct_effect, ContractMode, RuleEffect};
use crate::grammar::declarations::{DeclaredConstant, DeclaredTypeSpec};
use crate::grammar::signatures::DeclaredSignature;
use crate::model::{Component, ContractDigest};
use crate::model_declarations::Declarations;
use crate::premises::PremiseName;
use crate::rule::{is_binding, Rule};

/// Whether the contract requests automatic or written observations, even without a model.
pub fn requests_observations(contract: &Contract) -> bool {
    construct_effect(contract.contract_mode) == Some(RuleEffect::Warn)
        || contract.rules.iter().any(|rule| !is_binding(rule))
}

record!(
    pub(crate),
    /// One parsed contract. Its digest is the SHA-256 of the bytes: the contract identity of a run.
    Contract {
        /// The components of the contract.
        components: Vec<Component>,
        /// The mode selected at the root of the contract tree.
        #[serde(skip_serializing_if = "Option::is_none")]
        contract_mode: Option<ContractMode>,
        /// The rules of the contract.
        rules: Vec<Rule>,
        /// The declarations that are not rules.
        declarations: Option<Declarations>,
        /// The digest of the contract file.
        digest: ContractDigest,
        /// The signatures that the marker-6 nodes declare. The Model relates them to the observed signatures.
        #[serde(skip)]
        signatures: Vec<DeclaredSignature>,
        /// The data types that the marker-6 nodes declare, projected for Eval.
        #[serde(skip)]
        declared_types: Vec<DeclaredTypeSpec>,
        /// The constants that the marker-6 nodes declare, projected for Eval.
        #[serde(skip)]
        declared_constants: Vec<DeclaredConstant>,
    }
);

impl Contract {
    fn conformity_rules(&self) -> impl Iterator<Item = &Rule> {
        self.rules
            .iter()
            .filter(|rule| matches!(rule, Rule::SignatureConformity(_)))
    }

    /// Only a binding declaration can replace the default or discharge a hold.
    pub fn declares_conformity(&self) -> bool {
        self.conformity_rules().any(is_binding)
    }

    /// True when the scan needs symbols to check a rule or an active declaration.
    pub fn needs_conformity(&self) -> bool {
        self.conformity_rules().next().is_some() || self.automatic_conformity()
    }

    fn automatic_conformity(&self) -> bool {
        if self.contract_mode == Some(ContractMode::StaticStructure) {
            return false;
        }
        !self.signatures.is_empty()
            || self
                .declared_types
                .iter()
                .any(DeclaredTypeSpec::checks_members)
            || self
                .declared_constants
                .iter()
                .any(|item| item.lifecycle.is_none())
    }

    /// The built-in declaration check. A binding authored rule supplies its own identity instead.
    pub fn default_conformity(&self) -> Option<Rule> {
        use crate::model::{DecidedBy, ItemId, RuleHead, SignatureConformity};
        if self.declares_conformity() || !self.automatic_conformity() {
            return None;
        }
        Some(Rule::SignatureConformity(SignatureConformity {
            head: RuleHead {
                effect: None,
                id: ItemId(crate::fixed_runtime_load::S8_POLICY.to_owned()),
                rationale: "Check active declarations against measured source.".to_owned(),
                provenance: Vec::new(),
                decided_by: DecidedBy::Architect,
            },
        }))
    }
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
