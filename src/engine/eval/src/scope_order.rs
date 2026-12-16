// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The one ordered list of the sources of doubt about a scope (AD-739). A rule and a whole run
//! read the same kinds of source. Each subject keeps every relevant hold in decision order.

use archkeel_contract::Rule;

use crate::dropped_gaps;
use crate::measured_limit::assess as assess_limit;
use crate::pair_reads::reads;
use crate::proof::{self, Scope};
use crate::receipts;
use crate::scope_receipt::{
    dynamic_imports, identity, pair_holds, receipt, rescued, scan_roots_for,
};
use archkeel_model::{Cause, Held, Model, Part, Reason};

/// What a scope proof is for: one rule of the contract, or the whole run.
#[derive(Clone, Copy)]
enum Subject<'a> {
    Rule(&'a Rule),
    Run(RunCoverage),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum RunCoverage {
    All,
    Written,
}

/// One source of doubt. Each is read for a rule or for the run, or for both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    /// The rule is a rule of this contract.
    Foreign,
    WrittenDoors,
    /// The receipt of an `interface_boundary` rule comes first: it states its own cause.
    InterfaceReceipt,
    /// The scope state that the model made one time: a fact that makes it incomplete, or a part
    /// that the core cannot read.
    State,
    /// A profile limit holds the subject when it reads the part that the limit names.
    ProfileLimit,
    /// A gap that states its effect holds the subject when it reads the effect.
    ScopedGaps,
    /// The page loads that this contract cannot decide.
    PageLoads,
    /// A kept pair gap holds only what it can change; a gap that the drop rule drops holds a rule
    /// as well when it can change it.
    PairGaps,
    /// The gaps that the drop rule drops, read for the whole run.
    DroppedGaps,
    /// A dynamic import that reaches the rule.
    DynamicImport,
    /// The receipt of the rule: it selects a module of the reply.
    Receipt,
}

/// The sources of a rule, in the order that the proof reads them. A fact that makes the scope
/// incomplete comes before a part that the core cannot read; the doubt sources of the rule come
/// before its receipt, so each kind states them.
const RULE_ORDER: [Source; 10] = [
    Source::Foreign,
    Source::WrittenDoors,
    Source::InterfaceReceipt,
    Source::State,
    Source::ProfileLimit,
    Source::ScopedGaps,
    Source::PageLoads,
    Source::PairGaps,
    Source::DynamicImport,
    Source::Receipt,
];

/// The sources of the whole run, in the order that the proof reads them.
const RUN_ORDER: [Source; 6] = [
    Source::State,
    Source::ProfileLimit,
    Source::PairGaps,
    Source::ScopedGaps,
    Source::PageLoads,
    Source::DroppedGaps,
];

/// What a source leaves for the end of the proof.
#[derive(Default)]
struct Carry {
    assessed_holds: Option<Vec<Reason>>,
    written_holds: Option<Vec<Reason>>,
    /// A part that the core cannot read: it ends the proof after every cause was read.
    unread: Vec<Part>,
    users_proven: bool,
    holds: Vec<Reason>,
}

/// Precomputed rule holds reused from rule evaluation so written coverage does not recompute crossings.
#[derive(Default)]
pub(crate) struct AssessedHolds {
    pub(crate) assessed: Option<Vec<Reason>>,
    pub(crate) written: Option<Vec<Reason>>,
}

