// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The one ordered list of the sources of doubt about a scope (AD-739). A rule and a whole run
//! read the same kinds of source; each subject has its fixed order, and the first source that holds
//! names the cause. `rule` (one rule) and `run` (the whole run) both walk this list, so a new
//! source has one reading. Keep every relevant hold in the order that the decision uses.

use archkeel_contract::Rule;

use crate::dropped_gaps;
use crate::pair_reads::reads;
use crate::proof::{self, Scope, State};
use crate::receipts;
use crate::scope_receipt::{dynamic_imports, identity, pair_holds, receipt, rescued, scan_roots};
use crate::window_effects::PairEffects;
use archkeel_model::{Cause, Held, Incomplete, Model, Part, Reason};

/// What a scope proof is for: one rule of the contract, or the whole run.
#[derive(Clone, Copy)]
enum Subject<'a> {
    Rule(&'a Rule),
    Run(RunCoverage, &'a PairEffects),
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
    /// A part that the core cannot read: it ends the proof after every cause was read.
    unread: Option<Part>,
    /// The part that a profile limit names, for the whole run.
    limited: Option<Part>,
    users_proven: bool,
    holds: Vec<Reason>,
}

/// The sources of a subject, in order.
fn order(model: &Model, subject: Subject<'_>) -> &'static [Source] {
    match subject {
        Subject::Rule(Rule::CompleteRequires(_) | Rule::InterfaceBoundary(_))
            if model.graph().written_doors().is_some() =>
        {
            &[Source::Foreign, Source::WrittenDoors, Source::PairGaps]
        }
        Subject::Rule(Rule::FileSize(_)) => &[Source::Foreign, Source::Receipt],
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
    let receipt = match rule {
        Rule::ForbiddenConstruct(rule) => Some(
            crate::construct_match::assess(model, rule)
                .receipt
                .err()
                .into_iter()
                .collect(),
        ),
        Rule::ForbiddenDependency(spec) => Some(
            crate::direction::forbidden(
                archkeel_contract::head_of(rule).id().as_text(),
                spec,
                model,
            )
            .1,
        ),
        Rule::CompleteRequires(spec) => Some(
            crate::direction::requires(
                archkeel_contract::head_of(rule).id().as_text(),
                spec,
                model,
            )
            .1,
        ),
        _ => None,
    };
    read_rule(model, rule, users_proven, &Scope::of(model, None), receipt)
}

pub(crate) fn read_rule(
    model: &Model,
    rule: &Rule,
    users_proven: bool,
    scope: &Scope,
    assessed_holds: Option<Vec<Reason>>,
) -> Vec<Reason> {
    let subject = Subject::Rule(rule);
    let mut carry = Carry {
        users_proven,
        assessed_holds,
        ..Carry::default()
    };
    for source in order(model, subject) {
        if let Err(reason) = read(model, *source, subject, &mut carry, scope) {
            carry.holds.push(reason);
        }
    }
    let mut found = carry.holds;
    found.extend(carry.unread.map(Reason::from));
    // Keep an import hold even when the primary coverage gap masks it.
    let imports = model.graph().unresolved_imports();
    if matches!(imports, [_, ..])
        && found
            .iter()
            .any(|reason| matches!(reason, Reason::Incomplete(Incomplete::CoverageGaps { .. })))
        && !crate::gap_effects::reads_layout_only(model, rule)
    {
        let missing = Reason::Incomplete(Incomplete::UnknownImports(imports.len()));
        if rescued(model, rule, &missing) == missing {
            found.push(missing);
        }
    }
    found
}

/// `Ok` when the model saw the whole scope of the run: no source holds and no part is unread.
#[cfg(test)]
pub(crate) fn run(model: &Model) -> Result<(), Reason> {
    run_causes(
        model,
        RunCoverage::All,
        &crate::window_effects::analyze(model),
        &Scope::of(model, None),
    )
    .0
    .into_iter()
    .next()
    .map_or(Ok(()), Err)
}

pub(crate) fn run_causes(
    model: &Model,
    coverage: RunCoverage,
    effects: &PairEffects,
    scope: &Scope,
) -> (Vec<Reason>, bool) {
    let subject = Subject::Run(coverage, effects);
    let mut carry = Carry::default();
    for &source in order(model, subject) {
        if let Err(reason) = read(model, source, subject, &mut carry, scope) {
            carry.holds.push(reason);
        }
    }
    carry
        .holds
        .extend(finish_run(&scope.run, carry.limited).err());
    // The mounted pair state can mask other state checks. Its pairs cannot clear that state.
    let complete = !matches!(
        scope.run,
        State::Incomplete(Reason::NotComplete(Cause::PairGaps(_)))
    );
    (carry.holds, complete)
}

fn finish_run(state: &State, limited: Option<Part>) -> Result<(), Reason> {
    match state {
        State::Unread(part) => Err(part.clone().into()),
        _ => limited.map_or(Ok(()), |part| Err(part.into())),
    }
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
            if let Subject::Rule(rule) = subject {
                carry
                    .holds
                    .extend(crate::written_coverage::holds(model, rule));
            }
            Ok(())
        }
        Source::InterfaceReceipt => interface_receipt(model, subject),
        Source::State => state(model, subject, carry, scope),
        Source::ProfileLimit => profile_limit(model, subject, carry),
        Source::ScopedGaps => scoped_gaps(model, subject),
        Source::PageLoads => match subject {
            Subject::Rule(rule) if !crate::gap_effects::reads_page_loads(model, rule) => Ok(()),
            Subject::Run(RunCoverage::Written, _) => Ok(()),
            _ => crate::gap_effects::page_load_hold(model).map_or(Ok(()), Err),
        },
        Source::PairGaps => pair_gaps(model, subject, carry),
        Source::DroppedGaps => dropped(model, subject),
        Source::DynamicImport => dynamic(model, subject),
        Source::Receipt => rule_receipt(model, subject, carry),
    }
}

fn foreign(model: &Model, subject: Subject<'_>) -> Result<(), Reason> {
    match subject {
        Subject::Rule(rule) if !model.contract().rules().contains(rule) => {
            Err(Part::ForeignRule.into())
        }
        Subject::Rule(_) | Subject::Run(..) => Ok(()),
    }
}

fn interface_receipt(model: &Model, subject: Subject<'_>) -> Result<(), Reason> {
    let Subject::Rule(Rule::InterfaceBoundary(rule)) = subject else {
        return Ok(());
    };
    use archkeel_facts::envelope::LimitSupport;
    use archkeel_model::{InterfaceGap, InterfaceHold};
    if !model
        .graph()
        .observed()
        .profile_limits()
        .is_some_and(|p| p.interface_boundary == LimitSupport::Supported)
    {
        return Err(Reason::Interface(InterfaceHold::bare(
            InterfaceGap::PublicationSurface,
        )));
    }
    if let Some(hold) =
        InterfaceHold::of(crate::provider_door::unresolved_publications(model, rule).into_iter())
    {
        return Err(Reason::Interface(hold));
    }
    if !model.graph().module_rows().any(|(id, _)| model.holds(id)) {
        return Err(Reason::NoSubjects);
    }
    Ok(())
}

fn state(
    model: &Model,
    subject: Subject<'_>,
    carry: &mut Carry,
    scope: &Scope,
) -> Result<(), Reason> {
    match (subject, &scope.run) {
        // An unresolved import that no gap names leaves an edge unknown, not a file or its owner. A
        // rule that reads only files reads the state without that cause, and every other cause of
        // the state stays (AD-1560).
        (
            Subject::Rule(rule),
            State::Incomplete(Reason::Incomplete(Incomplete::UnknownImports(_))),
        ) if crate::gap_effects::reads_layout_only(model, rule) => match &scope.layout {
            State::Incomplete(reason) => Err(reason.clone()),
            State::Unread(part) => {
                carry.unread = Some(part.clone());
                Ok(())
            }
            State::Complete => Ok(()),
        },
        (Subject::Rule(rule), State::Incomplete(reason)) => Err(rescued(model, rule, reason)),
        (Subject::Rule(_), State::Unread(part)) => {
            carry.unread = Some(part.clone());
            Ok(())
        }
        (Subject::Run(..), State::Incomplete(reason)) => Err(reason.clone()),
        (Subject::Rule(_), State::Complete)
        | (Subject::Run(..), State::Unread(_) | State::Complete) => Ok(()),
    }
}

// AD-500, AD-644: a profile limit holds the subject when it reads the part that it limits.
fn profile_limit(model: &Model, subject: Subject<'_>, carry: &mut Carry) -> Result<(), Reason> {
    match subject {
        Subject::Rule(rule) => {
            proof::hold_rule(model.contract(), model.graph(), rule, &mut carry.unread)
        }
        Subject::Run(..) => {
            carry.limited = proof::hold_run(model.contract(), model.graph())?;
            Ok(())
        }
    }
}

// AD-564: a gap that states its effect holds the subject when it reads the effect.
fn scoped_gaps(model: &Model, subject: Subject<'_>) -> Result<(), Reason> {
    let found = match subject {
        Subject::Rule(rule) => crate::gap_effects::held(model, rule),
        Subject::Run(RunCoverage::All, _) => crate::gap_effects::every(model),
        Subject::Run(RunCoverage::Written, _) => None,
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
            carry.holds.extend(
                pair_holds(model, rule, carry.users_proven)
                    .iter()
                    .map(|reason| rescued(model, rule, reason)),
            );
            Ok(())
        }
        Subject::Run(_, effects) => {
            let kept = model
                .pairs()
                .iter()
                .filter(|gap| !crate::requires::pair_dropped(model, gap))
                .filter(|gap| crate::window_effects::keeps_pair(model, gap, effects))
                .map(identity);
            holds(kept, Cause::PairGaps)
        }
    }
}

