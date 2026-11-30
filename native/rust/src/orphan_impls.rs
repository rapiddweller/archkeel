// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! A trait impl in a third module (#1004, AD-516). An impl of a trait for a type runs wherever
//! the types fit, and no `use` brings it in: `y.into()`, `?`, `a + b`, `x.to_string()`, `for i in
//! x`, `==`, `Drop`, and `fn f<T: Tr>(t: T)` all run an `impl` that the caller never names. The
//! scan reads no types, so it cannot tell which caller runs which impl.
//!
//! A separate file can hold an impl without changing which callers can run it (AD-1910).
//! When a definition is known, use its module to find the callers. The impl file is the target
//! of the gap, not its source of reach. Unresolved definitions keep the conservative candidates.
//!
//! An anchored impl runs in code that never names its module either (#1515, #1516, AD-806): a
//! method call on a value that another module gives, an operator, `?`, `for`, a format macro, a
//! drop, a `dyn` value, a generic function of another module with a bound on its trait, a
//! supertrait or a re-export. A caller can hold such a value or reach such a function only over a
//! chain of dependencies that ends in the module of the impl. So each module that reaches it over
//! the edges and the pair gaps gets the pair gap (`impl_flow::settle`), when the module holds a
//! trait impl that runs code: a block with an item other than an associated type, or a derive
//! other than `Copy`.

use crate::attrs::model::Proof;
use crate::builder::Builder;
use crate::crates::Workspace;
use crate::definitions::{Form, Owner, TraitImpl};
use crate::impl_globs::depends;
use crate::modules::{Index, TypeOf};
use crate::site::Site;
use crate::tree::Module;
use crate::type_reach_facts::read_in_production;

/// One trait or `Drop` home settled lazily without `homes x callers` materialization (#1942).
pub(super) struct LazyHome {
    pub(super) target: u32,
    pub(super) crate_index: usize,
    pub(super) rel: String,
    pub(super) site: Site,
    pub(super) reason: String,
    pub(super) anchors: Anchors,
}

pub(super) enum Anchors {
    Here,
    Elsewhere([Option<u32>; 2]),
    Unresolved,
}

impl Anchors {
    pub(super) fn needs_seed(&self, has_facts: bool) -> bool {
        match self {
            Self::Here => false,
            Self::Elsewhere(_) => !has_facts,
            Self::Unresolved => true,
        }
    }
}

/// Precomputed lazy trait/drop homes and crate dependency matrix (#1942).
pub(super) struct LazyHomes {
    pub(super) trait_homes: Vec<LazyHome>,
    pub(super) drop_homes: Vec<LazyHome>,
    pub(super) crate_deps: Vec<Vec<bool>>,
}

/// What the blocks around an impl say of its self type: `Some(anchored)` when they decide it,
/// `None` when no block item or `use` can bind its first name and the module decides.
fn in_blocks(home: &Module, found: &TraitImpl, path: &[String]) -> Option<bool> {
    if found.blocks.is_empty() {
        return None;
    }
    if !found.scope.is_empty() {
        return Some(false);
    }
    let around =
        (home.scan.orphans.block_items.iter()).filter(|item| found.blocks.contains(&item.end));
    let around: Vec<_> = around.collect();
    if around.iter().any(|item| item.name.is_none()) {
        return Some(false);
    }
    let mut named = around
        .iter()
        .filter(|item| item.name.as_ref() == path.first());
    match (named.next(), named.next(), path.len()) {
        (None, _, _) => None,
        (Some(item), None, 1) => Some(item.nominal),
        _ => Some(false),
    }
}

/// The file and form of the nominal type or trait that the path names.
fn definition<'a>(
    index: &'a Index<'_>,
    home: &Module,
    found: &TraitImpl,
    path: &[String],
) -> Option<(&'a str, Form)> {
    let frame = index.frame(&home.module)?;
    let TypeOf::Known(lexical, name) = index.type_of(frame, &found.scope, path) else {
        return None;
    };
    let file = index.file_of(&lexical)?;
    let owner = index.frame(file)?;
    owner
        .module
        .scan
        .definitions
        .iter()
        .find(|d| {
            d.name == name
                && d.owner == Owner::Module
                && owner.lexical_at(&d.scope) == lexical
                && matches!(d.form, Form::Struct | Form::Enum | Form::Trait)
        })
        .map(|d| (file, d.form))
}

fn anchors(builder: &mut Builder, index: &Index<'_>, home: &Module, found: &TraitImpl) -> Anchors {
    let by_type = found.self_path.as_ref().and_then(|path| {
        if let Some(local) = in_blocks(home, found, path) {
            return local.then_some(home.module.as_str());
        }
        let (file, form) = definition(index, home, found, path)?;
        (form != Form::Trait).then_some(file)
    });
    let by_trait = found.trait_path.as_ref().and_then(|path| {
        let (file, form) = definition(index, home, found, path)?;
        (found.blocks.is_empty() && form == Form::Trait).then_some(file)
    });
    let known = [by_type, by_trait];
    if known.contains(&Some(home.module.as_str())) {
        Anchors::Here
    } else if found.runs && found.self_path.is_some() && known.iter().any(Option::is_some) {
        Anchors::Elsewhere(known.map(|file| file.map(|name| builder.intern_text(name))))
    } else {
        Anchors::Unresolved
    }
}