/// The sources of a subject, in order.
fn order(subject: Subject<'_>) -> &'static [Source] {
    match subject {
        Subject::Rule(Rule::Limit(_)) => &[Source::Foreign, Source::Receipt],
        Subject::Rule(_) => &RULE_ORDER,
        Subject::Run(..) => &RUN_ORDER,
    }
}

/// Read the sources of `subject` in order. The first that holds is the cause.
/// Every source that holds `rule`, in the order of `RULE_ORDER`, then the part that the core cannot read. The
/// first one is the reason of the rule. The others are causes that the rule has as well: a baseline
/// keys them all, so the key of a rule does not move when the first cause is resolved and the next one is
/// shown (AD-1330). Empty when `rule` returns `Ok`.
#[cfg(test)]
pub(crate) fn rule_causes(model: &Model, rule: &Rule, users_proven: bool) -> Vec<Reason> {
    let id = archkeel_contract::head_of(rule).id().as_text();
    let scope = Scope::of(model);
    let precomputed = match rule {
        Rule::Limit(r) => AssessedHolds {
            assessed: Some(assess_limit(r, model.file_size(id), Some(model)).holds),
            written: None,
        },
        Rule::ForbiddenConstruct(r) => AssessedHolds {
            assessed: Some(crate::construct_match::assess(model, r).holds),
            written: None,
        },
        Rule::ForbiddenDependency(s) => AssessedHolds {
            assessed: Some(crate::direction::forbidden(id, s, model).1),
            written: None,
        },
        Rule::CompleteRequires(s) => {
            let out = crate::direction::requires(id, s, rule, model, &scope);
            AssessedHolds {
                assessed: Some(out.holds),
                written: Some(out.written_holds),
            }
        }
        _ => AssessedHolds::default(),
    };
    read_rule(model, rule, users_proven, &scope, precomputed)
}

pub(crate) fn read_rule(
    model: &Model,
    rule: &Rule,
    users_proven: bool,
    scope: &Scope,
    precomputed: AssessedHolds,
) -> Vec<Reason> {
    let subject = Subject::Rule(rule);
    let mut carry = Carry {
        users_proven,
        assessed_holds: precomputed.assessed,
        written_holds: precomputed.written,
        ..Carry::default()
    };
    for source in order(subject) {
        if let Err(reason) = read(model, *source, subject, &mut carry, scope) {
            if *source == Source::Foreign {
                return vec![reason];
            }
            carry.holds.push(reason);
        }
    }
    carry
        .holds
        .extend(carry.unread.into_iter().map(Reason::from));
    carry.holds
}

/// `Ok` when the model saw the whole scope of the run: no source holds and no part is unread.
#[cfg(test)]
pub(crate) fn run(model: &Model) -> Result<(), Reason> {
    run_causes(model, RunCoverage::All, &Scope::of(model))
        .0
        .into_iter()
        .next()
        .map_or(Ok(()), Err)
}

pub(crate) fn run_causes(
    model: &Model,
    coverage: RunCoverage,
    scope: &Scope,
) -> (Vec<Reason>, bool) {
    let subject = Subject::Run(coverage);
    let mut carry = Carry::default();
    for &source in order(subject) {
        if let Err(reason) = read(model, source, subject, &mut carry, scope) {
            carry.holds.push(reason);
        }
    }
    carry
        .holds
        .extend(carry.unread.into_iter().map(Reason::from));
    // The mounted aggregate does not certify the scope of each underlying pair.
    let complete = !scope
        .holds
        .iter()
        .any(|reason| matches!(reason, Reason::NotComplete(Cause::PairGaps(_))));
    (carry.holds, complete)
}

/// Read one source for a subject. The match lists every source and has no catch-all arm.
fn read(
    model: &Model,
    source: Source,
    subject: Subject<'_>,
    carry: &mut Carry,
    scope: &Scope,
) -> Result<(), Reason> {
    match source {
        Source::Foreign => foreign(model, subject),
        Source::WrittenDoors => {
            if let Some(found) = carry.written_holds.take() {
                carry.holds.extend(found);
            } else if let Subject::Rule(rule) = subject {
                carry
                    .holds
                    .extend(crate::written_coverage::holds(model, rule, scope));
            }
            Ok(())
        }
        Source::InterfaceReceipt => {
            interface_receipt(model, subject, carry);
            Ok(())
        }
        Source::State => {
            state(model, subject, carry, scope);
            Ok(())
        }
        Source::ProfileLimit => {
            profile_limit(model, subject, carry);
            Ok(())
        }
        Source::ScopedGaps => scoped_gaps(model, subject, scope),
        Source::PageLoads => match subject {
            Subject::Rule(rule) if !crate::gap_effects::reads_profile_page_loads(model, rule) => {
                Ok(())
            }
            Subject::Run(RunCoverage::Written) => Ok(()),
            _ => crate::gap_effects::page_load_hold(model).map_or(Ok(()), Err),
        },
        Source::PairGaps => pair_gaps(model, subject, carry),
        Source::DroppedGaps => dropped(model, subject),
        Source::DynamicImport => dynamic(model, subject),
        Source::Receipt => {
            rule_receipt(model, subject, carry);
            Ok(())
        }
    }
}

fn foreign(model: &Model, subject: Subject<'_>) -> Result<(), Reason> {
    match subject {
        Subject::Run(..) => Ok(()),
        Subject::Rule(rule) if model.contract().rules().contains(rule) => Ok(()),
        Subject::Rule(rule) if model.default_rules().contains(rule) => Ok(()),
        Subject::Rule(_) => Err(Part::ForeignRule.into()),
    }
}

fn interface_receipt(model: &Model, subject: Subject<'_>, carry: &mut Carry) {
    let Subject::Rule(full_rule @ Rule::InterfaceBoundary(rule)) = subject else {
        return;
    };
    use archkeel_facts::envelope::LimitSupport;
    use archkeel_model::{InterfaceGap, InterfaceHold};
    if !crate::limits::non_written_evidence(model, full_rule)
        .iter()
        .all(|graph| {
            graph
                .observed()
                .profile_limits()
                .is_some_and(|p| p.interface_boundary == LimitSupport::Supported)
        })
    {
        carry.holds.push(Reason::Interface(InterfaceHold::bare(
            InterfaceGap::PublicationSurface,
        )));
    }
    if let Some(hold) =
        InterfaceHold::of(crate::provider_door::unresolved_publications(model, rule).into_iter())
    {
        carry.holds.push(Reason::Interface(hold));
    }
}

fn state(model: &Model, subject: Subject<'_>, carry: &mut Carry, scope: &Scope) {
    match subject {
        Subject::Rule(rule) => {
            let reads_edges_or_code = crate::gap_effects::reads_edges_or_code(model, rule);
            let (holds, unread) = scope.rule_state(model, rule, reads_edges_or_code);
            if crate::needed::reads_type_bindings(archkeel_contract::kind_of(rule)) {
                carry.holds.extend(scope.binding_holds.iter().cloned());
            }
            for reason in holds {
                // A foreign contract reference cannot change the measured children of a local root.
                // Keep the hold on the run and rules that can read the reference.
                if matches!(rule, Rule::RootLayout(_))
                    && matches!(reason, Reason::NotComplete(Cause::OutsideNamespace(_)))
                {
                    continue;
                }
                retain_reason(model, rule, reason, &mut carry.holds);
            }
            carry.unread.extend(unread);
        }
        Subject::Run(_) => {
            carry.holds.extend(scope.holds.iter().cloned());
            carry.holds.extend(scope.binding_holds.iter().cloned());
            carry.unread.extend(scope.unread.iter().cloned());
        }
    }
}

// AD-500, AD-644: a profile limit holds the subject when it reads the part that it limits.
fn profile_limit(model: &Model, subject: Subject<'_>, carry: &mut Carry) {
    match subject {
        Subject::Rule(rule) => {
            proof::hold_rule(model, rule, &mut carry.holds, &mut carry.unread);
        }
        Subject::Run(..) => {
            proof::hold_run(model, &mut carry.holds, &mut carry.unread);
        }
    }
}

// AD-564: a gap that states its effect holds the subject when it reads the effect.
fn scoped_gaps(model: &Model, subject: Subject<'_>, scope: &Scope) -> Result<(), Reason> {
    let found = match subject {
        Subject::Rule(rule) => crate::gap_effects::held(model, rule, &scope.browser_reads),
        Subject::Run(RunCoverage::All) => crate::gap_effects::every(model, &scope.outside_effects),
        Subject::Run(RunCoverage::Written) => None,
    };
    found.map_or(Ok(()), |scoped| {
        Err(Reason::NotComplete(Cause::ScopedGaps(scoped)))
    })
}

// Slice S7 (AD-384), AD-418: a rule reads the gap scope of its own reading (kept gaps, then the
// dropped gaps that can change it); the run reads each kept gap.
fn pair_gaps(model: &Model, subject: Subject<'_>, carry: &mut Carry) -> Result<(), Reason> {
    match subject {
        Subject::Rule(rule) => {
            for reason in pair_holds(model, rule, carry.users_proven) {
                retain_reason(model, rule, reason, &mut carry.holds);
            }
            Ok(())
        }
        Subject::Run(_) => {
            let kept = model
                .pairs()
                .iter()
                .filter(|gap| !crate::requires::pair_dropped(model, gap))
                .map(identity);
            Held::with_ids(kept).map_or(Ok(()), |held| {
                Err(Reason::NotComplete(Cause::PairGaps(held)))
            })
        }
    }
}

fn retain_reason(model: &Model, rule: &Rule, reason: Reason, holds: &mut Vec<Reason>) {
    let primary = rescued(model, rule, &reason);
    if primary != reason {
        holds.push(primary);
    }
    holds.push(reason);
}

// The gaps that the drop rule drops hold the run when they can change a rule of the contract; a
// rule reads them in `pair_gaps`.
fn dropped(model: &Model, subject: Subject<'_>) -> Result<(), Reason> {
    match subject {
        Subject::Rule(_) => Ok(()),
        Subject::Run(_) => {
            let rules = model.contract().rules();
            let dropped = model.pairs().iter().filter(|gap| {
                crate::requires::pair_dropped(model, gap)
                    && rules
                        .iter()
                        .any(|rule| dropped_gaps::holds(model, gap, rule, &reads(rule, model)))
            });
            Held::with_ids(dropped.map(identity)).map_or(Ok(()), |held| {
                Err(Reason::NotComplete(Cause::AllowedPairGaps(held)))
            })
        }
    }
}

fn dynamic(model: &Model, subject: Subject<'_>) -> Result<(), Reason> {
    match subject {
        Subject::Rule(rule)
            if dynamic_imports(model, rule).any(|id| !model.graph().windows().contains_key(id)) =>
        {
            Err(Reason::NotComplete(Cause::DynamicImport))
        }
        Subject::Rule(_) | Subject::Run(..) => Ok(()),
    }
}

fn rule_receipt(model: &Model, subject: Subject<'_>, carry: &mut Carry) {
    let Subject::Rule(rule) = subject else {
        return;
    };
    // After the receipt of the kind: a more specific reason (no subjects, a gap) comes first, the coverage after.
    // A joined graph lacks the authority that exists only per part: name each one that this kind reads.
    let evidence = crate::limits::rule_evidence(model, rule);
    let lost = |authority| evidence.iter().any(|graph| graph.authority_lost(authority));
    let joined: Vec<Reason> = crate::needed::authorities(rule)
        .iter()
        .filter(|authority| lost(**authority))
        .map(|authority| Cause::Receipt(authority.hold()).into())
        .chain(
            // The declared reach narrows effects that a rule reads; a joined graph keeps the narrowing and not the
            // declaration, so every rule that reads an effect names it.
            (lost(archkeel_model::Authority::TrojanHorseReach)
                && crate::gap_effects::reads_page_loads(model, rule))
            .then(|| Cause::Receipt(archkeel_model::Authority::TrojanHorseReach.hold()).into()),
        )
        .collect();
    let roots = || scan_roots_for(model, &evidence);
    let outside = crate::needed::needed(rule)
        .map(|needed| receipts::coverage(model, roots(), needed))
        .unwrap_or_default();
    match rule {
        Rule::NoComponentCycles(cycle) => {
            carry
                .holds
                .extend(receipts::cycle(model, cycle, &evidence, roots()))
        }
        Rule::InterfaceBoundary(_) => carry.holds.extend(receipts::interface(model, roots())),
        Rule::Limit(_)
        | Rule::CompleteRequires(_)
        | Rule::ForbiddenConstruct(_)
        | Rule::ForbiddenDependency(_) => {
            carry.holds.extend(
                carry.assessed_holds.take().unwrap_or_else(|| {
                    vec![Cause::Receipt("the rule assessment is missing").into()]
                }),
            );
            if matches!(rule, Rule::CompleteRequires(_)) {
                carry
                    .holds
                    .extend(receipts::requires(model, &evidence, roots()));
            }
        }
        _ => carry.holds.extend(receipt(model, rule)),
    }
    carry.holds.extend(outside);
    carry.holds.extend(joined);
    if let Rule::ForbiddenDependency(spec) = rule {
        if crate::profiles::crosses_profiles(model, spec) {
            let id = archkeel_contract::head_of(rule).id().as_text().to_owned();
            carry.holds.push(Cause::CrossProfileEdge(id).into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A source is read once for a subject, and a rule and a run share the sources that they both
    /// read: `State`, `ProfileLimit`, `ScopedGaps` and `PairGaps`.
    #[test]
    fn each_order_reads_a_source_once_and_both_read_the_shared_ones() {
        for order in [&RULE_ORDER[..], &RUN_ORDER[..]] {
            for (at, source) in order.iter().enumerate() {
                assert!(!order[at + 1..].contains(source));
            }
        }
        for shared in [
            Source::State,
            Source::ProfileLimit,
            Source::ScopedGaps,
            Source::PairGaps,
        ] {
            assert!(RULE_ORDER.contains(&shared) && RUN_ORDER.contains(&shared));
        }
    }

    /// The run reads a kept pair gap before a gap that states its effect; a rule reads the effect
    /// first, as before the one list. A fact that makes the scope incomplete comes first for both.
    #[test]
    fn the_orders_keep_the_readings_of_each_subject() {
        let at = |order: &[Source], source| order.iter().position(|s| *s == source).unwrap();
        assert!(at(&RUN_ORDER, Source::PairGaps) < at(&RUN_ORDER, Source::ScopedGaps));
        assert!(at(&RULE_ORDER, Source::ScopedGaps) < at(&RULE_ORDER, Source::PairGaps));
        assert_eq!(RUN_ORDER[0], Source::State);
        assert!(at(&RULE_ORDER, Source::State) < at(&RULE_ORDER, Source::ProfileLimit));
        assert!(at(&RULE_ORDER, Source::DynamicImport) < at(&RULE_ORDER, Source::Receipt));
    }
}
