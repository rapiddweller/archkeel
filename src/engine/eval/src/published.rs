// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! `unused_public`: the public items of the modules and the users of each one (AD-670).
//!
//! An item is a module-level symbol that the collector states as declared public. Another
//! component uses it when one of its imports names the item: by the item's own name in its
//! module, or by a route hop of that name (AD-604). The binary or another target of the same
//! package counts too (AD-622). The model counts only a use that the facts prove.
//!
//! These observations can prevent eval from establishing that an item has no user:
//! - a glob, a whole-module import or a macro body of another component that can take the item
//!   without its name (the module of the item is open, or an open module takes the item);
//! - an import of another component with the name of the item whose route is not proven;
//! - an incomplete Rust route when an observed binding renames the item;
//! - a type (a class, an alias or a macro) in a language whose public signatures need public
//!   types: a signature of a used item may need it, and no collector states resolved signature
//!   types. Where the visibility is a name convention, such a type is judged by its name like any
//!   other item (owner decision).
//!
//! An unused name requires both an observed item and sufficient evidence about its users.

use std::collections::{HashMap, HashSet};

use archkeel_contract::{PublicItemKind, Rule, UnusedPublic};

use archkeel_model::{in_scope, owner_of, Hygiene, Import, Model, PublicItem, Reason};

/// Read the recorded names of the route, with the original path used by the item index.
pub(super) fn named_route(import: &Import) -> impl Iterator<Item = (&str, &str, &str)> {
    import.reexport_chain().iter().filter_map(|path| {
        let (module, name) = path.rsplit_once('.')?;
        Some((path.as_str(), module, name))
    })
}

/// What the model observed about a public item with no proven user.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unused<'a> {
    /// No observed user or unresolved route to this item.
    NoObservedUser,
    /// No proven user, but a use may exist that the facts do not show.
    Undecided(&'static str),
    /// A crossing may use this item under another name.
    UnprovenRoute(&'a Import),
}

#[derive(Default)]
pub(crate) struct PublicUse<'m> {
    pub(crate) unused: Vec<(&'m PublicItem, Unused<'m>)>,
    pub(crate) stated_users: Vec<&'m PublicItem>,
}

pub(crate) struct PairReads<'m>(Option<HashSet<(&'m str, &'m str)>>);

impl PairReads<'_> {
    pub(crate) fn reads(&self, observed: bool, dispatch: bool, pair: (&str, &str)) -> bool {
        !(observed
            && self
                .0
                .as_ref()
                .is_some_and(|selected| dispatch || selected.contains(&pair)))
    }
}

/// An observed pair can add a user. It cannot remove a proven user or add a public item.
pub(crate) fn reads_pair<'m>(
    model: &'m Model,
    rule: &Rule,
    no_unproved_user: bool,
    has_observed_dispatch: bool,
) -> PairReads<'m> {
    let graph = model.graph();
    let mut selected = HashSet::new();
    let users_proven = match rule {
        Rule::UnusedPublic(_) if graph.published().is_some() => {
            for doors in crate::limits::rule_evidence(model, rule)
                .into_iter()
                .filter_map(archkeel_model::Graph::written_doors)
            {
                selected.extend(doors.selected_pairs());
            }
            (!selected.is_empty() || has_observed_dispatch) && no_unproved_user
        }
        _ => false,
    };
    PairReads(users_proven.then_some(selected))
}

/// Use the same user decision for findings, premises and pair coverage.
pub(crate) fn judge<'m>(
    model: &'m Model,
    rule: &UnusedPublic,
    scope: &crate::proof::Scope,
) -> PublicUse<'m> {
    let Some(items) = model.graph().published() else {
        return PublicUse::default();
    };
    let users = Users::of(model);
    let incomplete_users: HashSet<_> = model
        .graph()
        .evidence_all()
        .into_iter()
        .filter(|graph| {
            crate::written_coverage::profile_gap(graph).is_some()
                || graph.written_doors().is_some_and(|doors| {
                    doors.unavailable().is_some()
                        || doors
                            .unresolved()
                            .any(|(cause, site)| !scope.measured_callback(model, cause, site))
                })
        })
        .map(|graph| graph.settings().profile_name())
        .collect();
    let exempt: HashSet<&str> = rule
        .external_users()
        .iter()
        .map(|u| u.symbol().as_str())
        .collect();
    let mut result = PublicUse::default();
    for item in items.iter().filter(|item| selects(model, rule, item)) {
        if !item.console_scripts.is_empty() {
            continue;
        }
        // Scope profile-specific signature and written-site uncertainty to the item's own profile
        // so Rust written-site gaps or signature-type requirements do not hold Python items.
        let signatures = model
            .graph()
            .analysis_of(&item.module)
            .is_some_and(|analysis| analysis.signatures_need_public_types);
        let incomplete = model
            .graph()
            .evidence_of(&item.module)
            .is_some_and(|graph| incomplete_users.contains(graph.settings().profile_name()));
        let Some(unused) = users.judge(
            item,
            model.graph().renamed(&item.name),
            signatures,
            incomplete,
        ) else {
            continue;
        };
        if exempt.contains(format!("{}:{}", item.module, item.name).as_str()) {
            result.stated_users.push(item);
        } else {
            result.unused.push((item, unused));
        }
    }
    result
}

