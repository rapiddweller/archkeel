// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Decide when the observed scan roots and ownership cover a rule (AD-384).

use archkeel_contract::{CycleLevel, Lifecycle, NoComponentCycles, Rule, RuleKind};

use archkeel_model::{claims, in_scope, Cause, Graph, Model, Part, Reason, Roots};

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
    evidence: &[&Graph],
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
    let cycle_scope = if evidence.is_empty() {
        model
            .graph()
            .every_profile(|graph| graph.observed().analysis().cycle_scope)
    } else {
        evidence
            .iter()
            .all(|graph| graph.observed().analysis().cycle_scope)
    };
    if !cycle_scope {
        holds.push(
            Cause::Receipt("the collector does not prove that it sees each local package").into(),
        );
    }
    match rule.level() {
        CycleLevel::Component => {
            holds.extend(missing_owner(model));
            let any = model.graph().module_rows().any(|(id, _)| {
                model
                    .owner(id)
                    .and_then(|owner| model.component_by_id(owner))
                    .is_some_and(|component| selected(component.label().as_text()))
            });
            if !any {
                holds.push(Reason::NoSubjects);
            }
            if let Ok(roots) = &scan {
                if model.component_rows().any(|component| {
                    let exact: Vec<&str> = component
                        .exact_modules()
                        .iter()
                        .map(|e| e.as_text())
                        .collect();
                    !roots.covers(&exact) || !directory_scanned(roots, component)
                }) {
                    holds.push(Cause::Receipt("a component lies outside the scan roots").into());
                }
            }
        }
        CycleLevel::Module => {
            // The model's components carry the claims of a directory contract; the contract's own do not.
            let scope: Vec<_> = model
                .component_rows()
                .filter(|component| selected(component.label().as_text()))
                .collect();
            let any = model.graph().module_rows().any(|(_, module)| {
                rule.components().is_none() || scope.iter().any(|c| claims(c, module.name()))
            });
            if !any {
                holds.push(Reason::NoSubjects);
            }
            if let Ok(roots) = &scan {
                let settings = model.graph().settings();
                if roots
                    .files()
                    .iter()
                    .any(|(name, file)| !settings.in_namespace(name) || !roots.under(file))
                {
                    holds.push(
                        Cause::Receipt("a module lies outside the namespace or the scan roots")
                            .into(),
                    );
                }
            }
        }
    }
    match scan {
        Ok(roots) => holds.extend(missing_claims(model, &roots)),
        Err(missing) => holds.extend(missing),
    }
    holds.extend(planned_hold(model));
    holds
}

