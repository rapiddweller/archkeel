// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Decide when the observed scan roots and ownership cover a rule (AD-384).

use archkeel_contract::{CycleLevel, Lifecycle, NoComponentCycles, Rule, RuleKind};

use archkeel_model::{claims, in_scope, Cause, Model, Part, Reason, Roots};

/// True when the contract has a planned component.
/// The one hold of a planned component, for every receipt: a planned component claims nothing, so no scan
/// check can show that its domain was read. The cycle receipts and, through `ownership`, the receipts of
/// `complete_requires` and `interface_boundary` all take it from here.
fn planned_hold(model: &Model) -> Option<Reason> {
    model
        .contract()
        .components()
        .iter()
        .any(|component| component.lifecycle() == &Some(Lifecycle::Planned))
        .then(|| Cause::Receipt("the contract has a planned component").into())
}

/// The receipt of a `no_component_cycles` rule. A rule that selects no owned module has none.
pub(crate) fn cycle(
    model: &Model,
    rule: &NoComponentCycles,
    scan: Result<Roots<'_>, Vec<Reason>>,
) -> Vec<Reason> {
    let selected = |label: &str| {
        rule.components()
            .as_ref()
            .is_none_or(|labels| labels.iter().any(|l| l.as_text() == label))
    };
    // AD-500: without a proof that the reply sees each local package, a cycle can close through
    // a package that it does not see.
    let mut holds = Vec::new();
    if !model
        .graph()
        .every_profile(|graph| graph.observed().analysis().cycle_scope)
    {
        holds.push(
            Cause::Receipt("the collector does not prove that it sees each local package").into(),
        );
    }
    let modules = model.graph().modules();
    match rule.level() {
        CycleLevel::Component => {
            let any = modules.iter().any(|(id, _)| {
                model
                    .owner(id)
                    .and_then(|owner| model.components().get(owner))
                    .is_some_and(|component| selected(component.label().as_text()))
            });
            if !any {
                holds.push(Reason::NoSubjects);
            }
            holds.extend(check_scan(scan, |roots| {
                if model
                    .components()
                    .iter()
                    .map(|(_, row)| row)
                    .any(|component| {
                        let packages: Vec<&str> =
                            component.packages().iter().map(|p| p.as_text()).collect();
                        let exact: Vec<&str> = component
                            .exact_modules()
                            .iter()
                            .map(|e| e.as_text())
                            .collect();
                        !roots.covers(&packages, &exact) || !directory_scanned(roots, component)
                    })
                {
                    return Err(Cause::Receipt("a component lies outside the scan roots").into());
                }
                Ok(())
            }));
        }
        CycleLevel::Module => {
            // The model's components carry the claims of a directory contract; the contract's own do not.
            let scope: Vec<_> = model
                .components()
                .iter()
                .map(|(_, component)| component)
                .filter(|component| selected(component.label().as_text()))
                .collect();
            let any = modules.iter().any(|(_, module)| {
                rule.components().is_none() || scope.iter().any(|c| claims(c, module.name()))
            });
            if !any {
                holds.push(Reason::NoSubjects);
            }
            holds.extend(check_scan(scan, |roots| {
                let settings = model.graph().settings();
                if roots
                    .files()
                    .iter()
                    .any(|(name, file)| !settings.in_namespace(name) || !roots.under(file))
                {
                    return Err(Cause::Receipt(
                        "a module lies outside the namespace or the scan roots",
                    )
                    .into());
                }
                Ok(())
            }));
        }
    }
    holds.extend(planned_hold(model));
    holds
}

/// The receipt of a `complete_requires` rule: the scan roots hold each component domain, the
/// collector read each selected file, and one component owns each module of the reply.
pub(crate) fn requires(model: &Model, scan: Result<Roots<'_>, Vec<Reason>>) -> Vec<Reason> {
    let (roots, mut holds) = match scan {
        Ok(roots) => (Some(roots), Vec::new()),
        Err(holds) => (None, holds),
    };
    let contract = model.contract();
    if contract.rules().iter().any(selector_source) {
        holds.push(Part::ReceiptSources.into());
    }
    if !model.graph().observed().inventory_complete() {
        holds
            .push(Cause::Receipt("the collector did not read and parse each selected file").into());
    }
    if let Some(roots) = roots {
        holds.extend(covered(model, &roots, None).err());
    }
    holds.extend(ownership(model));
    holds
}

