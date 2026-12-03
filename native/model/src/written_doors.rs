// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The same compiler identities feed both written-site door rules.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_contract::{Component, Rule};
use archkeel_facts::door::{Binding, UnresolvedCause, Use};

use crate::causes::Cause;
use crate::causes_interface::{HeldImport, InterfaceGap};
use crate::direction_types::{Crossing, Judged, Publication};
use crate::graph::DoorInventory;
use crate::ids::ComponentId;
use crate::imports::Import;
use crate::model::Model;
use crate::ownership::{in_scope, owner_of};
use crate::reason::Reason;

/// The policy is the only difference between the two consumers of a written site.
pub(crate) enum Policy {
    Requires,
    Interface,
}

impl DoorInventory {
    pub(crate) fn unresolved(&self) -> impl Iterator<Item = (UnresolvedCause, &Import)> {
        self.sites()
            .filter_map(|(used, imports)| match used {
                Use::Unresolved(cause) => Some((*cause, imports)),
                _ => None,
            })
            .flat_map(|(cause, imports)| imports.iter().map(move |import| (cause, import)))
    }

    pub(crate) fn crossings<'m>(&'m self, model: &'m Model, policy: Policy) -> Vec<Crossing<'m>> {
        let components = model.components();
        let mut found = Vec::new();
        let mut seen = BTreeSet::new();
        let mut first = |site: &Crossing<'m>| {
            seen.insert((
                site.import.id(),
                site.judged == Judged::Pass,
                site.judged == Judged::Fail,
                site.written_cause,
            ))
        };
        let mut owners = BTreeMap::<&str, Option<ComponentId>>::new();
        let mut owner = |module: &'m str| {
            *owners
                .entry(module)
                .or_insert_with(|| owner_of(components, module))
        };
        for (bound, sites) in self.configurations() {
            let mut bindings = BTreeMap::<&str, Vec<&Binding>>::new();
            for binding in bound {
                bindings.entry(&binding.identity).or_default().push(binding);
            }
            let sites =
                sites.flat_map(|(used, imports)| imports.iter().map(move |import| (used, import)));
            for (used, import) in sites.filter(|(_, import)| model.selects(import.source_module()))
            {
                found.extend(
                    policy
                        .crossing(model, used, import, &bindings, &mut owner)
                        .filter(&mut first),
                );
            }
        }
        found
    }

    pub(crate) fn missing_owner(&self, model: &Model) -> bool {
        let components = model.components();
        let imports = self
            .sites()
            .filter(|(used, _)| !matches!(used, Use::External { .. }))
            .flat_map(|(_, imports)| imports);
        imports
            .filter(|import| model.selects(import.source_module()))
            .any(|import| {
                owner_of(components, import.source_module()).is_none()
                    || owner_of(components, import.target_module()).is_none()
            })
    }

    pub(crate) fn publications<'m>(&'m self, model: &'m Model) -> Vec<Publication<'m>> {
        let components = model.components();
        let mut seen = BTreeSet::new();
        self.sites()
            .filter_map(|(used, imports)| {
                let Use::Publication { name } = used else {
                    return None;
                };
                let [import] = imports else {
                    return None;
                };
                let module = import.source_module();
                if !model.selects(module) || !seen.insert(import.id()) {
                    return None;
                }
                let component = components.get(owner_of(components, module)?)?;
                let listed = component.public().as_ref()?.iter().any(|entry| {
                    let entry = entry.as_text();
                    entry == module || entry.split_once(':') == Some((module, name.as_str()))
                });
                let judged = if listed { Judged::Pass } else { Judged::Fail };
                Some(Publication {
                    import,
                    component,
                    name,
                    judged,
                })
            })
            .collect()
    }
}

/// AD-2260 rule 4: an absent or empty `public` list publishes nothing.
pub(crate) fn publishes_nothing(component: &Component) -> bool {
    component.public().iter().flatten().next().is_none()
}

