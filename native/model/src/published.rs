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
//! An item with no proven user is a violation, except when a use may exist that the facts do not
//! show; then it is undecided:
//! - a glob, a whole-module import or a macro body of another component that can take the item
//!   without its name (the module of the item is open, or an open module takes the item);
//! - an import of another component with the name of the item whose route is not proven;
//! - an incomplete Rust route when an observed binding renames the item;
//! - a type (a class, an alias or a macro) in a language whose public signatures need public
//!   types: a signature of a used item may need it, and no collector states resolved signature
//!   types. Where the visibility is a name convention, such a type is judged by its name like any
//!   other item (owner decision).
//!
//! A PASS needs every public symbol: a profile whose collector does not state its symbol facts
//! in full gives FAIL or UNKNOWN (`limits.rs`).

use std::collections::{HashMap, HashSet};

use archkeel_contract::{PublicItemKind, Rule, UnusedPublic};

use crate::imports::{Import, Resolved};
use crate::model::Model;
use crate::ownership::{in_scope, owner_of};
use crate::published_items::PublicItem;
use crate::reason::{Hygiene, Reason};

/// How the rule judges one public item that no other component is proven to use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unused<'a> {
    /// No user, and the facts show every way a user could take it: a violation.
    Fail,
    /// No proven user, but a use may exist that the facts do not show.
    Undecided(&'static str),
    /// A crossing may use this item under another name.
    UnprovenRoute(&'a Import),
}

/// The items of one rule that no other component is proven to use, in reply order.
pub fn unused<'m>(model: &'m Model, rule: &UnusedPublic) -> Vec<(&'m PublicItem, Unused<'m>)> {
    judged(model, rule, false)
}

/// The items of one rule that an `external_users` entry names and that no other component is
/// proven to use (#1549). The entry states a user outside the scan: a premise of the contract,
/// not a proof. A PASS of the rule rests on each of these items.
pub(crate) fn stated_users<'m>(model: &'m Model, rule: &UnusedPublic) -> Vec<&'m PublicItem> {
    judged(model, rule, true)
        .into_iter()
        .map(|(item, _)| item)
        .collect()
}

/// An observed pair can add a user. It cannot remove a proven user or add a public item.
pub(crate) fn reads_pair<'m>(
    model: &'m Model,
    rule: &Rule,
    has_observed_dispatch: bool,
) -> impl Fn(bool, bool, (&str, &str)) -> bool + 'm {
    let graph = model.graph();
    let mut selected = HashSet::new();
    let users_proven = match rule {
        Rule::UnusedPublic(rule) if graph.published().is_some() => {
            if let Some(doors) = graph.written_doors() {
                selected.extend(doors.selected_pairs());
            }
            (!selected.is_empty() || has_observed_dispatch) && unused(model, rule).is_empty()
        }
        _ => false,
    };
    move |observed, dispatch, pair| {
        !(users_proven && observed && (dispatch || selected.contains(&pair)))
    }
}

/// The items of the rule without a proven user: those that no `external_users` entry names, or
/// with `stated` those that one names.
fn judged<'m>(
    model: &'m Model,
    rule: &UnusedPublic,
    stated: bool,
) -> Vec<(&'m PublicItem, Unused<'m>)> {
    let Some(items) = model.graph().published() else {
        return Vec::new();
    };
    let users = Users::of(model);
    let unresolved = model.graph().written_doors().is_some_and(|doors| {
        doors
            .unresolved()
            .any(|(_, import)| model.selects(import.source_module()))
    });
    let exempt: HashSet<&str> = rule
        .external_users()
        .iter()
        .map(|u| u.symbol().as_str())
        .collect();
    items
        .iter()
        .filter(|item| {
            selects(model, rule, item)
                && exempt.contains(format!("{}:{}", item.module, item.name).as_str()) == stated
        })
        .filter_map(|item| {
            users
                .judge(item, model.graph().renamed(&item.name), unresolved)
                .map(|judged| (item, judged))
        })
        .collect()
}

fn selects(model: &Model, rule: &UnusedPublic, item: &PublicItem) -> bool {
    let kinds = rule.item_kinds();
    model.selects(&item.module)
        && in_scope(&item.module, rule.source().as_text())
        && (!interface_by_contract(model) || listed(model, item))
        // An item whose name is unread can have any kind (AD-718).
        && (kinds.is_empty()
            || kinds.contains(&item.kind)
            || (!item.named && item.kind == PublicItemKind::DynamicBinding))
}

