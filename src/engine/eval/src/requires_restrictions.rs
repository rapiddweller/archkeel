// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! AD-4112: decide an access whose value has several classes, or classes that nobody knows.

use std::collections::{HashMap, HashSet};

use archkeel_contract::{Component, EntityKind, ResolutionKind};
use archkeel_model::{Cause, Model, OwnedImport, Reason, SymbolEdge, SymbolEntity, Symbols};

use super::audit::{entity_module_of, entity_owner, short_name_of, UsesAudit};
use super::evidence;
use super::permission::{check_member_permission, needs_field_grant, requirement_on, Permission};
use crate::requires::requires_aliases::ReexportAliases;

/// What each access of one profile is checked against.
pub(super) struct Restrictions<'a> {
    model: &'a Model,
    symbols: &'a Symbols,
    opaque_types: &'a HashMap<&'a str, Vec<String>>,
    pub(super) aliases: ReexportAliases,
    imports: HashMap<&'a str, Vec<OwnedImport<'a>>>,
    /// The members of each type, with the component that owns the type.
    members: Vec<(&'a SymbolEntity, &'a SymbolEntity, &'a Component)>,
    /// The classes without a list of their members, with the component that owns each.
    unlisted: Vec<(&'a SymbolEntity, &'a Component)>,
    /// The restricted member names for each reader that needed them. `None`: a restricted class has
    /// no list of its members.
    names: HashMap<&'a str, Option<HashSet<&'a str>>>,
    /// The holds of the rule. Each reader states a reason once.
    emitted: HashSet<(&'a str, &'static str)>,
}

impl<'a> Restrictions<'a> {
    pub(super) fn of(
        model: &'a Model,
        symbols: &'a Symbols,
        opaque_types: &'a HashMap<&'a str, Vec<String>>,
    ) -> Self {
        let open = symbols
            .edges()
            .iter()
            .any(|edge| edge.open_member.is_some());
        let recorded = symbols.entities().iter().filter(|_| open);
        let unlisted = symbols.unlisted_classes().filter(|_| open);
        let mut imports: HashMap<_, Vec<_>> = HashMap::new();
        for row in model.observed_crossings() {
            let rows = imports.entry(row.import.source_module()).or_default();
            rows.push(row);
        }
        Self {
            model,
            symbols,
            opaque_types,
            aliases: ReexportAliases::of(model),
            imports,
            members: recorded
                .filter_map(|row| evidence::resolve_member_target(model, symbols, &row.id))
                .collect(),
            unlisted: unlisted
                .filter_map(|id| Some((symbols.get(id)?, entity_owner(model, symbols, id)?)))
                .collect(),
            names: HashMap::new(),
            emitted: HashSet::new(),
        }
    }

    pub(super) fn hold(
        &mut self,
        source: &'a Component,
        reason: &'static str,
        holds: &mut Vec<Reason>,
    ) {
        if self.emitted.insert((source.label().as_text(), reason)) {
            holds.push(Cause::Receipt(reason).into());
        }
    }

