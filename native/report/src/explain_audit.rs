// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Builds the coverage rows and the pages of the rule-blocker audit (AD-1930).

use std::collections::{BTreeMap, BTreeSet};

use archkeel_facts::{door::UnresolvedCause, vocab::RouteWithheld};
use archkeel_model::{
    AbsentSymbol, Cause, CoverageGap, Incomplete, Reason, UmlGap, UnresolvedImport, Window,
};
use serde::Serialize;

use super::limits::MAX_RULES;
use super::{ids_of, Held};

const AUDIT_PAGE_SIZE: usize = 100;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub(super) struct Audit {
    total: usize,
    pages: Vec<Vec<AuditRow>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub(super) struct AuditRow {
    rule: String,
    blocker: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    evidence: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    site: Option<AuditSite>,
    #[serde(skip_serializing_if = "Option::is_none")]
    route: Option<AuditRoute>,
    #[serde(skip_serializing_if = "Option::is_none")]
    uml: Option<AuditUml>,
    #[serde(skip_serializing_if = "Option::is_none")]
    written_cause: Option<UnresolvedCause>,
    first_action: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
struct AuditSite {
    file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    line: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
struct AuditRoute {
    source: String,
    target: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    withheld_at: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum AuditUml {
    AbsentSymbol {
        symbol: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        module: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        cause: Option<RouteWithheld>,
        #[serde(skip_serializing_if = "Option::is_none")]
        at: Option<String>,
    },
    UndecidedAssessments {
        count: usize,
        kinds: Vec<String>,
    },
}

fn gap_route(gap: &CoverageGap) -> Option<AuditRoute> {
    Some(AuditRoute {
        source: gap.source.clone()?,
        target: gap.module.clone()?,
        name: None,
        withheld_at: None,
    })
}

fn referring_site(gap: &CoverageGap) -> Option<AuditSite> {
    let site = gap.rust_dispatch.as_ref()?.caller.as_ref()?;
    Some(AuditSite {
        file: site.file.clone(),
        line: site.line,
    })
}

impl Audit {
    pub(super) fn of(rows: Vec<AuditRow>) -> Option<Self> {
        let total = Vec::len(&rows);
        (total > 0).then(|| {
            let mut rows = rows.into_iter();
            let pages = (0..total.div_ceil(AUDIT_PAGE_SIZE))
                .map(|_| rows.by_ref().take(AUDIT_PAGE_SIZE).collect())
                .collect();
            Self { total, pages }
        })
    }
}

impl AuditRow {
    pub(super) fn window(rule: &str, window: &Window, gap: Option<&CoverageGap>) -> Self {
        Self {
            rule: rule.to_owned(),
            blocker: window.cause.clone(),
            id: Some(window.id.clone()),
            evidence: window.evidence.clone(),
            site: gap.and_then(referring_site).or_else(|| {
                window.file.as_ref().map(|file| AuditSite {
                    file: file.clone(),
                    line: window.line,
                })
            }),
            route: gap.and_then(gap_route),
            uml: None,
            written_cause: None,
            first_action: window.action,
        }
    }

    pub(super) fn unresolved<'a>(
        rule: &'a str,
        imports: &'a [UnresolvedImport],
    ) -> impl Iterator<Item = Self> + 'a {
        imports.iter().map(move |import| Self {
            rule: rule.to_owned(),
            blocker: "Unresolved import".to_owned(),
            id: Some(import.id.clone()),
            evidence: import.evidence.clone(),
            site: None,
            route: Some(AuditRoute {
                source: import.source.clone(),
                target: import.target.clone(),
                name: None,
                withheld_at: None,
            }),
            uml: None,
            written_cause: None,
            first_action: "Provide the missing input for the referring site.",
        })
    }

    pub(super) fn import(
        rule: &str,
        blocker: String,
        evidence: &[String],
        source: &str,
        target: &str,
        name: Option<&str>,
        withheld_at: Option<&str>,
    ) -> Self {
        Self {
            rule: rule.to_owned(),
            blocker,
            id: None,
            evidence: evidence.to_vec(),
            site: None,
            route: Some(AuditRoute {
                source: source.to_owned(),
                target: target.to_owned(),
                name: name.map(str::to_owned),
                withheld_at: withheld_at.map(str::to_owned),
            }),
            uml: None,
            written_cause: None,
            first_action: "Provide the missing route evidence for the import.",
        }
    }

    pub(super) fn written(
        rule: &str,
        source: &str,
        name: Option<&str>,
        cause: UnresolvedCause,
        evidence: &[String],
    ) -> Self {
        let label = cause.as_str();
        let name = name.map_or_else(String::new, |name| format!(": {name}"));
        Self {
            rule: rule.to_owned(),
            blocker: format!("unresolved Rust written site in {source}{name}: {label}"),
            id: None,
            evidence: evidence.to_vec(),
            site: None,
            route: None,
            uml: None,
            written_cause: Some(cause),
            first_action: "Inspect the compiler binding for this written site.",
        }
    }

    pub(super) fn reason(rule: &str, blocker: String) -> Self {
        Self {
            rule: rule.to_owned(),
            blocker,
            id: None,
            evidence: Vec::new(),
            site: None,
            route: None,
            uml: None,
            written_cause: None,
            first_action: "Resolve the named blocker and run the scan again.",
        }
    }

    pub(super) fn gap(rule: &str, blocker: String, id: String, gap: Option<&CoverageGap>) -> Self {
        Self {
            rule: rule.to_owned(),
            blocker,
            evidence: gap.map_or_else(Vec::new, |gap| gap.evidence.clone()),
            site: gap.and_then(referring_site),
            route: gap.and_then(gap_route),
            uml: None,
            written_cause: None,
            id: Some(id),
            first_action: "Provide the missing input for the referring site.",
        }
    }
}

pub(super) fn audit_uml(
    rows: &mut Vec<AuditRow>,
    rule: &str,
    count: usize,
    kinds: &[String],
    absent: &[AbsentSymbol],
) {
    for symbol in absent {
        let (cause, at) = symbol
            .cause
            .as_ref()
            .map_or((None, None), |(cause, at)| (Some(*cause), at.clone()));
        rows.push(AuditRow {
            rule: rule.to_owned(),
            blocker: "Absent UML symbol".to_owned(),
            id: None,
            evidence: Vec::new(),
            site: None,
            route: None,
            uml: Some(AuditUml::AbsentSymbol {
                symbol: symbol.symbol.clone(),
                module: symbol.module.clone(),
                cause,
                at,
            }),
            written_cause: None,
            first_action: "Provide the missing source assessment for this UML symbol.",
        });
    }
    if let Some(count) = count.checked_sub(absent.len()).filter(|count| *count > 0) {
        rows.push(AuditRow {
            rule: rule.to_owned(),
            blocker: "Other undecided UML assessments".to_owned(),
            id: None,
            evidence: Vec::new(),
            site: None,
            route: None,
            uml: Some(AuditUml::UndecidedAssessments {
                count,
                kinds: kinds.to_vec(),
            }),
            written_cause: None,
            first_action: "Provide the missing assessments for the UML target.",
        });
    }
}

/// The blocker text of a held import and the module where its route is withheld.
pub(super) fn route_blocker<'a>(
    gap: impl std::fmt::Display,
    cause: Option<&'a (RouteWithheld, Option<String>)>,
) -> (String, Option<&'a str>) {
    match cause {
        None => (gap.to_string(), None),
        Some((class, at)) => (format!("{gap}: {}", class.as_str()), at.as_deref()),
    }
}

/// One coverage gap and the rules that it holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub(super) struct GapHolds {
    id: String,
    kind: String,
    reason: String,
    rules: Vec<String>,
    rules_total: usize,
    truncated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    rust_dispatch: Option<Box<archkeel_facts::data::DispatchHold>>,
}

