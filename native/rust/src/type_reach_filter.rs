// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The filter of a scan over the type reach (AD-1047).

// Consumer: the trait-impl, destructor and receiver gaps of `impl_flow` (AD-1047).

use crate::type_reach_facts::{Facts, Names, SelectedFacts};
use crate::type_reach_fold::Reach;
use crate::type_reach_model::{Cause, Mode, Verdict};
use archkeel_facts::data::{DispatchHold, DispatchSite};
use archkeel_facts::type_reach::matrix;
use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

type Retention = (usize, Cause, Option<usize>);
type Decisions = BTreeMap<(String, String), Option<Retention>>;

fn inactive(facts: &Facts, (file, line, column): (&str, i64, i64)) -> bool {
    facts
        .inactive_calls
        .get(file)
        .is_some_and(|sites| sites.contains(&(line, column)))
}

/// The filter of a scan: a pair is excluded only when every configuration excludes it (class hierarchy `dyn`,
/// all impls of the target). A pair without facts for its source stays. It reads facts only, never
/// the gaps, so the order of the candidates cannot change an answer.
pub struct Filter<'f> {
    models: Vec<Reach<'f>>,
    reaches: RefCell<Vec<BTreeMap<String, Option<Names>>>>,
    memo: RefCell<Decisions>,
    matched: usize,
}