/// A language whose visibility is a naming convention takes its interface from the `public`
/// lists of the contract (AD-2404): the name alone says nothing about a component boundary.
/// Rust and TypeScript keep the language's own visibility until their collectors state
/// declarations from the compiler.
fn interface_by_contract(model: &Model) -> bool {
    let analysis = &model.graph().observed().analysis;
    analysis.public_symbols && !analysis.signatures_need_public_types
}

/// The `public` list of the component that owns the item names the item or its module.
fn listed(model: &Model, item: &PublicItem) -> bool {
    let symbol = format!("{}:{}", item.module, item.name);
    owner_of(model.components(), &item.module)
        .and_then(|owner| model.components().get(owner))
        .and_then(|component| component.public().as_ref())
        .is_some_and(|entries| {
            entries
                .iter()
                .any(|entry| entry.as_text() == item.module || entry.as_text() == symbol)
        })
}

/// Each module through which dispatch can reach a selected item with no written user.
pub(crate) fn window_targets_without_door_users<'a>(
    model: &'a Model,
    rule: &UnusedPublic,
) -> Option<HashSet<&'a str>> {
    let graph = Model::graph(model);
    if !graph.observed().analysis.public_symbols {
        return None;
    }
    let items = graph.published()?;
    let users = Users::of(model);
    let mut targets = HashSet::new();
    let mut unread_names = HashSet::new();
    let mut unused = HashSet::new();
    for item in items.iter().filter(|item| selects(model, rule, item)) {
        let key = format!("{}.{}", item.module, item.name);
        if !item.named || !users.written.contains(&key) {
            targets.insert(item.module.as_str());
            unused.insert(key);
            if !item.named {
                unread_names.insert(item.module.as_str());
            }
        }
    }
    if targets.is_empty() {
        return Some(targets);
    }
    published_window_targets(graph.imports(), &unused, &unread_names, &mut targets);
    Some(targets)
}

fn published_window_targets<'a>(
    imports: &'a [Import],
    unused: &HashSet<String>,
    unread_names: &HashSet<&str>,
    targets: &mut HashSet<&'a str>,
) {
    let mut globs: HashMap<&str, Vec<&str>> = HashMap::new();
    let exports = imports.iter().filter(|import| import.reexport);
    for import in exports.filter(|import| matches!(import.resolved(), Resolved::Local)) {
        let (from, to) = (import.source_module(), import.target_module());
        if !import.route_complete() {
            targets.insert(from);
            continue;
        }
        match import.symbol() {
            Some("*") | None => globs.entry(to).or_default().push(from),
            Some(name)
                if !import.symbols_known()
                    || unread_names.contains(to)
                    || unused.contains(&format!("{to}.{name}"))
                    || import
                        .reexport_chain()
                        .iter()
                        .any(|name| unused.contains(name)) =>
            {
                targets.insert(from);
            }
            _ => {}
        }
    }
    let mut pending: Vec<&str> = targets.iter().copied().collect();
    while let Some(target) = pending.pop() {
        for &facade in globs.get(target).into_iter().flatten() {
            if targets.insert(facade) {
                pending.push(facade);
            }
        }
    }
}

/// The receipt of the rule: no item is undecided, and whether the rule selects a module. An
/// undecided item holds back a PASS and decides nothing; a violation stays FAIL.
pub(crate) fn receipt(model: &Model, rule: &UnusedPublic) -> Result<bool, Reason> {
    let mut undecided = Vec::new();
    for (item, judged) in unused(model, rule) {
        match judged {
            Unused::UnprovenRoute(import) => return Err(crate::direction::item_route_hold(import)),
            Unused::Undecided(why) => undecided.push((item, why)),
            Unused::Fail => {}
        }
    }
    if interface_by_contract(model) {
        check_listed_items(model, rule)?;
    }
    let Some((first, why)) = undecided.first() else {
        return Ok(!model.source_modules(rule.source().as_text()).is_empty());
    };
    let detail = format!(
        "{} public items have no proven user, and a use may exist that the facts do not show; \
         the first is {}:{} ({why})",
        undecided.len(),
        first.module,
        first.name
    );
    Err(Reason::Hygiene(Hygiene::new(
        archkeel_facts::reason::GapKind::UnusedPublicUndecided,
        detail,
    )))
}