pub(super) fn gap_holds(
    gaps: &[CoverageGap],
    rules_of: &BTreeMap<String, Vec<String>>,
) -> Vec<GapHolds> {
    gaps.iter()
        .filter_map(|gap| {
            let rules = rules_of.get(&gap.id)?;
            Some(GapHolds {
                id: gap.id.clone(),
                kind: gap.kind.clone(),
                reason: gap.title.clone(),
                rules_total: rules.len(),
                truncated: rules.len() > MAX_RULES,
                rules: rules.iter().take(MAX_RULES).cloned().collect(),
                rust_dispatch: gap.rust_dispatch.clone(),
            })
        })
        .collect()
}

pub(super) fn audit<'a>(
    gaps: &[CoverageGap],
    unresolved_imports: &[archkeel_model::UnresolvedImport],
    causes: &BTreeMap<String, Reason>,
    (secondary, written): (&BTreeMap<String, Vec<Reason>>, &BTreeMap<String, Reason>),
    windows: &BTreeMap<String, Vec<archkeel_model::Window>>,
    links: impl Iterator<Item = (&'a String, &'a [String])>,
) -> Option<Audit> {
    let window_by_id: BTreeMap<_, _> = windows.values().flatten().map(|w| (&w.id, w)).collect();
    let gap_by_id: BTreeMap<_, _> = gaps.iter().map(|gap| (&gap.id, gap)).collect();
    let links: BTreeMap<_, _> = links.collect();
    let rules: BTreeSet<_> = causes
        .keys()
        .chain(windows.keys())
        .chain(written.keys())
        .chain(links.keys().copied())
        .collect();
    let mut rows = Vec::new();
    for rule in rules {
        let inventory = windows.get(rule).into_iter().flatten();
        let linked = links.get(rule).into_iter().flat_map(|ids| *ids);
        let read = linked.filter_map(|id| window_by_id.get(id).copied());
        let mut visited = BTreeSet::new();
        for window in inventory.chain(read) {
            if !visited.insert(window.id.clone()) {
                continue;
            }
            let gap = gap_by_id.get(&window.id).copied();
            rows.push(AuditRow::window(rule, window, gap));
        }
        let Some(first) = causes.get(rule) else {
            if let Some(held) = written.get(rule) {
                audit_reason(&mut rows, rule, held, gaps, &gap_by_id, &mut visited);
            }
            continue;
        };
        let reasons = match secondary.get(rule).map(Vec::as_slice) {
            Some(reasons @ [primary, ..]) if primary == first => reasons,
            _ => std::slice::from_ref(first),
        };
        let listed = reasons
            .iter()
            .any(|reason| matches!(reason, Reason::NotComplete(Cause::WrittenSites(_))));
        if let (false, Some(held)) = (listed, written.get(rule)) {
            audit_reason(&mut rows, rule, held, gaps, &gap_by_id, &mut visited);
        }
        for reason in reasons {
            if let (Reason::Incomplete(Incomplete::UnknownImports(_)), [_, ..]) =
                (reason, unresolved_imports)
            {
                rows.extend(AuditRow::unresolved(rule, unresolved_imports));
            } else {
                audit_reason(&mut rows, rule, reason, gaps, &gap_by_id, &mut visited);
            }
        }
    }
    Audit::of(rows)
}

