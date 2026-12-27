// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The same compiler identities feed both written-site door rules.

use std::collections::BTreeSet;

use archkeel_contract::Component;
use archkeel_facts::door::{Binding, UnresolvedCause, Use};

use crate::graph::DoorInventory;
use crate::ids::ComponentId;
use crate::imports::{Import, OwnedImport};
use crate::model::{owner_of, Model};

/// An owned compiler site with the binding evidence for its route.
pub struct WrittenCrossing<'m> {
    /// The observed import and owners.
    pub owned: OwnedImport<'m>,
    /// The route stated by the compiler.
    pub route: WrittenRoute<'m>,
}

/// Binding evidence for a compiler site, before contract checks.
pub enum WrittenRoute<'m> {
    /// A named entry or module prefix.
    Entry {
        /// The written module.
        module: &'m str,
        /// The written name, absent for a module prefix.
        name: Option<&'m str>,
        /// The site denotes a prefix.
        prefix: bool,
        /// A binding establishes the name, or the site denotes a module.
        resolved: bool,
        /// The compiler exposes the binding.
        exposed: bool,
        /// The selected member, independent of the written binding name.
        member: Option<&'m str>,
    },
    /// An implementation edge separate from the operation's written module.
    Implementation(&'m [Binding]),
    /// An operation at its written module.
    Operation {
        /// The facade stated by the compiler, if any.
        facade: Option<&'m str>,
        /// All bindings of the selected identity in this configuration.
        bindings: &'m [Binding],
        /// No named binding of the selected identity is present at the implementation module.
        through_impl: bool,
        /// Member selected on this owner, independent of its exported names.
        member: Option<&'m str>,
        /// The compiler selected a field on this owner.
        field: bool,
        /// Compiler visibility, independent of the publication route.
        field_public: Option<bool>,
    },
    /// The compiler did not resolve the site.
    Unresolved(UnresolvedCause),
}

impl DoorInventory {
    /// Written sites with an unresolved import.
    pub fn unresolved(&self) -> impl Iterator<Item = (UnresolvedCause, &Import)> {
        let mut seen = BTreeSet::new();
        self.sites()
            .filter_map(|(used, imports)| match used {
                Use::Unresolved(cause) => Some((*cause, imports)),
                _ => None,
            })
            .flat_map(|(cause, imports)| imports.iter().map(move |import| (cause, import)))
            .filter(move |(cause, import)| seen.insert((*cause, import.id())))
    }

    /// Owned import sites and their binding evidence in the selected source domain.
    pub fn owned_sites<'m>(
        &'m self,
        model: &'m Model,
    ) -> impl Iterator<Item = WrittenCrossing<'m>> {
        let components = model.components();
        self.configurations().flat_map(move |(bound, sites)| {
            let unique = Self::unique_binding(bound);
            sites
                .flat_map(move |(used, imports)| imports.iter().map(move |import| (used, import)))
                .filter_map(move |(used, import)| {
                    let from = owner_of(model, import.source_module())?;
                    let to = owner_of(model, import.target_module())?;
                    let route = route(
                        used,
                        import.target_module(),
                        bound,
                        to,
                        |module| owner_of(model, module),
                        &unique,
                    )?;
                    Some(WrittenCrossing {
                        owned: OwnedImport {
                            import,
                            source: components.get(from)?,
                            target: components.get(to)?,
                        },
                        route,
                    })
                })
        })
    }

    /// At least one local written site lacks a unique component at one end.
    pub fn missing_owner(&self, model: &Model) -> bool {
        let mut imports = self
            .sites()
            .filter(|(used, _)| !matches!(used, Use::External { .. }))
            .flat_map(|(_, imports)| imports);
        imports.any(|import| {
            owner_of(model, import.source_module()).is_none()
                || owner_of(model, import.target_module()).is_none()
        })
    }

    /// Written publications and their owners, before contract checks.
    pub fn publications<'m>(
        &'m self,
        model: &'m Model,
    ) -> impl Iterator<Item = (&'m Import, &'m Component, &'m str)> {
        let components = model.components();
        let mut seen = BTreeSet::new();
        self.sites().filter_map(move |(used, imports)| {
            let Use::Publication { name } = used else {
                return None;
            };
            let [import] = imports else {
                return None;
            };
            let module = import.source_module();
            if !seen.insert(import.id()) {
                return None;
            }
            let component = components.get(owner_of(model, module)?)?;
            Some((import, component, name.as_str()))
        })
    }
}

fn route<'m>(
    used: &'m Use,
    at: &str,
    bound: &'m [Binding],
    target: ComponentId,
    owner: impl Fn(&'m str) -> Option<ComponentId>,
    unique: &impl Fn(&Binding) -> bool,
) -> Option<WrittenRoute<'m>> {
    match used {
        Use::Entry {
            module,
            name,
            identity,
            prefix,
            member,
            ..
        } => {
            let matching = DoorInventory::bindings(bound, identity)
                .iter()
                .filter(|entry| {
                    entry.module == *module && Some(entry.name.as_str()) == name.as_deref()
                });
            Some(WrittenRoute::Entry {
                module,
                name: name.as_deref(),
                prefix: *prefix,
                resolved: if member.is_some() {
                    member.as_ref().is_some_and(|name| !name.is_empty())
                        && matching.clone().any(unique)
                } else {
                    name.is_none() || matching.clone().next().is_some()
                },
                exposed: matching.into_iter().any(|entry| entry.exposed),
                member: member.as_deref(),
            })
        }
        Use::Operation {
            module,
            facade,
            owner: identity,
            name,
            callable,
            member,
            field,
            field_public,
            implementation,
            ..
        } => {
            let entries = identity
                .as_deref()
                .map_or(&[][..], |id| DoorInventory::bindings(bound, id));
            // Do not turn malformed member evidence into a type-only use.
            if callable.is_empty()
                || member.as_ref().is_some_and(|name| {
                    name.is_empty()
                        || identity
                            .as_ref()
                            .is_none_or(|id| id.is_empty() || id == callable)
                })
            {
                return Some(WrittenRoute::Unresolved(
                    UnresolvedCause::UnresolvedOperation,
                ));
            }
            if *field
                && (implementation.is_some()
                    || facade.is_some()
                    || !entries.iter().any(|b| b.module == at && b.name == *name)
                    || entries.iter().any(|entry| !unique(entry)))
            {
                return Some(WrittenRoute::Unresolved(
                    UnresolvedCause::UnresolvedOperation,
                ));
            }
            if module.as_deref() != Some(at) {
                (module.as_deref().and_then(owner) != Some(target))
                    .then_some(WrittenRoute::Implementation(entries))
            } else {
                Some(WrittenRoute::Operation {
                    facade: facade.as_deref(),
                    bindings: entries,
                    field: *field,
                    field_public: *field_public,
                    member: member.as_deref(),
                    through_impl: module == implementation
                        && !entries.is_empty()
                        && entries.iter().all(|binding| binding.module != at),
                })
            }
        }
        Use::Unresolved(cause) => Some(WrittenRoute::Unresolved(*cause)),
        Use::External { .. } | Use::Publication { .. } => None,
    }
}

#[cfg(test)]
#[path = "../tests/unit/written_doors_tests.rs"]
mod tests;