/// One module whose trait impl or destructor runs code, evaluated lazily in settlement (#1942).
/// Precompute trait and `Drop` homes plus crate dependencies without `homes x callers` expansion.
pub(super) fn lazy_homes(
    builder: &mut Builder,
    (workspace, index, modules): (&Workspace, &Index<'_>, &[Module]),
) -> LazyHomes {
    LazyHomes {
        trait_homes: trait_impl_homes(builder, index, modules),
        drop_homes: drop_impl_homes(builder, modules),
        crate_deps: crate_dependency_matrix(workspace, modules),
    }
}

/// The modules that hold a trait impl that runs code, without materializing `homes x callers`.
fn trait_impl_homes(builder: &mut Builder, index: &Index<'_>, modules: &[Module]) -> Vec<LazyHome> {
    let mut homes = Vec::new();
    for module in modules {
        let target = module.module.as_str();
        let target_id = builder.intern_text(target);
        // The macro can write an impl before the scan can name either of its endpoints (#1371).
        if let Some((rel, site)) = builder.macro_impl_homes.get(target) {
            homes.push(LazyHome {
                target: target_id,
                crate_index: module.crate_index,
                rel: rel.clone(),
                site: site.clone(),
                reason: format!(
                    "A macro call in {target} may write a trait impl or a method that the scan does not read: code of the caller may run it"
                ),
                anchors: Anchors::Unresolved,
            });
        }
        let mut local = None;
        for found in &module.scan.orphans.impls {
            let anchors = anchors(builder, index, module, found);
            if matches!(anchors, Anchors::Here) {
                local = local.or(found.runs.then_some(&found.site));
                continue;
            }
            homes.push(LazyHome {
                target: target_id,
                crate_index: module.crate_index,
                rel: module.rel.clone(),
                site: found.site.clone(),
                reason: format!(
                    "A trait impl in {target} defines neither its trait nor its type: code of the caller may run it"
                ),
                anchors,
            });
        }
        if let Some(site) = local.or_else(|| derive_site(builder, module)) {
            homes.push(LazyHome {
                target: target_id,
                crate_index: module.crate_index,
                rel: module.rel.clone(),
                site: site.clone(),
                reason: format!(
                    "A trait impl in {target} may run in code that reaches {target} without naming it: a method or an operator on a value of its type, a drop, a format, a generic or dyn call"
                ),
                anchors: Anchors::Here,
            });
        }
    }
    homes
}

/// The modules with a `Drop` impl, evaluated lazily against erased value ingress (#1942).
fn drop_impl_homes(builder: &mut Builder, modules: &[Module]) -> Vec<LazyHome> {
    let mut homes = Vec::new();
    for home in modules {
        let Some(found) = home.scan.orphans.impls.iter().find(|found| found.may_drop) else {
            continue;
        };
        let target = &home.module;
        homes.push(LazyHome {
            target: builder.intern_text(target),
            crate_index: home.crate_index,
            rel: home.rel.clone(),
            site: found.site.clone(),
            reason: format!("An unproved value origin may run a destructor in {target}"),
            anchors: Anchors::Here,
        });
    }
    homes
}

/// Crate dependency matrix (`deps[caller_crate][home_crate]`) computed once per settlement.
fn crate_dependency_matrix(workspace: &Workspace, modules: &[Module]) -> Vec<Vec<bool>> {
    let count = workspace.crates.len();
    let mut rep: Vec<Option<&Module>> = vec![None; count];
    for module in modules {
        if let Some(slot @ None) = rep.get_mut(module.crate_index) {
            *slot = Some(module);
        }
    }
    (0..count)
        .map(|from| {
            let Some(caller) = rep.get(from).copied().flatten() else {
                return vec![false; count];
            };
            (0..count)
                .map(|to| {
                    from == to
                        || rep
                            .get(to)
                            .copied()
                            .flatten()
                            .is_some_and(|home| depends(workspace, caller, home))
                })
                .collect()
        })
        .collect()
}

/// A derive other than `Copy` can write code in the module of its item.
fn derive_site<'a>(builder: &Builder, home: &'a Module) -> Option<&'a Site> {
    home.scan
        .concerns
        .iter()
        .find(|concern| {
            matches!(&concern.proof, Some(Proof::Derive { usage, test_only })
                if usage.path.last().map(String::as_str) != Some("Copy")
                    && !(*test_only && builder.exclude_tests
                        && read_in_production(&builder.type_reach, &home.rel)))
        })
        .map(|concern| &concern.site)
}
