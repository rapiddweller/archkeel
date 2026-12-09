// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The declared signatures of the contract related to the observed entities of the symbol table.
//!
//! The Model only relates: it names, for each declared signature, which observed entity its binding
//! (`module:Name`) points at and whether that entity has a recorded signature. It maps no type and
//! compares nothing; Eval decides a verdict from the pairs.

use archkeel_contract::DeclaredSignature;

use crate::symbols::{Entity, Symbols};

/// What the symbol table holds for the binding of one declared signature.
#[derive(Debug)]
pub enum SignatureRelation<'a> {
    /// The declared signature states no binding: nothing can be related.
    BindingMissing,
    /// The reply has no usable symbol table (none, or one that the reference engine refuses).
    NoSymbolTable,
    /// No defined entity has the qualified name of the binding.
    NoObserved,
    /// Several defined entities have the qualified name: the Model does not choose one.
    Ambiguous(Vec<&'a Entity>),
    /// The one entity has no recorded signature (`signature_complete` is false).
    ObservedIncomplete(&'a Entity),
    /// The one entity and its recorded signature.
    Matched(&'a Entity),
}

/// One declared signature and its relation.
#[derive(Debug)]
pub struct RelatedSignature<'a> {
    /// The declared signature, as the contract tree lists it.
    pub declared: &'a DeclaredSignature,
    /// What the symbol table holds for its binding.
    pub relation: SignatureRelation<'a>,
}

/// Relate each declared signature, in the order given.
pub(crate) fn relate<'a>(
    declared: &'a [DeclaredSignature],
    symbols: Option<&'a Symbols>,
) -> Vec<RelatedSignature<'a>> {
    declared
        .iter()
        .map(|declared| RelatedSignature {
            declared,
            relation: relation_of(declared.binding.as_deref(), symbols),
        })
        .collect()
}

fn relation_of<'a>(binding: Option<&str>, symbols: Option<&'a Symbols>) -> SignatureRelation<'a> {
    let Some(binding) = binding else {
        return SignatureRelation::BindingMissing;
    };
    let Some(symbols) = symbols.filter(|table| table.broken.is_none()) else {
        return SignatureRelation::NoSymbolTable;
    };
    // `module:Name` names the entity `module.Name`; a binding with no module part names it as written.
    let qualified = binding.replacen(':', ".", 1);
    let found: Vec<&Entity> = symbols
        .matching(&qualified)
        .into_iter()
        .map(|index| &symbols.entities[index])
        .filter(|entity| entity.defined)
        .collect();
    match found.as_slice() {
        [] => SignatureRelation::NoObserved,
        [one] if one.signature.is_some() => SignatureRelation::Matched(one),
        [one] => SignatureRelation::ObservedIncomplete(one),
        _ => SignatureRelation::Ambiguous(found),
    }
}

#[cfg(test)]
#[path = "signature_relation_tests.rs"]
mod tests;