fn audit_reason(
    rows: &mut Vec<AuditRow>,
    rule: &str,
    reason: &Reason,
    gaps: &[CoverageGap],
    gap_by_id: &BTreeMap<&String, &CoverageGap>,
    visited: &mut BTreeSet<String>,
) {
    let imports = match reason {
        Reason::Uml(UmlGap::Undecided {
            count,
            kinds,
            absent,
        }) => return audit_uml(rows, rule, *count, kinds, absent),
        Reason::NotComplete(Cause::WrittenSites(sites)) => {
            return rows.extend(sites.iter().map(|site| {
                let cause = site
                    .written_cause
                    .unwrap_or(UnresolvedCause::MissingCompilerBinding);
                AuditRow::written(
                    rule,
                    &site.source,
                    site.name.as_deref(),
                    cause,
                    &site.evidence,
                )
            }));
        }
        Reason::Interface(hold) => hold.all_imports(),
        Reason::NotComplete(Cause::ItemRoute(held)) => std::slice::from_ref(held.as_ref()),
        _ => &[],
    };
    if !imports.is_empty() {
        return rows.extend(imports.iter().map(|import| {
            let (blocker, at) = route_blocker(import.gap, import.cause.as_ref());
            let (source, target) = (&import.source, &import.target);
            AuditRow::import(
                rule,
                blocker,
                &import.evidence,
                source,
                target,
                import.name.as_deref(),
                at,
            )
        }));
    }
    let ids = ids_of(&Held::of(reason), gaps);
    if ids.is_empty() {
        rows.push(AuditRow::reason(rule, reason.to_string()));
    }
    for id in ids {
        if !visited.insert(id.clone()) {
            continue;
        }
        let gap = gap_by_id.get(&id).copied();
        let blocker = gap.map_or_else(|| reason.to_string(), |gap| gap.title.clone());
        rows.push(AuditRow::gap(rule, blocker, id, gap));
    }
}