fn selects(model: &Model, rule: &UnusedPublic, item: &PublicItem) -> bool {
    let kinds = rule.item_kinds();
    in_scope(&item.module, rule.source().as_text())
        && (!interface_by_contract(model, &item.module) || listed(model, item))
        // An item whose name is unread can have any kind (AD-718).
        && (kinds.is_empty()
            || kinds.contains(&item.kind)
            || (!item.named && item.kind == PublicItemKind::DynamicBinding))
}

/// A language whose visibility is a naming convention takes its interface from the `public`
/// lists of the contract (AD-2404): the name alone says nothing about a component boundary.
/// Rust and TypeScript keep the language's own visibility until their collectors state
/// declarations from the compiler.
fn interface_by_contract(model: &Model, module: &str) -> bool {
    model
        .graph()
        .analysis_of(module)
        .is_some_and(|analysis| analysis.public_symbols && !analysis.signatures_need_public_types)
}

/// The `public` list of the component that owns the item names the item or its module.
fn listed(model: &Model, item: &PublicItem) -> bool {
    owner_of(model, &item.module)
        .and_then(|owner| model.component_by_id(owner))
        .is_some_and(|component| {
            crate::crossing::published_path(component, &item.module, Some(&item.name), false, true)
        })
}

/// Each published item in scope that the collector did not state.
pub(crate) fn receipt(model: &Model, rule: &UnusedPublic) -> Vec<Reason> {
    let by_contract = model
        .graph()
        .evidence_under(rule.source().as_text())
        .iter()
        .all(|graph| {
            let analysis = graph.observed().analysis();
            analysis.public_symbols && !analysis.signatures_need_public_types
        });
    let Some(items) = model.graph().published().filter(|_| by_contract) else {
        return Vec::new();
    };
    let entries = model
        .contract()
        .components()
        .iter()
        .flat_map(|component| component.public().iter().flatten());
    let mut holds = Vec::new();
    for entry in entries {
        let text = entry.as_text();
        let (module, name) = text
            .split_once(':')
            .map_or((text, None), |(module, name)| (module, Some(name)));
        let stated = match name {
            Some(name) => items.iter().any(|i| i.module == module && i.name == name),
            None => model
                .graph()
                .module_rows()
                .any(|(_, row)| row.name() == module),
        };
        if in_scope(module, rule.source().as_text()) && !stated {
            holds.push(Reason::Hygiene(Hygiene::new(
                archkeel_facts::reason::GapKind::UnusedPublicMissingItem,
                format!("the collector did not state the listed item {text}"),
            )));
        }
    }
    holds
}

/// The uses that cross a component, read once for all items of a rule.
struct Users<'a> {
    /// Each `module.name` that an import of another component names.
    named: HashSet<String>,
    /// The modules whose names another component may take without naming them: the target of a
    /// glob, of a whole-module import whose names the collector does not know, or of a macro
    /// body, and each module that such a module takes in by a glob.
    open: HashSet<String>,
    /// Each `module.name` that an open module takes by name: a use through the open module may
    /// reach it.
    reached: HashSet<String>,
    /// Each name that an import of another component names through a route it does not prove.
    unproven: HashSet<String>,
    /// A Rust route without an end can reach an item under its original name.
    unproven_rename: Option<&'a Import>,
}

impl<'a> Users<'a> {
    fn of(model: &'a Model) -> Self {
        let mut owners = HashMap::new();
        let mut owner = |module: &str| {
            *owners
                .entry(module.to_owned())
                .or_insert_with(|| owner_of(model, module))
        };
        let mut crossing = |source: &str, target: &str| {
            let from = owner(source);
            from.is_none() || from != owner(target)
        };
        let mut users = Users::default_sets();
        // AD-604: a profile that writes each use through a whole-module import as a record of
        // its own binds no name with that import.
        let imports = model.graph().imports();
        for import in imports {
            let target = import.target_module();
            if !(crossing(import.source_module(), target) || import.other_crate()) {
                continue;
            }
            let namespace_uses = model
                .graph()
                .analysis_of(import.source_module())
                .is_some_and(|analysis| analysis.namespace_uses);
            users.note(import, namespace_uses);
        }
        for (source, target) in model.graph().macro_bodies() {
            if crossing(source, target) {
                users.open.insert(target.clone());
            }
        }
        for (import, binding, _, operation) in model.graph().written_named_uses() {
            let target = import.target_module();
            if operation || target != binding.module || import.symbol() != Some(&binding.name) {
                continue;
            }
            let (Some(from), Some(to), Some(name)) = (
                owner(import.source_module()),
                owner(target),
                import.symbol(),
            ) else {
                continue;
            };
            if from != to {
                users.named.insert(format!("{target}.{name}"));
            }
        }
        for (import, module, name) in model
            .graph()
            .written_door_sets()
            .flat_map(archkeel_model::DoorInventory::reexport_users)
        {
            if owner(import.source_module()) != owner(module) || import.other_crate() {
                users.named.insert(format!("{module}.{name}"));
            }
        }
        users.close(imports);
        users
    }

