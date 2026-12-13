// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The pairs and the imports that hold a rule, as the `explain` part writes them: the origin of
//! each pair and the cause of each import of an interface rule (#2086, AD-1210). It decides nothing.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_facts::vocab::RouteWithheld;
use archkeel_model::{AbsentSymbol, InterfaceHold, PairOrigin};
use schemars::JsonSchema;
use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub(super) struct OriginCount {
    origin: &'static str,
    count: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
struct ClassCount {
    class: &'static str,
    count: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
struct ImportClass {
    gap: &'static str,
    #[serde(flatten)]
    count: ClassCount,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
struct Cause {
    kind: &'static str,
    at: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
struct ImportHold {
    source: String,
    target: String,
    name: Option<String>,
    gap: &'static str,
    class: &'static str,
    cause: Option<Cause>,
    evidence: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
struct Place {
    #[serde(flatten)]
    count: ClassCount,
    at: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub(super) struct InterfaceEvidence {
    classes: Vec<ImportClass>,
    imports: Vec<ImportHold>,
    imports_truncated: bool,
    places: Vec<Place>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
struct MissingSymbol {
    symbol: String,
    module: Option<String>,
    class: &'static str,
    at: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub(super) struct UmlEvidence {
    count: usize,
    kinds: Vec<String>,
    classes: Vec<ClassCount>,
    absent: Vec<MissingSymbol>,
}

/// The most places that one rule lists: the causes that hold the most imports.
const MAX_PLACES: usize = 10_000;

/// The pairs of the gap records, each once, in the order of their first record, with the origin
/// of that record when the rule states one.
pub(super) fn distinct(
    records: &[(String, String)],
    origins: &[PairOrigin],
) -> Vec<(String, String, Option<PairOrigin>)> {
    let mut seen = BTreeSet::new();
    let each = records.iter().enumerate();
    each.filter(|(_, pair)| seen.insert(*pair))
        .map(|(at, (source, target))| (source.clone(), target.clone(), origins.get(at).copied()))
        .collect()
}

/// The number of pairs of each origin.
pub(super) fn origin_counts(pairs: &[(String, String, Option<PairOrigin>)]) -> Vec<OriginCount> {
    let mut counts: BTreeMap<PairOrigin, usize> = BTreeMap::new();
    for origin in pairs.iter().filter_map(|(_, _, origin)| *origin) {
        *counts.entry(origin).or_default() += 1;
    }
    counts
        .into_iter()
        .map(|(origin, count)| OriginCount {
            origin: origin.word(),
            count,
        })
        .collect()
}

/// The held imports of an interface rule: counts per cause and a bounded list (AD-1210).
pub(super) fn interface_value(hold: &InterfaceHold) -> InterfaceEvidence {
    let class = |cause: Option<&(RouteWithheld, Option<String>)>| {
        cause.map_or("not_stated", |(cause, _)| cause.as_str())
    };
    let classes = hold.classes().map(|(gap, cause, count)| {
        let class = cause.map_or("not_stated", RouteWithheld::as_str);
        ImportClass {
            gap: gap.word(),
            count: ClassCount { class, count },
        }
    });
    let imports = hold.imports().iter().map(|held| ImportHold {
        source: held.source.clone(),
        target: held.target.clone(),
        name: held.name.clone(),
        gap: held.gap.word(),
        class: class(held.cause.as_ref()),
        cause: held.cause.as_ref().map(|(kind, at)| Cause {
            kind: kind.as_str(),
            at: at.clone(),
        }),
        evidence: held.evidence.clone(),
    });
    let mut places: Vec<_> = hold.places().collect();
    places.sort_by_key(|(_, at, count)| (std::cmp::Reverse(*count), *at));
    let places = places
        .into_iter()
        .take(MAX_PLACES)
        .map(|(cause, at, count)| Place {
            at: at.to_owned(),
            count: ClassCount {
                class: cause.as_str(),
                count,
            },
        });
    InterfaceEvidence {
        classes: classes.collect(),
        imports: imports.collect(),
        imports_truncated: hold.imports().len() < hold.total(),
        places: places.collect(),
    }
}

/// The assessments of a UML target that the core cannot decide: the kinds, and each symbol that
/// the inventory lacks with its module and the cause that an import states for it (#2242).
pub(super) fn uml_value(count: usize, kinds: &[String], absent: &[AbsentSymbol]) -> UmlEvidence {
    let class = |held: &AbsentSymbol| match (&held.module, &held.cause) {
        (None, _) => "no_module",
        (Some(_), None) => "no_cause_stated",
        (Some(_), Some((cause, _))) => cause.as_str(),
    };
    let mut classes: BTreeMap<&str, usize> = BTreeMap::new();
    for held in absent {
        *classes.entry(class(held)).or_default() += 1;
    }
    let absent_rows = absent.iter().map(|held| {
        let at = held.cause.as_ref().and_then(|(_, at)| at.as_ref());
        MissingSymbol {
            symbol: held.symbol.clone(),
            module: held.module.clone(),
            class: class(held),
            at: at.cloned(),
        }
    });
    UmlEvidence {
        count,
        kinds: kinds.to_vec(),
        classes: classes
            .into_iter()
            .map(|(class, count)| ClassCount { class, count })
            .collect(),
        absent: absent_rows.collect(),
    }
}