/// The receipt of a `complete_requires` rule: the scan roots hold each component domain, the
/// collector read each selected file, and one component owns each module of the reply.
pub(crate) fn requires(
    model: &Model,
    evidence: &[&Graph],
    scan: Result<Roots<'_>, Vec<Reason>>,
) -> Vec<Reason> {
    let (roots, mut holds) = match scan {
        Ok(roots) => (Some(roots), Vec::new()),
        Err(holds) => (None, holds),
    };
    let contract = model.contract();
    if crate::selection::binding_written(contract).any(selector_source) {
        holds.push(Part::ReceiptSources.into());
    }
    let inventory_complete = if evidence.is_empty() {
        model.graph().observed().inventory_complete()
    } else {
        evidence
            .iter()
            .all(|graph| graph.observed().inventory_complete())
    };
    if !inventory_complete {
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
    let mut holds = coverage(model, scan, crate::needed::Needed::Whole);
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
    let roots = match scan {
        Ok(roots) => roots,
        Err(holds) => return holds,
    };
    let under = match needed {
        crate::needed::Needed::Whole => None,
        crate::needed::Needed::Under(ref prefixes) => Some(prefixes.as_slice()),
    };
    covered(model, &roots, under).err().into_iter().collect()
}

/// A component that owns a directory has scanned it: a directory outside the roots has no module in the
/// reply, so its (empty) claim would pass every check (Codex #2495). When a component explicitly
/// declares `scan.roots`, every declared scan root must lie inside the scanned roots.
fn directory_scanned(roots: &Roots<'_>, component: &archkeel_contract::Component) -> bool {
    if let Some(scan) = component.scan() {
        return !scan.roots().is_empty()
            && scan
                .roots()
                .iter()
                .all(|scan_root| roots.covers_directory(scan_root));
    }
    if component.owns().is_some() {
        return true;
    }
    match component.path().as_deref() {
        Some(directory) => roots.covers_directory(directory),
        // No directory: a flat component. The parser refuses a flat component with no claim unless it is
        // planned; `planned_hold` withholds every receipt that reads this check (cycle, requires, interface),
        // so an unplanned pathless component always has a claim here. A marker-6 component has a directory.
        None => true,
    }
}

fn missing_claims(model: &Model, roots: &Roots<'_>) -> Option<Reason> {
    let paths = model
        .component_rows()
        .flat_map(|component| component.owns().iter().flatten())
        .map(String::as_str);
    (!roots.covers_paths(paths)).then(|| Cause::Receipt("an ownership path lacks evidence").into())
}

/// The module name that the modules of `directory` carry as a prefix, when every scanned module names its
/// directory the same way (`<prefix>.<directory with dots>.<file>`); `None` when the evidence does not prove one rule.
fn directory_name(model: &Model, directory: &str) -> Option<String> {
    let mut prefix: Option<&str> = None;
    for (_, module) in model.graph().module_rows() {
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
    if let Some(reason) = missing_claims(model, roots) {
        return Err(reason);
    }
    let overlaps = |name: &str, prefix: &str| in_scope(name, prefix) || in_scope(prefix, name);
    let claims_under = |component: &archkeel_contract::Component| {
        component
            .exact_modules()
            .iter()
            .map(|exact| exact.as_text())
            .any(|name| under.is_some_and(|prefixes| prefixes.iter().any(|p| overlaps(name, p))))
    };
    // A prefix that no component claims is judged against every domain.
    let narrowed = under.is_some() && model.component_rows().any(claims_under);
    // A component with no exact module is a directory mount: it holds a module under the prefix only when its
    // directory can carry the names that the prefix selects. The names of the directories come from the scanned
    // modules; when they do not follow the one rule `<prefix>.<directory with dots>`, the mount is relevant.
    let by_directory =
        |component: &archkeel_contract::Component| component.exact_modules().is_empty();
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
    let exact: Vec<&str> = model
        .component_rows()
        .filter(|component| relevant(component))
        .flat_map(|component| component.exact_modules())
        .map(|exact| exact.as_text())
        .collect();
    if !roots.covers(&exact)
        || !model
            .component_rows()
            .filter(|component| relevant(component))
            .all(|component| directory_scanned(roots, component))
    {
        return Err(Cause::Receipt("a component domain lies outside the scan roots").into());
    }
    Ok(())
}

/// The one ownership-completeness proof shared by dependency and interface receipts. It reads
/// the modules of the source domain of the model: every module for a root, and the modules of
/// its mount for an inside contract (`_inside_rule_scope_is_complete`, AD-480).
pub(crate) fn ownership(model: &Model) -> Vec<Reason> {
    let mut holds = Vec::new();
    if model.graph().module_rows().next().is_none() {
        holds.push(Reason::NoSubjects);
    }
    holds.extend(planned_hold(model));
    holds.extend(missing_owner(model));
    holds
}

fn missing_owner(model: &Model) -> Option<Reason> {
    model
        .unassigned_modules()
        .next()
        .map(|_| Cause::Receipt("a module has not exactly one owner").into())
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
        // A file size and a signature rule read no module of the receipt scope: their own row holds them.
        Rule::Limit(_) | Rule::SignatureConformity(_) => false,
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
#[path = "../tests/unit/receipts_tests.rs"]
mod tests;
