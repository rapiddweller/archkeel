// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! AD-4112: decide an access whose value has several classes, or classes that nobody knows.

use std::collections::{HashMap, HashSet};

use archkeel_contract::{Component, EntityKind, ResolutionKind};
use archkeel_model::{Cause, Model, Reason, SymbolEdge, SymbolEntity, Symbols};

use super::audit::{short_name_of, UsesAudit};
use super::{check_member_permission, evidence, requirement_on, Permission};
use crate::requires::requires_aliases::ReexportAliases;

/// What each access of one profile is checked against.
pub(super) struct Restrictions<'a> {
    model: &'a Model,
    symbols: &'a Symbols,
    opaque_types: &'a HashMap<&'a str, Vec<String>>,
    pub(super) aliases: ReexportAliases,
    /// The members of each type, with the component that owns the type.
    members: Vec<(&'a SymbolEntity, &'a SymbolEntity, &'a Component)>,
    /// The restricted member names for each reader that needed them.
    names: HashMap<&'a str, HashSet<&'a str>>,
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
        Self {
            model,
            symbols,
            opaque_types,
            aliases: ReexportAliases::of(model),
            members: recorded
                .filter_map(|row| evidence::resolve_member_target(model, symbols, &row.id))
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
        if self.grants_each(source, edge) {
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
                let restricted = self.names[reader].contains(member.as_str());
                if !restricted {
                    reason = evidence::UNRELATED_NAME;
                }
                restricted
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

    pub(super) fn permission(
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

    /// The member names of each type of another component whose members `source` needs a grant for.
    fn names(&self, source: &Component) -> HashSet<&'a str> {
        let foreign = || {
            let members = self.members.iter();
            members.filter(|(_, _, owner)| owner.id() != source.id())
        };
        let kept = |found: (&SymbolEntity, _, _)| {
            !matches!(self.permission(source, found), Permission::Allowed)
        };
        let mut restricted = HashSet::new();
        for &(member, class, owner) in foreign() {
            // A class is restricted too when the grants name each member that it has today.
            let mut unlisted = member.clone();
            unlisted.name = format!("{}.", class.name);
            unlisted.kind = EntityKind::Attribute;
            if !restricted.contains(class.id.as_str())
                && (kept((member, class, owner)) || kept((&unlisted, class, owner)))
            {
                restricted.insert(class.id.as_str());
            }
        }
        foreign()
            .filter(|(_, class, _)| restricted.contains(class.id.as_str()))
            .map(|(member, _, _)| short_name_of(&member.name))
            .collect()
    }

    /// AD-4112: the value can have several classes, and the list of them is complete. True when the
    /// grants cover the member of each class.
    fn grants_each(&self, source: &Component, edge: &SymbolEdge) -> bool {
        let (model, symbols) = (self.model, self.symbols);
        edge.exhaustive
            && !edge.candidates.is_empty()
            && edge.candidates.iter().all(|target| {
                evidence::unrecorded_member(model, symbols, source, target).is_none()
                    && evidence::resolve_member_target(model, symbols, target).is_none_or(|found| {
                        source.id() == found.2.id()
                            || matches!(self.permission(source, found), Permission::Allowed)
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
            match evidence::resolve_member_target(model, symbols, target) {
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
