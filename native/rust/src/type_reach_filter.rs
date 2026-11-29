// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The filter of a scan over the type reach (AD-1047).

// Consumer: the trait-impl, destructor and receiver gaps of `impl_flow` (AD-1047).

use crate::type_reach_facts::{Facts, Names, SelectedFacts};
use crate::type_reach_fold::{Place, Reach};
use crate::type_reach_model::{Mode, Verdict};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

/// The filter of a scan: a pair is excluded only when every configuration excludes it (class hierarchy `dyn`,
/// all impls of the target). A pair without facts for its source stays. It reads facts only, never
/// the gaps, so the order of the candidates cannot change an answer.
pub struct Filter<'f> {
    models: Vec<Reach<'f>>,
    reaches: RefCell<Vec<BTreeMap<String, Option<Names>>>>,
    memo: RefCell<BTreeMap<(String, String), bool>>,
    matched: usize,
    /// The first segment of the scan modules: a rustc path `app::b::S` is the lexical module `<namespace>.app.b`.
    namespace: String,
}

impl<'f> Filter<'f> {
    /// The reason of the scan-wide gap when the facts name no module of the scan.
    pub fn no_module() -> &'static str {
        "The compiler type-reach facts name no module of this scan: the namespace or the crate names differ. Each trait-impl, destructor and receiver gap stays (AD-1047)."
    }
    /// One model for each configuration; `known` names the modules of the scan.
    pub fn new(facts: &'f [Facts], known: &BTreeSet<String>) -> Filter<'f> {
        let models: Vec<Reach<'f>> = facts.iter().map(|f| Reach::new(f, known)).collect();
        let reaches = RefCell::new(models.iter().map(|_| BTreeMap::new()).collect());
        let matched = models.iter().map(|m| m.matched(known)).sum();
        let namespace = (known.iter().next())
            .and_then(|name| name.split('.').next())
            .unwrap_or_default()
            .to_owned();
        Filter {
            namespace,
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

    /// The places of one call, when the compiler resolved it to one callee file that every configuration holds in a
    /// library unit: all places, and the callee.
    fn uniform<'s>(
        reach: Option<&'s Filter<'_>>,
        (file, line, column): (&str, i64, i64),
    ) -> Option<(Vec<&'s Place>, Option<&'s str>)> {
        let this = reach?;
        let key = (file.to_owned(), line, column);
        let mut places = this
            .models
            .iter()
            .map(|m| m.callees.get(&key).filter(|p| p.library));
        let first = places.next()??;
        let mut one = first.callees.iter();
        let (Some(callee), None) = (one.next(), one.next()) else {
            return None;
        };
        let same = |p: Option<&Place>| {
            p.is_some_and(|p| p.callees.len() == 1 && p.callees.contains(callee))
        };
        let all: Vec<Option<&Place>> = std::iter::once(Some(first)).chain(places).collect();
        let held = all.iter().copied().all(same);
        held.then(|| (all.into_iter().flatten().collect(), callee.as_deref()))
    }

    /// The compiler resolved the method call at `(file, line, column)` to a function that another file than
    /// `target` holds, in a library unit of every configuration with the same callee (AD-1185). The named doubt
    /// of the call is then settled: `Some(runs)`. `runs` is the execution doubt: a type argument of the call is
    /// open, is defined in `target`, or carries an impl from it, so code of `target` can still run (AD-1550).
    pub(crate) fn resolved_elsewhere(
        reach: Option<&Filter<'_>>,
        target: &str,
        at: (&str, i64, i64),
    ) -> Option<bool> {
        let (places, callee) = Self::uniform(reach, at)?;
        let runs = |p: &Place| p.open || p.touch.contains(target);
        (callee != Some(target)).then(|| places.iter().any(|p| runs(p)))
    }

    /// The compiler confirmed that the method call at the place is the inherent member of the type `(lexical, ty)`,
    /// which lies in the file `target`, in every configuration (AD-1660). The use of the member is the named use:
    /// what an argument can run is the doubt of another pair, so it is not read here.
    pub(crate) fn confirmed(
        reach: Option<&Filter<'_>>,
        target: &str,
        at: (&str, i64, i64),
        (lexical, ty): (&str, &str),
    ) -> bool {
        let (Some((places, callee)), Some(this)) = (Self::uniform(reach, at), reach) else {
            return false;
        };
        let named = |p: &Place| {
            let mut one = p.types.iter();
            let (Some(Some(path)), None) = (one.next(), one.next()) else {
                return false;
            };
            path.rsplit_once("::").is_some_and(|(module, name)| {
                name == ty && format!("{}.{}", this.namespace, module.replace("::", ".")) == lexical
            })
        };
        callee == Some(target) && places.iter().all(|p| named(p))
    }

    /// True when no body of `a` can hold the self type of an impl of `b` that runs code.
    pub fn excluded(&self, a: &str, b: &str) -> bool {
        let key = (a.to_string(), b.to_string());
        if let Some(known) = self.memo.borrow().get(&key) {
            return *known;
        }
        let mut caches = self.reaches.borrow_mut();
        let each = self.models.iter().zip(caches.iter_mut());
        let all = each
            .map(|(m, cache)| m.decide((a, b), &Mode::Cha, cache))
            .all(|v| matches!(v, Verdict::Excluded));
        let excluded = all && !self.models.is_empty();
        self.memo.borrow_mut().insert(key, excluded);
        excluded
    }
}

#[cfg(test)]
#[path = "type_reach_filter_tests.rs"]
mod tests;