/// Check the written site receipt of a compiled Rust door rule.
pub(crate) fn written_receipt(model: &Model, rule: &Rule) -> Result<(), Reason> {
    let policy = match rule {
        Rule::CompleteRequires(_) => Some(Policy::Requires),
        Rule::InterfaceBoundary(_) => Some(Policy::Interface),
        Rule::ForbiddenDependency(_)
        | Rule::LayerOrder(_)
        | Rule::SiblingIsolation(_)
        | Rule::ExternalDependencyScope(_)
        | Rule::CompleteExternalScope(_)
        | Rule::UnusedPublic(_)
        | Rule::NoComponentCycles(_) => None,
        _ => return Ok(()),
    };
    if model.graph().written_doors().is_none()
        && (!model.graph().observed().analysis.written_sites_required
            || model.graph().settings().producer() != crate::settings::Producer::Trusted)
    {
        return Ok(());
    }
    let Some(doors) = model.graph().written_doors() else {
        return Err(Reason::NotComplete(Cause::Receipt(
            "Missing Rust written site coverage",
        )));
    };
    if let Some(archkeel_facts::door::Unavailability::Failed { cause }) = doors.unavailable() {
        return Err(Reason::NotComplete(Cause::FactsFailed(cause)));
    }
    if !doors.complete() {
        return Err(Reason::NotComplete(Cause::Receipt(
            "Missing Rust written site coverage",
        )));
    }
    let Some(policy) = policy else {
        return dependency_receipt(doors, model, rule);
    };
    if doors.missing_owner(model) {
        return Err(Reason::NotComplete(Cause::Receipt(
            "A written Rust site names a module that no component owns",
        )));
    }
    let interface = matches!(policy, Policy::Interface);
    let unresolved: Vec<_> = doors
        .crossings(model, policy)
        .into_iter()
        .filter(|site| site.judged == Judged::Undecided)
        .map(|site| HeldImport {
            gap: InterfaceGap::UnreadBinding,
            source: site.import.source_module().to_owned(),
            target: site.import.target_module().to_owned(),
            name: site.import.symbol().map(str::to_owned),
            cause: None,
            written_cause: site.written_cause,
            site_id: (site.written_cause == Some(UnresolvedCause::UnlocatedSpan))
                .then(|| site.import.id().to_owned()),
            evidence: site.import.evidence().to_vec(),
        })
        .collect();
    if !unresolved.is_empty() {
        return Err(Reason::NotComplete(Cause::WrittenSites(unresolved)));
    }
    if interface && !model.graph().module_rows().any(|(id, _)| model.holds(id)) {
        return Err(Reason::NoSubjects);
    }
    Ok(())
}

fn dependency_receipt(doors: &DoorInventory, model: &Model, rule: &Rule) -> Result<(), Reason> {
    unresolved_receipt(doors, |source| {
        model.selects(source)
            && match rule {
                Rule::ForbiddenDependency(rule) if !*rule.indirect() => {
                    crate::selection::dependency_sides(rule, model.contract().components())[0]
                        .matches(source)
                }
                Rule::SiblingIsolation(rule) => rule
                    .members()
                    .iter()
                    .any(|member| in_scope(source, member.as_text())),
                Rule::CompleteExternalScope(rule) => in_scope(source, rule.source().as_text()),
                _ => true,
            }
    })
}

pub(crate) fn unresolved_receipt(
    doors: &DoorInventory,
    reads: impl Fn(&str) -> bool,
) -> Result<(), Reason> {
    let mut seen = BTreeSet::new();
    let unresolved: Vec<_> = doors
        .unresolved()
        .filter(|(cause, import)| {
            reads(import.source_module()) && seen.insert((*cause, import.id()))
        })
        .map(|(cause, import)| HeldImport {
            gap: InterfaceGap::UnreadBinding,
            source: import.source_module().to_owned(),
            target: import.target_module().to_owned(),
            name: None,
            cause: None,
            written_cause: Some(cause),
            site_id: (cause == UnresolvedCause::UnlocatedSpan).then(|| import.id().to_owned()),
            evidence: import.evidence().to_vec(),
        })
        .collect();
    if unresolved.is_empty() {
        Ok(())
    } else {
        Err(Reason::NotComplete(Cause::WrittenSites(unresolved)))
    }
}

/// An operation reached through the impl block that holds its method, with no published binding at that module.
fn through_impl(used: &Use, bindings: &BTreeMap<&str, Vec<&Binding>>) -> bool {
    match used {
        Use::Operation {
            module: Some(module),
            implementation: Some(implementation),
            owner: Some(identity),
            ..
        } if module == implementation => bindings
            .get(identity.as_str())
            .is_some_and(|entries| entries.iter().all(|binding| binding.module != *module)),
        _ => false,
    }
}

