// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Builds the coverage rows and the pages of the rule-blocker audit (AD-1930).

use std::collections::BTreeMap;

use archkeel_facts::{door::UnresolvedCause, vocab::RouteWithheld};
use archkeel_model::{AbsentSymbol, Cause, CoverageGap, Reason, UnresolvedImport, Window};
use serde::Serialize;

use super::limits::MAX_RULES;

const AUDIT_PAGE_SIZE: usize = 100;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, ::schemars::JsonSchema)]
pub(super) struct Audit {
    total: usize,
    pages: Vec<Vec<AuditRow>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, ::schemars::JsonSchema)]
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
    written_cause: Option<WrittenCause>,
    first_action: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ::schemars::JsonSchema)]
#[serde(untagged)]
enum WrittenCause {
    Compiler(UnresolvedCause),
    Unattributed(UnattributedCause),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ::schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
enum UnattributedCause {
    CauseNotRecorded,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, ::schemars::JsonSchema)]
struct AuditSite {
    file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    line: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, ::schemars::JsonSchema)]
struct AuditRoute {
    source: String,
    target: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    withheld_at: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, ::schemars::JsonSchema)]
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

impl Audit {
    pub(super) fn append(&mut self, other: Self) {
        self.total += other.total;
        self.pages.extend(other.pages);
    }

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
            site: window.file.as_ref().map(|file| AuditSite {
                file: file.clone(),
                line: window.line,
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
        cause: Option<UnresolvedCause>,
        evidence: &[String],
        id: Option<&str>,
    ) -> Self {
        let label = cause.map_or("cause_not_recorded", UnresolvedCause::as_str);
        let name = name.map_or_else(String::new, |name| format!(": {name}"));
        Self {
            rule: rule.to_owned(),
            blocker: format!("unresolved Rust written site in {source}{name}: {label}"),
            id: id.map(str::to_owned),
            evidence: evidence.to_vec(),
            site: None,
            route: None,
            uml: None,
            written_cause: Some(cause.map_or(
                WrittenCause::Unattributed(UnattributedCause::CauseNotRecorded),
                WrittenCause::Compiler,
            )),
            first_action: if cause.is_some() {
                "Inspect the compiler binding for this written site."
            } else {
                "Inspect the binding and the route of this written site."
            },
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
            site: None,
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
pub(super) fn route_blocker(
    gap: impl std::fmt::Display,
    cause: Option<&(RouteWithheld, Option<String>)>,
) -> (String, Option<&str>) {
    match cause {
        None => (gap.to_string(), None),
        Some((class, at)) => (format!("{gap}: {}", class.as_str()), at.as_deref()),
    }
}

/// One coverage gap and the rules that it holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ::schemars::JsonSchema)]
pub(super) struct GapHolds {
    id: String,
    kind: String,
    reason: String,
    rules: Vec<String>,
    rules_total: usize,
    truncated: bool,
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
            })
        })
        .collect()
}

/// The rows of the unresolved Rust written sites of one rule, whatever its verdict.
pub(super) fn written_rows(rows: &mut Vec<AuditRow>, rule: &str, reason: &Reason) {
    let Reason::NotComplete(Cause::WrittenSites(sites)) = reason else {
        return;
    };
    rows.extend(sites.iter().map(|site| {
        AuditRow::written(
            rule,
            &site.source,
            site.name.as_deref(),
            site.written_cause,
            &site.evidence,
            site.site_id.as_deref(),
        )
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn written_cause_does_not_invent_compiler_attribution() {
        let evidence = vec!["EVD-1".to_owned()];
        for (cause, expected) in [
            (None, "cause_not_recorded"),
            (
                Some(UnresolvedCause::MissingCompilerBinding),
                "missing_compiler_binding",
            ),
        ] {
            let row = AuditRow::written("R", "app.a", Some("T"), cause, &evidence, Some("site"));
            let json = serde_json::to_value(row).unwrap();
            assert_eq!(json["written_cause"], expected);
            assert_eq!(json["evidence"], serde_json::json!(["EVD-1"]));
            assert_eq!(json["id"], "site");
        }
    }
}
