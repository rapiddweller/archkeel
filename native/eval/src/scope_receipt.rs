// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The rule's scope receipt and the evidence it reads (AD-363, AD-378).
//! `scope_order.rs` reads these in order; `scope.rs` keeps the brand and the proof.

use archkeel_contract::{kind_of, CycleLevel, Rule, RuleKind};

use crate::pair_reads::{hold, intersects, missing_assignment, reads, sides_match, Reads};
use crate::requires::{pair_dropped, pair_permitted};
use crate::selection::{dependency_sides, layer_components, source_has_modules};
use crate::{dropped_gaps, published};
use archkeel_facts::profile_traits::Layout;
use archkeel_model::{
    in_scope, owner_of, Cause, Graph, Held, Incomplete, Model, PairGap, Part, Reason, Roots,
    Unsupported,
};

pub(crate) fn identity(gap: &PairGap) -> (&str, &str, &str) {
    (&gap.source, &gap.target, &gap.id)
}

/// True when `gap` belongs to a profile in `evidence` (or has an unobserved source module that
/// cannot be attributed to any excluded profile).
pub(crate) fn pair_in_evidence(model: &Model, evidence: &[&Graph], gap: &PairGap) -> bool {
    if evidence.is_empty() {
        return false;
    }
    let graph = model.graph();
    if !graph.is_mixed() {
        return true;
    }
    let in_ev = |profile: &str| {
        evidence
            .iter()
            .any(|g| g.settings().profile_name() == profile)
    };
    match graph.profile_of(&gap.source) {
        Some(source_profile) => {
            in_ev(source_profile) || graph.profile_of(&gap.target).is_some_and(in_ev)
        }
        None => true,
    }
}

/// True when `gap` is a legacy syntax-only target-less macro/derive gap (`source -> ""`) whose
/// profile already supplies authoritative compiler `written_doors` for `rule` (AD-2406).
fn superseded_syntax_gap(model: &Model, rule: &Rule, gap: &PairGap) -> bool {
    if !gap.target.is_empty() {
        return false;
    }
    model
        .graph()
        .evidence_of(&gap.source)
        .is_some_and(|graph| crate::limits::written_doors_supersede_syntax(rule, graph))
}

/// The gap scope of one rule, or the kept gaps that can change what it reads.
pub(crate) fn pair_holds(model: &Model, rule: &Rule, users_proven: bool) -> Vec<Reason> {
    let evidence = crate::limits::rule_evidence(model, rule);
    let reading = reads(rule, model);
    let pairs = model.pairs();
    let has_observed_dispatch = matches!(rule, Rule::UnusedPublic(_))
        && pairs
            .iter()
            .any(|gap| pair_in_evidence(model, &evidence, gap) && gap.observed && gap.dispatch);
    let reads_pair = published::reads_pair(model, rule, users_proven, has_observed_dispatch);
    let held = pairs
        .iter()
        .filter(|gap| pair_in_evidence(model, &evidence, gap))
        .filter(|gap| !superseded_syntax_gap(model, rule, gap))
        .filter(|gap| !pair_dropped(model, gap))
        .filter(|gap| {
            if gap.execution {
                return intersects(gap, &reading);
            }
            if let Reads::Modules(scope) = &reading {
                return missing_assignment(model, gap, scope);
            }
            reads_pair(gap.observed, gap.dispatch, (&gap.source, &gap.target))
                && (!matches!(rule, Rule::CompleteRequires(_)) || !pair_permitted(model, gap))
                && intersects(gap, &reading)
        });
    let named_evidence: Vec<&Graph> = evidence
        .iter()
        .copied()
        .filter(|graph| !crate::limits::written_doors_supersede_syntax(rule, graph))
        .collect();
    let named = matches!(reading, Reads::Interface | Reads::SourceNames(_))
        .then(|| open_sites(model, &named_evidence, &reading))
        .into_iter()
        .flatten();
    let kept = hold(&reading, held, named);
    let dropped = pairs
        .iter()
        .filter(|gap| pair_in_evidence(model, &evidence, gap))
        .filter(|gap| !superseded_syntax_gap(model, rule, gap))
        .filter(|gap| pair_dropped(model, gap))
        .filter(|gap| reads_pair(gap.observed, gap.dispatch, (&gap.source, &gap.target)))
        .filter(|gap| dropped_gaps::holds(model, gap, rule, &reading))
        .map(identity);
    kept.into_iter()
        .map(Cause::PairGaps)
        .chain(Held::with_ids(dropped).map(Cause::AllowedPairGaps))
        .map(Reason::from)
        .collect()
}