/// The receipt of an `interface_boundary` rule: the scan roots hold each component domain and
/// one component owns each module of the domain (`receipt_scope_complete` and
/// `_inside_rule_scope_is_complete` of 4.0.1, which `complete_requires` shares, AD-480).
pub(crate) fn interface(model: &Model, scan: Result<Roots<'_>, Vec<Reason>>) -> Vec<Reason> {
    let mut holds = check_scan(scan, |roots| covered(model, roots, None));
    holds.extend(ownership(model));
    holds
}

/// The coverage precondition of every rule kind that ranges over the model: each component of the contract has
/// its domain inside the scan roots. A component outside them has no evidence, so no rule may read PASS on the
/// rest (#2495 for every kind). The kinds with their own receipt (`cycle`, `requires`, `interface`) apply the same
/// check with their own text; `scope_order::needs_scan_coverage` states which kinds take this one.
pub(crate) fn coverage(
    model: &Model,
    scan: Result<Roots<'_>, Vec<Reason>>,
    needed: crate::needed::Needed<'_>,
) -> Vec<Reason> {
    check_scan(scan, |roots| match needed {
        crate::needed::Needed::Whole => covered(model, roots, None),
        crate::needed::Needed::Under(prefixes) => covered(model, roots, Some(&prefixes)),
    })
}