impl Policy {
    fn crossing<'m>(
        &self,
        model: &'m Model,
        used: &'m Use,
        import: &'m Import,
        bindings: &BTreeMap<&str, Vec<&Binding>>,
        owner: &mut impl FnMut(&'m str) -> Option<ComponentId>,
    ) -> Option<Crossing<'m>> {
        let from = owner(import.source_module())?;
        let to = owner(import.target_module())?;
        let components = model.components();
        let (source, target) = (components.get(from)?, components.get(to)?);
        let through_impl = through_impl(used, bindings);
        if !matches!(used, Use::Unresolved(_))
            && from == to
            && !(through_impl && matches!(self, Self::Interface))
        {
            return None;
        }
        let unpublished = matches!(self, Self::Interface)
            && matches!(used, Use::Entry { .. } | Use::Operation { .. })
            && publishes_nothing(target);
        let (resolved, allowed) = match used {
            Use::Entry { .. } => self.entry_use(source, target, used, bindings),
            Use::Operation { .. } => {
                let inputs = (model, source, target, import);
                (
                    true,
                    self.operation_use(inputs, used, bindings, through_impl, to, owner)?,
                )
            }
            Use::Unresolved(_) => (false, false),
            Use::External { .. } | Use::Publication { .. } => return None,
        };
        let judged = match (resolved || unpublished, allowed && !unpublished) {
            (false, _) => Judged::Undecided,
            (true, true) => Judged::Pass,
            (true, false) => Judged::Fail,
        };
        Some(Crossing {
            import,
            source,
            target,
            judged,
            written_cause: match used {
                Use::Unresolved(cause) => Some(*cause),
                _ => None,
            },
        })
    }

    /// Whether the written entry names a bound item, and whether the policy lets the caller use it.
    fn entry_use(
        &self,
        source: &Component,
        target: &Component,
        used: &Use,
        bindings: &BTreeMap<&str, Vec<&Binding>>,
    ) -> (bool, bool) {
        let Use::Entry {
            module,
            name,
            identity,
            prefix,
            ..
        } = used
        else {
            return (true, false);
        };
        let entries = bindings.get(identity.as_str()).into_iter().flatten();
        let matching = entries.filter(|entry| {
            entry.module == *module && Some(entry.name.as_str()) == name.as_deref()
        });
        let resolved = name.is_none() || matching.clone().next().is_some();
        let allowed = self.path(
            source,
            target,
            module,
            name.as_deref(),
            *prefix,
            matching.into_iter().any(|entry| entry.exposed),
        );
        (resolved, allowed)
    }

    /// Whether the policy lets the caller use the operation. `None`: the owner is the target component itself.
    fn operation_use<'m>(
        &self,
        (model, source, target, import): (&Model, &Component, &Component, &Import),
        used: &'m Use,
        bindings: &BTreeMap<&str, Vec<&Binding>>,
        through_impl: bool,
        to: ComponentId,
        owner: &mut impl FnMut(&'m str) -> Option<ComponentId>,
    ) -> Option<bool> {
        let Use::Operation {
            module,
            facade,
            owner: identity,
            ..
        } = used
        else {
            return Some(false);
        };
        let entries = identity
            .as_deref()
            .and_then(|identity| bindings.get(identity))
            .map_or(&[][..], Vec::as_slice);
        let at = import.target_module();
        if module.as_deref() != Some(at) {
            let other = module.as_deref().and_then(owner);
            return if other == Some(to) {
                None
            } else {
                Some(self.implementation(source, target, at, entries))
            };
        }
        if through_impl && matches!(self, Self::Requires) {
            return Some(self.implementation(source, target, at, entries));
        }
        let facade = facade.as_deref();
        Some(self.operation(model, source, target, facade, entries, through_impl))
    }

    pub(crate) fn path(
        &self,
        caller: &Component,
        provider: &Component,
        module: &str,
        name: Option<&str>,
        prefix: bool,
        exposed: bool,
    ) -> bool {
        let matches = |entry: &str, module_scope: bool| match entry.split_once(':') {
            Some((at, promised)) => {
                at == module && (name == Some(promised) || prefix && name.is_none())
            }
            None => {
                let describes = if module_scope {
                    in_scope(module, entry)
                } else {
                    module == entry
                };
                describes && (name.is_none() || exposed)
            }
        };
        match self {
            Self::Interface => provider
                .public()
                .iter()
                .flatten()
                .any(|entry| matches(entry.as_text(), false)),
            Self::Requires => caller
                .requires()
                .iter()
                .flatten()
                .filter(|entry| entry.component() == provider.label())
                .any(|entry| {
                    entry.through().is_empty()
                        || entry
                            .through()
                            .iter()
                            .any(|port| matches(port.as_text(), true))
                }),
        }
    }

    fn implementation(
        &self,
        caller: &Component,
        provider: &Component,
        module: &str,
        entries: &[&Binding],
    ) -> bool {
        self.path(caller, provider, module, None, false, false)
            || entries
                .iter()
                .filter(|binding| binding.module == module)
                .any(|binding| {
                    self.path(
                        caller,
                        provider,
                        module,
                        Some(&binding.name),
                        false,
                        binding.exposed,
                    )
                })
    }

    fn operation(
        &self,
        model: &Model,
        caller: &Component,
        provider: &Component,
        facade: Option<&str>,
        bindings: &[&Binding],
        through_impl: bool,
    ) -> bool {
        let owner = |binding: &Binding| {
            owner_of(model.components(), &binding.module).and_then(|id| model.components().get(id))
        };
        let permits = |policy: &Self, publisher: &Component, binding: &Binding| {
            policy.path(
                caller,
                publisher,
                &binding.module,
                Some(&binding.name),
                false,
                binding.exposed,
            )
        };
        match self {
            Self::Interface => bindings.iter().copied().any(|binding| {
                owner(binding).is_some_and(|publisher| {
                    (publisher == provider || facade == Some(&binding.module) || through_impl)
                        && (through_impl && publisher.public().is_none()
                            || permits(self, publisher, binding))
                })
            }),
            Self::Requires => {
                let needs = || caller.requires().iter().flatten();
                needs().any(|entry| {
                    entry.component() == provider.label() && entry.through().is_empty()
                }) || bindings
                    .iter()
                    .copied()
                    .filter_map(|binding| Some((owner(binding)?, binding)))
                    .any(|(publisher, binding)| {
                        (publisher == provider || permits(&Self::Interface, publisher, binding))
                            && permits(self, publisher, binding)
                    })
            }
        }
    }
}

#[cfg(test)]
#[path = "written_doors_tests.rs"]
mod tests;