impl<'f> Filter<'f> {
    /// The reason of the scan-wide gap when the facts name no module of the scan.
    pub fn no_module() -> &'static str {
        "The compiler type-reach facts name no module of this scan: the namespace or the crate names differ. Each trait-impl, destructor and receiver gap stays (AD-1047)."
    }
    /// One model for each configuration; `ordinary` names the non-binary modules of the scan.
    pub fn new(
        facts: &'f [Facts],
        ordinary: &BTreeSet<String>,
        exclude_tests: bool,
        binary_owner: impl Fn(&str, &str, Option<&str>) -> Result<String, Vec<String>>,
    ) -> Filter<'f> {
        let closed = closed_roots(facts);
        let models: Vec<Reach<'f>> = facts
            .iter()
            .map(|f| {
                let mut reach = Reach::new(f, ordinary, exclude_tests, &binary_owner);
                reach.closed_formatting.clone_from(&closed);
                reach
            })
            .collect();
        let reaches = RefCell::new(models.iter().map(|_| BTreeMap::new()).collect());
        let matched = models.iter().map(Reach::matched).sum();
        Filter {
            models,
            reaches,
            memo: RefCell::new(BTreeMap::new()),
            matched,
        }
    }

    /// How many modules of the scan the facts name, over all configurations. Zero means that the facts
    /// are of another scan (another namespace or crate names): no pair can be decided.
    pub fn matched(&self) -> usize {
        self.matched
    }

    /// The calls of `PartialEq::eq` that the compiler resolved to an impl in another scan module, in every
    /// configuration of the matrix. Two edges that a rule combines (a cycle) must come from one configuration,
    /// and an edge does not say which. A site that one configuration lacks stays a gap (AD-1136).
    pub(crate) fn selected(&self) -> Vec<&SelectedFacts> {
        let key = |s: &SelectedFacts| {
            (
                s.from.clone(),
                s.to.clone(),
                s.imp.clone(),
                s.file.clone(),
                s.impl_file.clone(),
                s.line,
                s.column,
            )
        };
        let Some((first, rest)) = self.models.split_first() else {
            return Vec::new();
        };
        let others: Vec<BTreeSet<_>> = rest
            .iter()
            .map(|m| m.selected.iter().map(key).collect())
            .collect();
        let mut seen = BTreeSet::new();
        let kept = first
            .selected
            .iter()
            .filter(|s| others.iter().all(|set| set.contains(&key(s))));
        kept.filter(|s| seen.insert(key(s))).collect()
    }

    /// The compiler resolved the method call at `(file, line, column)` to a function that another file than
    /// `target` holds, in a production unit of every active configuration with the same callee (AD-1185). The named doubt
    /// of the call is then settled: `Some(runs)`. `runs` is the execution doubt: a type argument of the call is
    /// open, is defined in `target`, or carries an impl from it, so code of `target` can still run (AD-1550).
    pub(crate) fn resolved_elsewhere(
        reach: Option<&Filter<'_>>,
        target: &str,
        (file, line, column): (&str, i64, i64),
    ) -> Option<bool> {
        let this = reach?;
        let key = (file.to_owned(), line, column);
        let first = this
            .models
            .iter()
            .find_map(|m| m.callees.get(&key).filter(|p| p.library))?;
        let mut one = first.callees.iter();
        let (Some(callee), None) = (one.next(), one.next()) else {
            return None;
        };
        if callee.as_deref() == Some(target) {
            return None;
        }
        let (mut omitted, mut open, mut touched) = (false, false, false);
        let mut exact = first.identities.len() == 1 && !first.identities.contains(&None);
        for model in &this.models {
            // A conditional workspace edge needs a configuration-aware graph before it can replace a hold.
            let absent = callee.is_none() && inactive(model.facts, (file, line, column));
            match model.callees.get(&key) {
                Some(p)
                    if (p.library || absent)
                        && p.callees.len() == 1
                        && p.callees.contains(callee) =>
                {
                    omitted |= !p.library;
                    open |= p.open;
                    touched |= p.touch.contains(target);
                    // A unioned call record proves coverage only when one production unit reads the file.
                    exact &= p.identities == first.identities
                        && (!p.library
                            || (!absent
                                && matches!(
                                    model.facts.file_features.get(file).map(Vec::as_slice),
                                    Some([Some(_)])
                                )));
                }
                None if absent => omitted = true,
                _ => return None,
            }
        }
        (!omitted || (exact && !open)).then_some(open || touched)
    }

    pub(crate) fn note_incomplete<'a>(
        reach: Option<&Filter<'_>>,
        pair: (&str, &str),
        reason: &'a str,
    ) -> Cow<'a, str> {
        let missing = reach.and_then(|filter| {
            filter
                .models
                .iter()
                .find_map(|m| Reach::incompleteness(m, pair))
        });
        match missing {
            Some(site) => Cow::Owned(format!("{reason}; compiler facts incomplete: {site}")),
            None => Cow::Borrowed(reason),
        }
    }

    /// True when no body of `a` can hold the self type of an impl of `b` that runs code.
    pub fn excluded(&self, a: &str, b: &str) -> bool {
        !self.models.is_empty() && Filter::retention(self, (a, b)).is_none()
    }

    fn retention(&self, (a, b): (&str, &str)) -> Option<Retention> {
        let key = (a.to_string(), b.to_string());
        if let Some(known) = self.memo.borrow().get(&key) {
            return *known;
        }
        let mut caches = self.reaches.borrow_mut();
        let kept = self
            .models
            .iter()
            .zip(caches.iter_mut())
            .enumerate()
            .find_map(
                |(config, (model, cache))| match model.decide((a, b), &Mode::Cha, cache) {
                    Verdict::Excluded => None,
                    Verdict::Kept(cause, imp) => Some((config, cause, imp)),
                },
            );
        self.memo.borrow_mut().insert(key, kept);
        kept
    }

    pub(crate) fn dispatch_hold(
        &self,
        pair: (&str, &str),
        (caller, candidate): (Option<DispatchSite>, Option<DispatchSite>),
    ) -> Option<DispatchHold> {
        let (config, cause, imp) = Filter::retention(self, pair)?;
        let model = self.models.get(config)?;
        let implementation = imp
            .and_then(|i| model.facts.impls.get(i))
            .and_then(|i| i.site.clone())
            .or(candidate);
        Some(DispatchHold {
            source: pair.0.to_owned(),
            target: pair.1.to_owned(),
            cause,
            configuration: model.facts.configuration.clone()?,
            detail: Reach::incompleteness(model, pair)
                .map(str::to_owned)
                .or_else(|| {
                    (cause == Cause::Reached)
                        .then(|| formatting_detail(&self.models, pair.0))
                        .flatten()
                }),
            caller,
            implementation,
        })
    }
}

fn formatting_detail(models: &[Reach<'_>], source: &str) -> Option<String> {
    models.iter().find_map(|model| {
        let (modules, _, _) = model.parts.get(source)?;
        let stop = model.facts.formatting.first_stop(modules)?;
        Some(format!(
            "{} in {}",
            stop,
            model.facts.configuration.as_deref()?
        ))
    })
}

fn closed_roots(facts: &[Facts]) -> Names {
    if !matrix().into_iter().all(|cfg| {
        facts
            .iter()
            .any(|f| f.configuration.as_deref() == Some(&cfg.cfg_name()))
    }) {
        return Names::new();
    }
    facts
        .iter()
        .map(|f| f.formatting.closed())
        .reduce(|mut known, current| {
            known.retain(|module| current.contains(module));
            known
        })
        .unwrap_or_default()
}

#[cfg(test)]
#[path = "type_reach_filter_tests.rs"]
mod tests;
