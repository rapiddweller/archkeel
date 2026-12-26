// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The identity of the declared types that a contract names as `component.Name`.
//!
//! A qualified name states a type, not a spelling. The identity comes from the one mapping that
//! Model owns: the `module:Name` binding of the declared type, related to the definition that the
//! collector observed. A name that carries no component keeps the comparison by its final name.

use std::collections::BTreeMap;

use archkeel_contract::{DeclaredTypeKind, EntityKind};
use archkeel_model::{Model, SignatureRelation, SymbolEntity};

/// What a qualified declared type is, as far as the evidence proves it.
#[derive(Clone, Debug)]
pub(crate) enum Identity<'m> {
    /// The one definition that the binding of the declared type names.
    Definition(&'m SymbolEntity),
    /// `package#Name`, the identity that the contract states for a type of a package.
    Package(String),
    /// The evidence does not prove the identity: the cause.
    Unproven(String),
}

impl PartialEq for Identity<'_> {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            // Each definition borrows from Model's symbol table, so the same binding yields the
            // same entity reference.
            (Self::Definition(a), Self::Definition(b)) => std::ptr::eq(*a, *b),
            (Self::Package(a), Self::Package(b)) => a == b,
            (Self::Unproven(a), Self::Unproven(b)) => a == b,
            _ => false,
        }
    }
}

impl Eq for Identity<'_> {}

/// The qualified declared types of one contract, with their identity.
#[derive(Debug, Default)]
pub(crate) struct Names<'m>(BTreeMap<String, Identity<'m>>);

impl<'m> Names<'m> {
    pub(crate) fn of(model: &'m Model) -> Self {
        let mut names = Names::default();
        for spec in model.declared_types() {
            let qualified = format!("{}.{}", spec.component, spec.name);
            let identity = if spec.kind == DeclaredTypeKind::External {
                spec.binding.as_deref().map_or_else(
                    || Identity::Unproven("the external type states no reference".to_owned()),
                    |reference| Identity::Package(reference.replacen(':', "#", 1)),
                )
            } else {
                definition(model, spec.binding.as_deref())
            };
            let held = names.0.entry(qualified).or_insert_with(|| identity.clone());
            if *held != identity {
                *held = Identity::Unproven("the contract declares this type twice".to_owned());
            }
        }
        names
    }

    /// `None` for a name without a component: it keeps the comparison by its final name.
    /// A dotted name that no declared type owns has no identity to prove.
    pub(crate) fn identity(&self, name: &str) -> Option<Identity<'m>> {
        match self.0.get(name) {
            Some(identity) => Some(identity.clone()),
            None if name.contains('.') => Some(Identity::Unproven(
                "the qualified name names no declared type".to_owned(),
            )),
            None => None,
        }
    }

    #[cfg(test)]
    pub(crate) fn with(mut self, name: &str, identity: Identity<'m>) -> Self {
        self.0.insert(name.to_owned(), identity);
        self
    }
}

fn definition<'m>(model: &'m Model, binding: Option<&str>) -> Identity<'m> {
    let unproven = |cause: &str| Identity::Unproven(cause.to_owned());
    match model.related_declaration(binding) {
        SignatureRelation::Matched(entity) | SignatureRelation::ObservedIncomplete(entity) => {
            match entity.kind {
                EntityKind::Class
                | EntityKind::Interface
                | EntityKind::Enum
                | EntityKind::Mixin
                | EntityKind::TypeAlias
                    if entity.defined =>
                {
                    Identity::Definition(entity)
                }
                _ => unproven("the binding of the declared type names no type definition"),
            }
        }
        SignatureRelation::UnprovenBinding { cause, .. } => {
            Identity::Unproven(format!("the binding is not proven: {}", cause.as_str()))
        }
        SignatureRelation::Ambiguous(_) => unproven("the binding names several definitions"),
        SignatureRelation::BindingMissing => unproven("the declared type states no binding"),
        SignatureRelation::NoSymbolTable(missing) => Identity::Unproven(missing.to_string()),
        SignatureRelation::NoObserved { .. } => unproven("no observed definition has the binding"),
    }
}