fn check_scan(
    scan: Result<Roots<'_>, Vec<Reason>>,
    assess: impl FnOnce(&Roots<'_>) -> Result<(), Reason>,
) -> Vec<Reason> {
    match scan {
        Ok(roots) => assess(&roots).err().into_iter().collect(),
        Err(holds) => holds,
    }
}

/// A component that owns a directory has scanned it: a directory outside the roots has no module in the
/// reply, so its (empty) claim would pass every check (Codex #2495).
fn directory_scanned(roots: &Roots<'_>, component: &archkeel_contract::Component) -> bool {
    match component.path().as_deref() {
        Some(directory) => roots.covers_directory(directory),
        // No directory: a flat component. The parser refuses a flat component with no claim unless it is
        // planned; `planned_hold` withholds every receipt that reads this check (cycle, requires, interface),
        // so an unplanned pathless component always has a claim here. A marker-6 component has a directory.
        None => true,
    }
}

/// The module name that the modules of `directory` carry as a prefix, when every scanned module names its
/// directory the same way (`<prefix>.<directory with dots>.<file>`); `None` when the evidence does not prove one rule.
fn directory_name(model: &Model, directory: &str) -> Option<String> {
    let mut prefix: Option<&str> = None;
    for (_, module) in model.graph().modules().iter() {
        let Some((folder, _)) = module.file().rsplit_once('/') else {
            continue;
        };
        let stem = module.name().rsplit_once('.')?.0;
        let dotted = folder.replace('/', ".");
        let own = stem.strip_suffix(dotted.as_str())?;
        if *prefix.get_or_insert(own) != own {
            return None;
        }
    }
    Some(format!("{}{}", prefix?, directory.replace('/', ".")))
}

/// The scan roots hold the packages and the exact modules of each component, and, for a mount,
/// of its parent component (`source_roots`, `source_exact_modules`, AD-480).
fn covered(model: &Model, roots: &Roots<'_>, under: Option<&[&str]>) -> Result<(), Reason> {
    let (parent_packages, parent_exact) = model.parent_scopes();
    let overlaps = |name: &str, prefix: &str| in_scope(name, prefix) || in_scope(prefix, name);
    let claims_under = |component: &archkeel_contract::Component| {
        component
            .packages()
            .iter()
            .map(|package| package.as_text())
            .chain(
                component
                    .exact_modules()
                    .iter()
                    .map(|exact| exact.as_text()),
            )
            .any(|name| under.is_some_and(|prefixes| prefixes.iter().any(|p| overlaps(name, p))))
    };
    // A prefix that no component claims is judged against every domain.
    let narrowed = under.is_some()
        && model
            .components()
            .iter()
            .any(|(_, component)| claims_under(component));
    // A component with no declared package is a directory mount: it holds a module under the prefix only when its
    // directory can carry the names that the prefix selects. The names of the directories come from the scanned
    // modules; when they do not follow the one rule `<prefix>.<directory with dots>`, the mount is relevant.
    let by_directory = |component: &archkeel_contract::Component| {
        component.packages().is_empty() && component.exact_modules().is_empty()
    };
    let directory_may_hold = |component: &archkeel_contract::Component| {
        let name = component
            .path()
            .as_deref()
            .filter(|directory| !directory.is_empty())
            .and_then(|directory| directory_name(model, directory));
        match (name, under) {
            (Some(name), Some(prefixes)) => prefixes.iter().any(|p| overlaps(&name, p)),
            _ => true,
        }
    };
    let relevant = |component: &archkeel_contract::Component| {
        !narrowed
            || claims_under(component)
            || (by_directory(component) && directory_may_hold(component))
    };
    let packages: Vec<&str> = parent_packages
        .iter()
        .map(String::as_str)
        .chain(
            model
                .components()
                .iter()
                .filter(|(_, component)| relevant(component))
                .flat_map(|(_, component)| component.packages())
                .map(|package| package.as_text()),
        )
        .collect();
    let exact: Vec<&str> = parent_exact
        .iter()
        .map(String::as_str)
        .chain(
            model
                .components()
                .iter()
                .filter(|(_, component)| relevant(component))
                .flat_map(|(_, component)| component.exact_modules())
                .map(|exact| exact.as_text()),
        )
        .collect();
    if !roots.covers(&packages, &exact)
        || !model
            .components()
            .iter()
            .filter(|(_, component)| relevant(component))
            .all(|(_, component)| directory_scanned(roots, component))
    {
        return Err(Cause::Receipt("a component domain lies outside the scan roots").into());
    }
    Ok(())
}

/// The one ownership-completeness proof shared by dependency and interface receipts. It reads
/// the modules of the source domain of the model: every module for a root, and the modules of
/// its mount for an inside contract (`_inside_rule_scope_is_complete`, AD-480).
pub(crate) fn ownership(model: &Model) -> Vec<Reason> {
    let modules: Vec<_> = model
        .graph()
        .modules()
        .iter()
        .filter(|(id, _)| model.holds(*id))
        .collect();
    let mut holds = Vec::new();
    if modules.is_empty() {
        holds.push(Reason::NoSubjects);
    }
    holds.extend(planned_hold(model));
    if modules.iter().any(|(id, _)| model.owner(*id).is_none()) {
        holds.push(Cause::Receipt("a module has not exactly one owner").into());
    }
    holds
}

/// The kinds of the edges whose rules add no receipt scope (`scope_receipts_complete`).
const EDGE_KINDS: [RuleKind; 6] = [
    RuleKind::CompleteRequires,
    RuleKind::ForbiddenDependency,
    RuleKind::InterfaceBoundary,
    RuleKind::LayerOrder,
    RuleKind::NoComponentCycles,
    RuleKind::SiblingIsolation,
];

/// A kind outside the two lists adds a module receipt scope, unless it has its own proof.
fn selector_source(rule: &Rule) -> bool {
    let kind = archkeel_contract::kind_of(rule);
    match rule {
        Rule::FileSize(_) => false,
        Rule::ForbiddenConstruct(rule) => rule.selector().is_some(),
        _ => !(EDGE_KINDS.contains(&kind) || MODULE_KINDS.contains(&kind)),
    }
}

/// The kinds of the modules, symbols and imports whose rules add no receipt scope.
const MODULE_KINDS: [RuleKind; 5] = [
    RuleKind::CompleteAssignment,
    RuleKind::CompleteExternalScope,
    RuleKind::ExternalDependencyScope,
    RuleKind::RootLayout,
    RuleKind::UnusedPublic,
];

#[cfg(test)]
#[path = "receipts_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "receipts_mount_tests.rs"]
mod mount_tests;