/// The pair gaps that hold, as the cause that `cause` makes of them; `Ok` for no gap.
fn holds<'a>(
    gaps: impl Iterator<Item = (&'a str, &'a str, &'a str)>,
    cause: impl Fn(Held) -> Cause,
) -> Result<(), Reason> {
    Held::with_ids(gaps).map_or(Ok(()), |held| Err(Reason::NotComplete(cause(held))))
}

// The gaps that the drop rule drops hold the run when they can change a rule of the contract; a
// rule reads them in `pair_gaps`.
fn dropped(model: &Model, subject: Subject<'_>) -> Result<(), Reason> {
    match subject {
        Subject::Rule(_) => Ok(()),
        Subject::Run(_, effects) => {
            let rules = model.contract().rules();
            let dropped = model.pairs().iter().filter(|gap| {
                crate::requires::pair_dropped(model, gap)
                    && crate::window_effects::keeps_pair(model, gap, effects)
                    && rules
                        .iter()
                        .any(|rule| dropped_gaps::holds(model, gap, rule, &reads(rule, model)))
            });
            holds(dropped.map(identity), Cause::AllowedPairGaps)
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

fn rule_receipt(model: &Model, subject: Subject<'_>, carry: &mut Carry) -> Result<(), Reason> {
    let Subject::Rule(rule) = subject else {
        return Ok(());
    };
    match rule {
        Rule::NoComponentCycles(cycle) => receipts::cycle(model, cycle, scan_roots(model))?,
        Rule::ForbiddenConstruct(_) | Rule::ForbiddenDependency(_) => {
            carry.holds.extend(
                carry.assessed_holds.take().ok_or_else(|| {
                    Reason::from(Cause::Receipt("the rule assessment is missing"))
                })?,
            );
        }
        Rule::InterfaceBoundary(_) => receipts::interface(model, scan_roots(model))?,
        Rule::CompleteRequires(_) => {
            let holds = carry
                .assessed_holds
                .take()
                .ok_or_else(|| Reason::from(Cause::Receipt("the rule assessment is missing")))?;
            if holds.is_empty() {
                receipts::requires(model, scan_roots(model))?;
            }
            carry.holds.extend(holds);
        }
        _ => receipt(model, rule)?,
    }
    Ok(())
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
                assert!(
                    !order[at + 1..].contains(source),
                    "{source:?} is read twice"
                );
            }
        }
        for shared in [
            Source::State,
            Source::ProfileLimit,
            Source::ScopedGaps,
            Source::PairGaps,
        ] {
            assert!(
                RULE_ORDER.contains(&shared) && RUN_ORDER.contains(&shared),
                "{shared:?}"
            );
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
