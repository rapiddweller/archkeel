// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The rule's scope receipt and the evidence it reads (AD-363, AD-378).
//! `scope_order.rs` reads these in order; `scope.rs` keeps the brand and the proof.

use archkeel_contract::{kind_of, CycleLevel, PremiseName, Rule, RuleKind};

use crate::causes::{Cause, Held, Part};
use crate::coverage::Incomplete;
use crate::model::Model;
use crate::ownership::{in_scope, owner_of};
use crate::pair_gaps::{reads, sides_match, PairGap, Reads};
use crate::reason::{Reason, Unsupported};
use crate::receipts::{GapScope, ScanProof};
use crate::roots::Roots;
use crate::selection::{self, UnusedAllowance};
use crate::{construct_match, direction, dropped_gaps};
use archkeel_facts::profile_traits::Layout;

pub(crate) fn identity(gap: &PairGap) -> (&str, &str, &str) {
    (&gap.source, &gap.target, &gap.id)
}

/// The gap scope of one rule, or the kept gaps that can change what it reads.
pub(crate) fn gap_scope<'id>(model: &Model, rule: &Rule) -> Result<GapScope<'id>, Reason> {
    let contract = model.contract();
    let reading = reads(rule, contract.components(), contract.rules());
    let pairs = model.pairs();
    let has_observed_dispatch = matches!(rule, Rule::UnusedPublic(_))
        && pairs
            .kept
            .iter()
            .chain(&pairs.dropped)
            .any(|gap| gap.observed && gap.dispatch);
    let reads_pair = crate::published::reads_pair(model, rule, has_observed_dispatch);
    let missing = |id: &str| !model.graph().windows().contains_key(id);
    let held = pairs
        .kept
        .iter()
        .filter(|gap| missing(&gap.id))
        .filter(|gap| reads_pair(gap.observed, gap.dispatch, (&gap.source, &gap.target)))
        .filter(|gap| {
            if !matches!(rule, Rule::CompleteRequires(_)) || !gap.observed {
                return true;
            }
            let components = model.components();
            let owners = [
                owner_of(components, &gap.source),
                owner_of(components, &gap.target),
            ];
            let [Some(source), Some(target)] = owners else {
                return true;
            };
            if source == target {
                return false;
            }
            let Some((source, target)) = components.get(source).zip(components.get(target)) else {
                return true;
            };
            direction::assessment(source, target, &gap.target, None, false)
                != direction::Judged::Pass
        })
        .filter(|gap| gap.holds(&reading));
    let named = matches!(reading, Reads::Interface | Reads::SourceNames(_))
        .then(|| open_sites(model, &reading))
        .into_iter()
        .flatten();
    let held = crate::pair_gaps::hold(&reading, held, named);
    if let Some(held) = held {
        return Err(Reason::NotComplete(Cause::PairGaps(held)));
    }
    let dropped = pairs
        .dropped
        .iter()
        .filter(|gap| missing(&gap.id))
        .filter(|gap| reads_pair(gap.observed, gap.dispatch, (&gap.source, &gap.target)))
        .filter(|gap| dropped_gaps::holds(gap, rule, &reading))
        .map(identity);
    match Held::with_ids(dropped) {
        Some(held) => Err(Reason::NotComplete(Cause::AllowedPairGaps(held))),
        None => Ok(GapScope::of()),
    }
}

/// An observed module edge does not prove the publication of a separate name.
fn open_sites<'m>(
    model: &'m Model,
    reading: &'m Reads<'_>,
) -> impl Iterator<Item = (&'m str, &'m str)> {
    let components = model.components();
    model
        .graph()
        .observed()
        .named_sites
        .iter()
        .filter_map(|((source, target), name_free)| {
            if !model.selects(source) {
                return None;
            }
            let owners = [owner_of(components, source), owner_of(components, target)];
            let relevant = match reading {
                Reads::Interface => {
                    let [Some(from), Some(to)] = owners else {
                        return None;
                    };
                    from != to
                }
                Reads::SourceNames(sides) => {
                    (!name_free || owners.contains(&None))
                        && sides_match(sides, [source, target], owners.map(|owner| owner.is_some()))
                }
                _ => false,
            };
            if !relevant {
                return None;
            }
            Some((source.as_str(), target.as_str()))
        })
}

/// The scan proof of the model: the bound roots and the module files of the reply.
pub(crate) fn scan_proof<'id, 'm>(model: &'m Model) -> Result<ScanProof<'id, 'm>, Reason> {
    let graph = model.graph();
    let roots = graph.settings().roots().ok_or(Part::ScanRoots)?;
    if graph.observed().analysis.layout != Layout::ProjectFiles {
        return Err(Part::ScanLayout.into());
    }
    let files = graph
        .modules()
        .iter()
        .map(|(_, module)| (module.name(), module.file()))
        .collect();
    Ok(ScanProof::of(Roots::new(
        roots,
        files,
        &graph.observed().namespace_packages,
    )))
}