    /// An access without one named and recorded target.
    pub(super) fn undecided(
        &mut self,
        rule_id: &str,
        (source, edge): (&'a Component, &SymbolEdge),
        unrecorded: Option<&Component>,
        holds: &mut Vec<Reason>,
        audit: &mut UsesAudit,
    ) {
        if self.grants_each(source, edge, true) {
            return self.record_each(audit, rule_id, source, edge);
        }
        let mut reason = evidence::undecided_access(source, edge, unrecorded.is_some());
        let binding = match &edge.open_member {
            Some(member) => {
                let reader = source.label().as_text();
                if !self.names.contains_key(reader) {
                    let names = self.names(source);
                    self.names.insert(reader, names);
                }
                let names = self.names[reader].as_ref();
                reason = match names.map(|names| names.contains(member.as_str())) {
                    Some(true) => reason,
                    Some(false) => evidence::UNRELATED_NAME,
                    None => evidence::UNLISTED_CLASS,
                };
                reason != evidence::UNRELATED_NAME
            }
            None => edge.exhaustive || binding_access(self.model, edge),
        };
        if binding {
            self.hold(source, reason, holds);
        }
        audit.push_undecided(
            rule_id,
            source,
            unrecorded,
            (&edge.evidence, edge.fact_id.as_deref()),
            reason,
            edge.reason.as_deref(),
        );
    }

    fn permission(
        &self,
        source: &Component,
        (member, owner_entity, owner): (&SymbolEntity, &SymbolEntity, &Component),
    ) -> Permission {
        check_member_permission(
            requirement_on(source, owner),
            member,
            owner_entity,
            owner,
            self.opaque_types,
            &self.aliases,
            (self.model, self.symbols),
        )
    }

    pub(super) fn routed_permission(
        &self,
        source: &Component,
        edge: &SymbolEdge,
        (member, class, owner): (&SymbolEntity, &SymbolEntity, &'a Component),
    ) -> (&'a Component, Permission) {
        // A public route cannot grant a field that the defining component denies.
        let permission = self.permission(source, (member, class, owner));
        if source == owner
            || member.kind != EntityKind::Attribute
            || !matches!(permission, Permission::Allowed)
        {
            return (owner, permission);
        }
        let imports = entity_module_of(self.symbols, &edge.source)
            .and_then(|module| self.imports.get(module));
        let mut selected = None;
        for row in imports.into_iter().flatten() {
            let import = row.import;
            let chain = import.reexport_chain();
            if !import.route_complete() && import.route_withheld().1.contains(&class.name) {
                return (owner, Permission::Ambiguous);
            }
            if chain.last() != Some(&class.name) || !import.symbols_known() {
                continue;
            }
            let Some(name) = import.symbol() else {
                continue;
            };
            let facade = row.target;
            if facade != owner {
                let binding = format!("{}:{name}", import.target_module());
                let Some(grant) = requirement_on(source, facade)
                    .filter(|grant| grant.type_bindings().contains(&binding))
                else {
                    continue;
                };
                let other = grant
                    .type_bindings()
                    .iter()
                    .filter(|port| port.as_str() != binding);
                let other = other.map(|port| port.replacen(':', ".", 1));
                if self.aliases.any_equivalent(other, &class.name) == Some(true) {
                    return (owner, Permission::Ambiguous);
                }
            }
            let route = (facade, chain.first());
            if selected.is_some_and(|earlier| earlier != route) {
                return (owner, Permission::Ambiguous);
            }
            selected = Some(route);
        }
        match selected {
            Some((facade, _)) if facade != owner => {
                (facade, self.permission(source, (member, class, facade)))
            }
            _ => (owner, permission),
        }
    }

    fn allows(
        &self,
        source: &Component,
        found: (&SymbolEntity, &SymbolEntity, &Component),
    ) -> bool {
        matches!(self.permission(source, found), Permission::Allowed)
    }

    fn closes(&self, source: &Component, class: &SymbolEntity, owner: &Component) -> bool {
        needs_field_grant(
            requirement_on(source, owner),
            class,
            owner,
            self.opaque_types,
            &self.aliases,
            self.model,
        ) || source.requires().iter().flatten().any(|grant| {
            let names = grant
                .type_bindings()
                .iter()
                .map(|port| port.replacen(':', ".", 1));
            self.aliases.any_equivalent(names, &class.name) == Some(true)
        })
    }

    /// The member names of each type of another component whose members `source` needs a grant for.
    fn names(&self, source: &Component) -> Option<HashSet<&'a str>> {
        let foreign = || {
            let members = self.members.iter();
            members.filter(|(_, _, owner)| owner.id() != source.id())
        };
        let mut restricted = HashSet::new();
        for &(member, class, owner) in foreign() {
            if !restricted.contains(class.id.as_str())
                && (!self.allows(source, (member, class, owner))
                    || self.closes(source, class, owner))
            {
                restricted.insert(class.id.as_str());
            }
        }
        let unlisted = self.unlisted.iter().any(|(class, owner)| {
            owner.id() != source.id()
                && (restricted.contains(class.id.as_str()) || self.closes(source, class, owner))
        });
        let names = foreign()
            .filter(|(_, class, _)| restricted.contains(class.id.as_str()))
            .map(|(member, _, _)| short_name_of(&member.name));
        (!unlisted).then(|| names.collect())
    }

    /// AD-4112: the value can have several classes, and the list of them is complete. True when the
    /// grants cover the member of each class. A `recorded` candidate needs a declaration.
    pub(super) fn grants_each(
        &self,
        source: &Component,
        edge: &SymbolEdge,
        recorded: bool,
    ) -> bool {
        let (model, symbols) = (self.model, self.symbols);
        edge.exhaustive
            && !edge.candidates.is_empty()
            && edge.candidates.iter().all(|target| {
                symbols.get(target).is_some()
                    && !(recorded
                        && evidence::unrecorded_member(model, symbols, source, target).is_some())
                    && evidence::resolve_member_target(model, symbols, target).is_none_or(|found| {
                        source.id() == found.2.id()
                            || matches!(
                                self.routed_permission(source, edge, found).1,
                                Permission::Allowed
                            )
                    })
            })
    }

    fn record_each(
        &self,
        audit: &mut UsesAudit,
        rule_id: &str,
        source: &Component,
        edge: &SymbolEdge,
    ) {
        let (model, symbols) = (self.model, self.symbols);
        for target in &edge.candidates {
            let found = evidence::resolve_member_target(model, symbols, target).map(
                |found @ (member, class, _)| {
                    (member, class, self.routed_permission(source, edge, found).0)
                },
            );
            match found {
                Some((_, _, owner)) if owner.id() == source.id() => {}
                Some((member, owner_entity, owner)) => audit.record_member(
                    rule_id,
                    model,
                    symbols,
                    &self.aliases,
                    (source, owner),
                    (
                        member,
                        owner_entity,
                        &edge.evidence,
                        edge.fact_id.as_deref(),
                    ),
                ),
                None => audit.record_nonmember(
                    rule_id,
                    model,
                    symbols,
                    &self.aliases,
                    (source, target, edge),
                ),
            }
        }
    }
}

// AD-4112: the name of a member decides an access without known classes. Another access in a static
// profile needs an identified target; partial evidence still holds.
fn binding_access(model: &Model, edge: &SymbolEdge) -> bool {
    !crate::selection::static_structure(model.contract())
        || edge.target.is_some()
        || edge.resolution == ResolutionKind::Partial
}
