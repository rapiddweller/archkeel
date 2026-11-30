// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The filter of a scan over the type reach (AD-1047).

// Consumer: the trait-impl, destructor and receiver gaps of `impl_flow` (AD-1047).

pub(crate) use crate::type_reach_facts::Declaration;
use crate::type_reach_facts::{Facts, Names, SelectedFacts, WrittenCall};
use crate::type_reach_fold::{Place, Reach};
use crate::type_reach_model::{Cause, Mode, Verdict};
use archkeel_facts::data::{DispatchHold, DispatchSite};
use archkeel_facts::type_reach::matrix;
use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

type Retention = (usize, Cause, Option<usize>);
type Decisions = BTreeMap<(String, String), Option<Retention>>;
type CallSite<'a> = (&'a str, &'a str, i64, i64);

/// Exact declarations shared by all configurations, indexed by the written call site.
pub(crate) struct WrittenCalls<'a>(BTreeMap<CallSite<'a>, &'a Declaration>);

impl WrittenCalls<'_> {
    pub(crate) fn at(&self, site: CallSite<'_>) -> Option<&Declaration> {
        self.0.get(&site).copied()
    }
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
    /// The declarations that each compiler configuration selects at the same written call site.
    pub(crate) fn written_calls(facts: &[Facts]) -> WrittenCalls<'_> {
        if !matrix().into_iter().all(|config| {
            let name = config.cfg_name();
            facts
                .iter()
                .any(|fact| fact.configuration.as_deref() == Some(&name))
        }) {
            return WrittenCalls(BTreeMap::new());
        }
        let mut builds = facts.iter().map(|fact| one_build(&fact.written));
        let Some(mut found) = builds.next() else {
            return WrittenCalls(BTreeMap::new());
        };
        for build in builds {
            found.retain(|site, known| {
                build
                    .get(site)
                    .is_some_and(|other| other.identity() == known.identity())
            });
        }
        WrittenCalls(found)
    }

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

    /// A selected edge with no other callee or open argument at the dot-call site.
    pub(crate) fn closed_method(&self, site: &SelectedFacts) -> bool {
        let key = (site.file.clone(), site.line, site.column);
        let callee = Some(site.impl_file.clone());
        self.models.iter().all(|model| {
            model.callees.get(&key).is_some_and(|place| {
                place.library
                    && !place.open
                    && place.callees.len() == 1
                    && place.callees.contains(&callee)
            })
        })
    }

    /// How many modules of the scan the facts name, over all configurations. Zero means that the facts
    /// are of another scan (another namespace or crate names): no pair can be decided.
    pub fn matched(&self) -> usize {
        self.matched
    }

    /// The calls that the compiler resolved to an impl in another scan module, in every
    /// configuration of the matrix. Two edges that a rule combines (a cycle) must come from one configuration,
    /// and an edge does not say which. A site that one configuration lacks stays a gap (AD-1136).
    pub(crate) fn selected(&self) -> Vec<SelectedFacts> {
        fn key(site: &SelectedFacts) -> (&str, &str, i64, i64) {
            (&site.from, &site.file, site.line, site.column)
        }
        let Some(first) = self.models.first() else {
            return Vec::new();
        };
        let sites: Vec<BTreeMap<_, Vec<_>>> = self
            .models
            .iter()
            .map(|model| {
                let mut sites = BTreeMap::<_, Vec<_>>::new();
                for site in &model.selected {
                    sites.entry(key(site)).or_default().push(site);
                }
                sites
            })
            .collect();
        let mut seen = BTreeSet::new();
        first
            .selected
            .iter()
            .filter_map(|site| {
                let at = key(site);
                let same_callee = |other: &&SelectedFacts| {
                    other.to == site.to
                        && other.imp == site.imp
                        && other.impl_file == site.impl_file
                };
                let mut agreed = true;
                for model in &sites {
                    let receipts = model
                        .get(&at)
                        .filter(|receipts| receipts.iter().any(same_callee))?;
                    agreed &= receipts
                        .iter()
                        .all(|other| same_callee(other) && other.operand == site.operand);
                }
                if !seen.insert((at, &site.to, &site.imp, &site.impl_file)) {
                    return None;
                }
                let mut found = site.clone();
                if !agreed {
                    found.operand = None;
                }
                Some(found)
            })
            .collect()
    }

    /// The compiler resolved the method call at `(file, line, column)` to a function that another file than
    /// `target` holds, in a library unit of every configuration with the same callee (AD-1185). The named doubt
    /// of the call is then settled: `Some(runs)`. `runs` is the execution doubt: a type argument of the call is
    /// open, is defined in `target`, or carries an impl from it, so code of `target` can still run (AD-1550).
    pub(crate) fn resolved_elsewhere(
        reach: Option<&Filter<'_>>,
        target: &str,
        (file, line, column): (&str, i64, i64),
        macro_site: Option<(i64, i64)>,
    ) -> Option<bool> {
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
        let witness = match macro_site {
            Some(site) => Some(first.macro_receipt.as_ref().filter(|(at, _)| *at == site)?),
            None => None,
        };
        let same = |p: Option<&Place>| {
            p.is_some_and(|p| {
                p.callees.len() == 1
                    && p.callees.contains(callee)
                    && witness.is_none_or(|proof| p.macro_receipt.as_ref() == Some(proof))
            })
        };
        let all: Vec<Option<&Place>> = std::iter::once(Some(first)).chain(places).collect();
        let held = all.iter().copied().all(same);
        let runs = |p: &Place| p.open || p.touch.contains(target);
        (held && callee.as_deref() != Some(target)).then(|| all.iter().flatten().any(|p| runs(p)))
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

fn one_build(calls: &[WrittenCall]) -> BTreeMap<CallSite<'_>, &Declaration> {
    let mut sites = BTreeMap::new();
    for call in calls {
        let site = (
            call.module.as_str(),
            call.file.as_str(),
            call.line,
            call.column,
        );
        let declaration = call.declaration.as_ref();
        sites
            .entry(site)
            .and_modify(|(prev, production): &mut (Option<&Declaration>, bool)| {
                if prev.map(Declaration::identity) != declaration.map(Declaration::identity) {
                    *prev = None;
                }
                *production |= !call.test;
            })
            .or_insert((declaration, !call.test));
    }
    sites
        .into_iter()
        .filter_map(|(site, (declaration, production))| production.then_some((site, declaration?)))
        .collect()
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