/// An observed module edge does not prove the publication of a separate name.
fn open_sites<'m>(
    model: &'m Model,
    evidence: &[&'m Graph],
    reading: &'m Reads<'_>,
) -> impl Iterator<Item = (&'m str, &'m str)> {
    let components = model.components();
    let profiles: Vec<&str> = evidence
        .iter()
        .map(|graph| graph.settings().profile_name())
        .collect();
    let is_mixed = model.graph().is_mixed();
    let empty = evidence.is_empty();
    model.graph().observed().named_sites().iter().filter_map(
        move |((source, target), name_free)| {
            if empty {
                return None;
            }
            if is_mixed {
                let in_ev = |module: &str| {
                    model
                        .graph()
                        .profile_of(module)
                        .is_none_or(|p| profiles.contains(&p))
                };
                if !in_ev(source) && !in_ev(target) {
                    return None;
                }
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
        },
    )
}

/// The scan proof of the model, checking `Layout::ProjectFiles` only on `evidence` (or every
/// profile when `evidence` is empty, e.g. `LayerOrder`).
pub(crate) fn scan_roots_for<'m>(
    model: &'m Model,
    evidence: &[&Graph],
) -> Result<Roots<'m>, Vec<Reason>> {
    let graph = model.graph();
    let roots = graph.settings().roots();
    let mut holds = Vec::new();
    if roots.is_none() {
        holds.push(Part::ScanRoots.into());
    }
    let project_files = if evidence.is_empty() {
        graph.every_profile(|graph| graph.observed().analysis().layout == Layout::ProjectFiles)
    } else {
        evidence
            .iter()
            .all(|graph| graph.observed().analysis().layout == Layout::ProjectFiles)
    };
    if !project_files {
        holds.push(Part::ScanLayout.into());
    }
    let Some(roots) = roots.filter(|_| holds.is_empty()) else {
        return Err(holds);
    };
    let files = graph
        .modules()
        .iter()
        .map(|(_, module)| (module.name(), module.file()))
        .collect();
    Ok(Roots::new(
        roots,
        files,
        graph.observed().namespace_packages(),
    ))
}

/// Find evidence that covers the selected subjects of a decided rule (AD-378).
pub(crate) fn receipt(model: &Model, rule: &Rule) -> Vec<Reason> {
    let modules = model.graph().modules();
    let observed = || modules.iter();
    let mut holds = Vec::new();
    let selected = match rule {
        Rule::CompleteAssignment(rule) | Rule::CompleteExternalScope(rule) => {
            source_has_modules(model, rule.source().as_text())
        }
        Rule::RootLayout(rule) => {
            observed().any(|(_, module)| in_scope(module.name(), rule.root().as_text()))
        }
        Rule::ExternalDependencyScope(rule) => {
            let selected = observed().next().is_some();
            if selected {
                holds.extend(
                    crate::external::dependency_named(model, rule.dependency().as_text()).err(),
                );
            }
            selected
        }
        Rule::InterfaceBoundary(_) => observed().next().is_some(),
        // The subjects are the declared signatures: a contract that declares none has nothing to judge.
        Rule::SignatureConformity(_) => !model.declared_signatures().is_empty(),
        Rule::SiblingIsolation(rule) => observed().any(|(_, module)| {
            rule.members()
                .iter()
                .any(|member| in_scope(module.name(), member.as_text()))
        }),
        // `_layer_order_evaluation_facts`: the selected components; the receipt cites the
        // contract file (`_layer_order_evidence`). The layer gaps are a cause of the state.
        Rule::LayerOrder(rule) => {
            let digest = model.contract().digest().as_text();
            if model.graph().settings().contract_evidence(digest).is_none() {
                holds.push(Part::ContractSource.into());
            }
            !layer_components(model.contract(), rule).is_empty()
        }
        // AD-670: an item that another component may use without a proven import holds it back.
        Rule::UnusedPublic(rule) => {
            holds.extend(published::receipt(model, rule));
            source_has_modules(model, rule.source().as_text())
        }
        other @ (Rule::CompleteRequires(_)
        | Rule::FileSize(_)
        | Rule::NoComponentCycles(_)
        | Rule::ForbiddenConstruct(_)
        | Rule::ForbiddenDependency(_)) => {
            return vec![Reason::Unsupported(Unsupported::Rule(kind_of(other)))];
        }
    };
    if !selected {
        holds.push(Reason::NoSubjects);
    }
    holds
}

pub(crate) fn file_size_receipt(model: &Model, rule: &archkeel_contract::FileSize) -> Vec<Reason> {
    let Some(sizes) = model.file_size(rule.head().id().as_text()) else {
        return vec![Reason::MissingSource("no file size inventory".to_owned())];
    };
    let mut holds: Vec<_> = sizes
        .listing_error
        .iter()
        .cloned()
        .map(Reason::MissingSource)
        .chain(
            sizes
                .unreadable
                .iter()
                .map(|path| Reason::MissingSource(format!("read {path} as UTF-8"))),
        )
        .collect();
    if holds.is_empty() && sizes.lines.is_empty() {
        holds.push(Reason::NoSubjects);
    }
    holds
}

/// Whether unresolved dynamic imports can reach a rule kind.
pub(crate) fn reads_dynamic_imports(kind: RuleKind) -> bool {
    !matches!(
        kind,
        RuleKind::CompleteAssignment
            | RuleKind::FileSize
            | RuleKind::RootLayout
            | RuleKind::LayerOrder
            | RuleKind::ForbiddenConstruct
            | RuleKind::SignatureConformity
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
            let [sources, _] = dependency_sides(rule);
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
    crate::limits::rule_evidence(model, rule)
        .into_iter()
        .flat_map(|graph| graph.observed().dynamic_imports())
        .filter(move |limit| {
            // `dynamic_dependency_limits(source_modules=...)`: a mount reads only the limits of
            // its domain. A limit without a source module stops the reference engine.
            limit.source.as_deref().is_none_or(|module| {
                reaches(Source {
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
        && model.graph().observed().scope_receipt()
    {
        return Cause::DependencyScopeUnproven.into();
    }
    let accepted = matches!(
        reason,
        Reason::Incomplete(Incomplete::UnknownImports(_)) | Reason::NotComplete(Cause::PairGaps(_))
    );
    let carried = model.graph().observed().scope_receipt();
    if accepted && carried && matches!(rule, Rule::CompleteRequires(_)) {
        Part::ScopedRequires.into()
    } else {
        reason.clone()
    }
}