/// Find evidence that covers the selected subjects of a decided rule (AD-378).
pub(crate) fn receipt(model: &Model, rule: &Rule) -> Result<(), Reason> {
    let modules = model.graph().modules();
    let observed = || modules.iter().filter(|(id, _)| model.holds(*id));
    let selected = match rule {
        Rule::FileSize(rule) => file_size_receipt(model, rule)?,
        Rule::CompleteAssignment(rule) | Rule::CompleteExternalScope(rule) => {
            !model.source_modules(rule.source().as_text()).is_empty()
        }
        Rule::RootLayout(rule) => {
            observed().any(|(_, module)| in_scope(module.name(), rule.root().as_text()))
        }
        Rule::ExternalDependencyScope(rule) => {
            observed().next().is_some()
                && direction::dependency_named(model, rule.dependency().as_text()).map(|()| true)?
        }
        Rule::InterfaceBoundary(_) => observed().next().is_some(),
        Rule::ForbiddenConstruct(rule) => {
            if Option::is_some(&crate::construct_match::receipt(model, rule)?)
                && !archkeel_contract::declared_premises(model.contract())
                    .contains(&PremiseName::StandardLibraryUnchanged)
            {
                return Err(Reason::NotComplete(Cause::Receipt(
                    "Protocol declarations need standard_library_unchanged",
                )));
            }
            true
        }
        // Slice S5 (AD-380), `_rule_evaluation_facts_for_rule`.
        // An undecided position (`symbol_limits`) withholds the receipt as well.
        Rule::ForbiddenDependency(rule) => {
            direction::symbol_named(model, rule)?;
            direction::chains_readable(model, rule)?;
            let [sources, _] = selection::dependency_sides(rule, model.contract().components());
            observed().any(|(_, module)| sources.matches(module.name()))
        }
        Rule::SiblingIsolation(rule) => observed().any(|(_, module)| {
            rule.members()
                .iter()
                .any(|member| in_scope(module.name(), member.as_text()))
        }),
        // `_layer_order_evaluation_facts`: the selected components; the receipt cites the
        // contract file (`_layer_order_evidence`). The layer gaps are a cause of the state.
        Rule::LayerOrder(rule) => {
            // AD-385: the receipt of an inside rule cites the file of the inside contract.
            if model.is_mount() {
                return Err(Part::MountedLayerOrder.into());
            }
            let digest = model.contract().digest().as_text();
            if model.graph().settings().contract_evidence(digest).is_none() {
                return Err(Part::ContractSource.into());
            }
            !selection::layer_components(model.contract(), rule).is_empty()
        }
        // `scope_receipts_complete` reads the scan roots: `receipts::requires` (slice S7).
        Rule::CompleteRequires(rule) => {
            let found = direction::crossings(model, rule);
            if direction::published_impl(&found) {
                return Err(Reason::NotComplete(Cause::published_impl()));
            }
            undecided(direction::undecided(found.iter().map(|c| c.judged)))?;
            true
        }
        // AD-670: an item that another component may use without a proven import holds it back.
        Rule::UnusedPublic(rule) => crate::published::receipt(model, rule)?,
        other @ (Rule::CatalogArgument(_)
        | Rule::CatalogUse(_)
        | Rule::ForbiddenEffectUnderCondition(_)
        | Rule::AllowedDependency(_)
        | Rule::BoundaryTypes(_)
        | Rule::SymbolPlacement(_)
        | Rule::CallOwner(_)
        | Rule::ForbiddenCallArgument(_)
        | Rule::ProtocolDeclarations(_)
        | Rule::SourceOwnership(_)
        | Rule::NoComponentCycles(_)
        | Rule::BoundedNumericOperand(_)) => {
            // `receipts::cycle` gives the receipt of `no_component_cycles` (slice S7).
            return Err(Reason::Unsupported(Unsupported::Rule(kind_of(other))));
        }
    };
    if selected {
        Ok(())
    } else {
        Err(Reason::NoSubjects)
    }
}

fn file_size_receipt(model: &Model, rule: &archkeel_contract::FileSize) -> Result<bool, Reason> {
    let sizes = model
        .file_size(rule)
        .ok_or_else(|| Reason::MissingSource("no file size inventory".to_owned()))?;
    if let Some(problem) = &sizes.listing_error {
        return Err(Reason::MissingSource(problem.clone()));
    }
    if let Some(path) = sizes.unreadable.first() {
        return Err(Reason::MissingSource(format!("read {path} as UTF-8")));
    }
    Ok(!sizes.lines.is_empty())
}

/// An undecided position is a fact: the reference engine gives UNKNOWN (`_rule_status`).
fn undecided(count: usize) -> Result<(), Reason> {
    if count > 0 {
        Err(Reason::NotComplete(Cause::Undecided(count)))
    } else {
        Ok(())
    }
}