fn check_listed_items(model: &Model, rule: &UnusedPublic) -> Result<(), Reason> {
    let Some(items) = model.graph().published() else {
        return Ok(());
    };
    let entries = model
        .contract()
        .components()
        .iter()
        .flat_map(|component| component.public().iter().flatten());
    for entry in entries {
        let text = entry.as_text();
        let (module, name) = text
            .split_once(':')
            .map_or((text, None), |(module, name)| (module, Some(name)));
        let stated = match name {
            Some(name) => items.iter().any(|i| i.module == module && i.name == name),
            None => model
                .graph()
                .modules()
                .iter()
                .any(|(_, row)| row.name() == module),
        };
        if in_scope(module, rule.source().as_text()) && !stated {
            return Err(Reason::Hygiene(Hygiene::new(
                archkeel_facts::reason::GapKind::UnusedPublicMissingItem,
                format!("the collector did not state the listed item {text}"),
            )));
        }
    }
    Ok(())
}

/// The uses that cross a component, read once for all items of a rule.
struct Users<'a> {
    /// Each `module.name` that an import of another component names.
    named: HashSet<String>,
    /// The names with a written user and a complete route.
    written: HashSet<String>,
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
    /// A public signature of the language needs public types, so a used signature may need a type
    /// that no other component names (AD-670).
    signatures: bool,
}

impl<'a> Users<'a> {
    fn of(model: &'a Model) -> Self {
        let components = model.components();
        let mut owners = HashMap::new();
        let mut owner = |module: &str| {
            *owners
                .entry(module.to_owned())
                .or_insert_with(|| owner_of(components, module))
        };
        let mut crossing = |source: &str, target: &str| {
            let from = owner(source);
            from.is_none() || from != owner(target)
        };
        let mut users = Users::default_sets(
            model
                .graph()
                .observed()
                .analysis
                .signatures_need_public_types,
        );
        // AD-604: a profile that writes each use through a whole-module import as a record of
        // its own binds no name with that import.
        let namespace_uses = model.graph().observed().analysis.namespace_uses;
        let imports = model.graph().imports();
        for import in imports {
            let target = import.target_module();
            if !(crossing(import.source_module(), target) || import.other_crate()) {
                continue;
            }
            users.note(import, namespace_uses);
        }
        for (source, target) in model.graph().macro_bodies() {
            if crossing(source, target) {
                users.open.insert(target.clone());
            }
        }
        let doors = model.graph().written_doors();
        let compiled = doors
            .into_iter()
            .flat_map(crate::graph::DoorInventory::named_uses);
        for (import, binding, _, operation) in compiled {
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
                let key = format!("{target}.{name}");
                users.written.insert(key.clone());
                users.named.insert(key);
            }
        }
        for (import, module, name) in doors
            .into_iter()
            .flat_map(crate::graph::DoorInventory::reexport_users)
        {
            if owner(import.source_module()) != owner(module) || import.other_crate() {
                let key = format!("{module}.{name}");
                users.written.insert(key.clone());
                users.named.insert(key);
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
                let key = format!("{target}.{name}");
                if import.written_name()
                    && !import.declared()
                    && import.route_complete()
                    && import.symbols_known()
                {
                    self.written.insert(key.clone());
                    self.written.extend(import.reexport_chain().iter().cloned());
                }
                self.named.insert(key);
                self.named.extend(import.reexport_chain().iter().cloned());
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
    fn follow(&mut self, import: &crate::imports::Import) -> Option<String> {
        let target = import.target_module();
        match import.symbol() {
            Some("*") | None => (!self.open.contains(target)).then(|| target.to_owned()),
            Some(name) => {
                self.reached.insert(format!("{target}.{name}"));
                self.reached.extend(import.reexport_chain().iter().cloned());
                None
            }
        }
    }

    fn default_sets(signatures: bool) -> Self {
        Users {
            named: HashSet::new(),
            written: HashSet::new(),
            open: HashSet::new(),
            reached: HashSet::new(),
            unproven: HashSet::new(),
            unproven_rename: None,
            signatures,
        }
    }

    /// Follow each import of an open module: a glob opens its target, a name is reached.
    fn close(&mut self, imports: &[crate::imports::Import]) {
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

    fn judge(&self, item: &PublicItem, renamed: bool, unresolved: bool) -> Option<Unused<'a>> {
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
            } else if self.signatures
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
            } else if unresolved {
                Unused::Undecided("an unresolved written site can hide a use")
            } else {
                Unused::Fail
            },
        )
    }
}