    /// Record the use that one import makes of its target.
    fn note(&mut self, import: &'a Import, namespace_uses: bool) {
        let target = import.target_module();
        match import.symbol() {
            Some("*") => drop(self.open.insert(target.to_owned())),
            None if !namespace_uses => drop(self.open.insert(target.to_owned())),
            // A module `P.x` and an item `x` of `P` share a name in two namespaces, and a
            // whole-module import of `P.x` may name the item too (`mod reply; pub fn reply`).
            None => drop(self.reached.insert(target.to_owned())),
            Some(name) => {
                self.named.insert(format!("{target}.{name}"));
                self.named
                    .extend(named_route(import).map(|(path, ..)| path.to_owned()));
                if !import.route_complete() || !import.symbols_known() {
                    self.unproven.insert(name.to_owned());
                }
                if import.incomplete_item_route() {
                    self.unproven_rename.get_or_insert(import);
                }
            }
        }
    }

    /// The module that an import of an open module opens, or none when the import names an item
    /// (which it reaches instead).
    fn follow(&mut self, import: &Import) -> Option<String> {
        let target = import.target_module();
        match import.symbol() {
            Some("*") | None => (!self.open.contains(target)).then(|| target.to_owned()),
            Some(name) => {
                self.reached.insert(format!("{target}.{name}"));
                self.reached
                    .extend(named_route(import).map(|(path, ..)| path.to_owned()));
                None
            }
        }
    }

    fn default_sets() -> Self {
        Users {
            named: HashSet::new(),
            open: HashSet::new(),
            reached: HashSet::new(),
            unproven: HashSet::new(),
            unproven_rename: None,
        }
    }

    /// Follow each import of an open module: a glob opens its target, a name is reached.
    fn close(&mut self, imports: &[Import]) {
        loop {
            let mut added = Vec::new();
            let open: Vec<_> = imports
                .iter()
                .filter(|i| self.open.contains(i.source_module()))
                .collect();
            for import in open {
                added.extend(self.follow(import));
            }
            if added.is_empty() {
                break;
            }
            self.open.extend(added);
        }
    }

    fn judge(
        &self,
        item: &PublicItem,
        renamed: bool,
        signatures: bool,
        incomplete: bool,
    ) -> Option<Unused<'a>> {
        if !item.named {
            return Some(Unused::Undecided(
                "a macro call gives its name, which the collector does not read",
            ));
        }
        let key = format!("{}.{}", item.module, item.name);
        if self.named.contains(&key) {
            return None;
        }
        if let Some(import) = self.unproven_rename.filter(|_| renamed) {
            return Some(Unused::UnprovenRoute(import));
        }
        Some(
            if self.open.contains(&item.module) || self.reached.contains(&key) {
                Unused::Undecided(
                    "another component may take it through a glob, a module or a macro",
                )
            } else if self.unproven.contains(&item.name) {
                Unused::Undecided(
                    "another component imports its name through a route that is not proven",
                )
            } else if signatures
                && matches!(
                    item.kind,
                    PublicItemKind::Class
                        | PublicItemKind::TypeAlias
                        | PublicItemKind::Alias
                        | PublicItemKind::Macro
                )
            {
                Unused::Undecided(
                    "a signature of a used item may need it; the facts state no signature types",
                )
            } else if incomplete {
                Unused::Undecided("incomplete written user coverage can hide a use")
            } else {
                Unused::NoObservedUser
            },
        )
    }
}

#[cfg(test)]
#[test]
fn an_observed_pair_can_be_excluded_only_with_proven_users() {
    let pair = ("app", "api");
    let other = ("other", "api");

    let unproven = PairReads(None);
    assert!(unproven.reads(true, true, pair));
    assert!(unproven.reads(true, false, pair));

    let dispatch_only = PairReads(Some(HashSet::new()));
    assert!(!dispatch_only.reads(true, true, pair));
    assert!(dispatch_only.reads(true, false, pair));
    assert!(dispatch_only.reads(false, true, pair));

    let selected = PairReads(Some(HashSet::from([pair])));
    assert!(!selected.reads(true, false, pair));
    assert!(selected.reads(false, false, pair));
    assert!(selected.reads(true, false, other));
}