/// Whether unresolved dynamic imports can reach a rule kind.
pub(crate) fn reads_dynamic_imports(kind: RuleKind) -> bool {
    !matches!(
        kind,
        RuleKind::CompleteAssignment
            | RuleKind::FileSize
            | RuleKind::RootLayout
            | RuleKind::LayerOrder
            | RuleKind::AllowedDependency
            | RuleKind::ForbiddenConstruct
    )
}

/// The unresolved dynamic imports that reach the rule (`dynamic_dependency_limits`).
pub(crate) fn dynamic_imports<'m, 'r>(
    model: &'m Model,
    rule: &'r Rule,
) -> impl Iterator<Item = &'m str> + use<'m, 'r> {
    let reaches = move |source: Source<'_>| match rule {
        Rule::ExternalDependencyScope(rule) => {
            !(rule
                .exact_sources()
                .iter()
                .any(|exact| exact.as_text() == source.module)
                || rule
                    .allowed_sources()
                    .iter()
                    .any(|allowed| in_scope(source.module, allowed.as_text())))
        }
        Rule::CompleteExternalScope(rule) => in_scope(source.module, rule.source().as_text()),
        // Slice S5 (AD-380): a rule that leaves out type-only imports does not see a type-only
        // limit (`rule_support.py:200`). An `indirect` rule reads a module on any chain (AD-1085).
        Rule::ForbiddenDependency(rule) => {
            let [sources, _] = selection::dependency_sides(rule, model.contract().components());
            let first = sources.matches(source.module)
                && !rule
                    .allowed_sources()
                    .iter()
                    .any(|a| a.as_text() == source.module);
            (first || *rule.indirect()) && !(source.type_only && !rule.include_type_checking())
        }
        Rule::SiblingIsolation(rule) => {
            rule.members()
                .iter()
                .any(|member| in_scope(source.module, member.as_text()))
                && !(source.type_only && !rule.include_type_checking())
        }
        Rule::CompleteRequires(rule) => {
            owner_of(model.components(), source.module).is_some()
                && !(source.type_only && !rule.include_type_checking())
        }
        Rule::InterfaceBoundary(rule) => {
            owner_of(model.components(), source.module).is_some()
                && !(source.type_only && !rule.include_type_checking())
        }
        // Slice S7: a module cycle can close through any module; a component cycle through an
        // owned module. The type-only flag does not narrow a cycle rule.
        Rule::NoComponentCycles(rule) => {
            *rule.level() == CycleLevel::Module
                || owner_of(model.components(), source.module).is_some()
        }
        other => reads_dynamic_imports(kind_of(other)),
    };
    model
        .graph()
        .observed()
        .dynamic_imports
        .iter()
        .filter(move |limit| {
            // `dynamic_dependency_limits(source_modules=...)`: a mount reads only the limits of
            // its domain. A limit without a source module stops the reference engine.
            limit.source.as_deref().is_none_or(|module| {
                model.selects(module)
                    && reaches(Source {
                        module,
                        type_only: limit.type_only(),
                    })
            })
        })
        .map(|limit| limit.id.as_str())
}

/// The source module of a dynamic import limit and its type-only flag.
struct Source<'a> {
    module: &'a str,
    type_only: bool,
}

/// The reason of an incomplete state for one rule. A coverage gap holds `complete_requires`:
/// the core cannot prove the dependency scope. The former host could accept such a gap (AD-418).
/// Other gaps keep their existing treatment when the runtime could carry the host proof.
pub(crate) fn rescued(model: &Model, rule: &Rule, reason: &Reason) -> Reason {
    if matches!(reason, Reason::Incomplete(Incomplete::CoverageGaps { .. }))
        && matches!(rule, Rule::CompleteRequires(_))
        && model.graph().observed().scope_receipt
    {
        return Cause::DependencyScopeUnproven.into();
    }
    let accepted = matches!(
        reason,
        Reason::Incomplete(Incomplete::UnknownImports(_)) | Reason::NotComplete(Cause::PairGaps(_))
    );
    let carried = model.graph().observed().scope_receipt;
    if accepted && carried && matches!(rule, Rule::CompleteRequires(_)) {
        Part::ScopedRequires.into()
    } else {
        reason.clone()
    }
}

/// Exception entries that no subject of the rule uses (AD-1070).
/// Each matcher reads subjects before exceptions, so the check and verdict share their definition.
pub fn unused_allowances(model: &Model, rule: &Rule) -> Vec<UnusedAllowance> {
    match rule {
        Rule::ForbiddenDependency(rule) => direction::unused_dependency_allowances(model, rule),
        Rule::ExternalDependencyScope(rule) => direction::unused_scope_allowances(model, rule),
        Rule::ForbiddenConstruct(rule) => construct_match::unused_allowances(model, rule),
        _ => Vec::new(),
    }
}
