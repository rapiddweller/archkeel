// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The filter of a scan over the type reach (AD-1047).

// Consumer: the trait-impl, destructor and receiver gaps of `impl_flow` (AD-1047).

use crate::type_reach_facts::{Facts, Names, Operand, SelectedFacts};
use crate::type_reach_fold::Reach;
use crate::type_reach_model::{Cause, Mode, Verdict};
use archkeel_facts::type_reach::matrix;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

type Retention = (usize, Cause, Option<usize>);
type Decisions = BTreeMap<(String, String), Option<Retention>>;

/// One selected call with scan module names and evidence agreed by the builds.
pub(crate) struct SelectedCall<'a> {
    pub(crate) from: &'a str,
    pub(crate) to: &'a str,
    pub(crate) imp: &'a str,
    pub(crate) file: &'a str,
    pub(crate) impl_file: &'a str,
    pub(crate) line: i64,
    pub(crate) column: i64,
    pub(crate) receiver_publication: Option<&'a str>,
    operand: Option<&'a Operand>,
}

impl SelectedCall<'_> {
    pub(crate) fn operands(&self) -> impl Iterator<Item = &Operand> {
        self.operand.into_iter()
    }
}

/// The filter of a scan: a pair is excluded only when every configuration excludes it (class hierarchy `dyn`,
/// all impls of the target). A pair without source facts stays unless the artifact excludes its source.
/// It reads facts only, so the order of the gap candidates cannot change an answer.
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

    /// The calls that the compiler resolved to an impl in another scan module, in every
    /// configuration of the matrix. Two edges that a rule combines (a cycle) must come from one configuration,
    /// and an edge does not say which. A site that one configuration lacks stays a gap (AD-1136).
    pub(crate) fn selected_calls(&self) -> impl Iterator<Item = SelectedCall<'_>> {
        fn key(site: &SelectedFacts) -> (&str, &str, i64, i64) {
            (&site.from, &site.file, site.line, site.column)
        }
        let sites: Vec<BTreeMap<_, Vec<_>>> = self
            .models
            .iter()
            .map(|model| {
                let mut sites = BTreeMap::<_, Vec<_>>::new();
                for site in model.selected() {
                    sites.entry(key(site)).or_default().push(site);
                }
                sites
            })
            .collect();
        let mut seen = BTreeSet::new();
        self.models
            .first()
            .into_iter()
            .flat_map(Reach::selected)
            .filter_map(move |site| {
                let at = key(site);
                let same_callee = |other: &&SelectedFacts| {
                    other.to == site.to
                        && other.imp == site.imp
                        && other.impl_file == site.impl_file
                };
                let same_receiver = |other: &&SelectedFacts| {
                    !same_callee(other) || other.receiver_publication == site.receiver_publication
                };
                let mut agreed = true;
                let mut receiver_agreed = true;
                for model in &sites {
                    let receipts = model
                        .get(&at)
                        .filter(|receipts| receipts.iter().any(same_callee))?;
                    agreed &= receipts
                        .iter()
                        .all(|other| same_callee(other) && other.operand == site.operand);
                    receiver_agreed &= receipts.iter().all(same_receiver);
                }
                if !seen.insert((at, &site.to, &site.imp, &site.impl_file)) {
                    return None;
                }
                Some(SelectedCall {
                    from: &site.from,
                    to: &site.to,
                    imp: &site.imp,
                    file: &site.file,
                    impl_file: &site.impl_file,
                    line: site.line,
                    column: site.column,
                    receiver_publication: site
                        .receiver_publication
                        .as_deref()
                        .filter(|_| receiver_agreed),
                    operand: site.operand.as_ref().filter(|_| agreed),
                })
            })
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
                    Verdict::Kept(Cause::NoFacts, _)
                        if model.facts.inactive_sources.contains(a) =>
                    {
                        None
                    }
                    Verdict::Kept(cause, imp) => Some((config, cause, imp)),
                },
            );
        self.memo.borrow_mut().insert(key, kept);
        kept
    }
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
