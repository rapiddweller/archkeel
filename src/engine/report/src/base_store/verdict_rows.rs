// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Projection of Verification summary, rule rationales, rule verdicts, holds, limitations, and access conformance.

use std::collections::BTreeMap;

use archkeel_store::{
    BaseTables, LimitationRow, RationaleRow, RuleHoldRow, RuleVerdictRow, VerificationSummaryRow,
};
use serde_json::{Map, Value};

use super::finding_rows::{populate_gaps, populate_violations};
use super::location_index::{compact_json, opt_text, text_or};
use super::verdict_views::{
    build_rule_view, build_verdict_view, parse_rule_pair, status_exit_code, RuleViewContext,
};
use super::window_rows::populate_access_conformance;

pub(crate) fn populate_verdict_and_findings(
    doc: &Map<String, Value>,
    tables: &mut BaseTables,
    extra_site_digests: &mut BTreeMap<String, String>,
    site_paths: &mut Vec<(String, i64)>,
) -> Result<(), String> {
    let Some(verif) = doc.get("verification").and_then(Value::as_object) else {
        return Err("the core frame has no canonical verification".to_owned());
    };
    let locations = doc.get("locations").and_then(Value::as_object);
    let topology = doc.get("topology").and_then(Value::as_object);

    tables.verification_summary = Some(build_verification_summary(doc, verif, topology)?);
    populate_rationales(doc, &mut tables.rationale);
    let rule_kinds = populate_rule_verdicts_and_holds(doc, verif, tables)?;
    populate_violations(
        doc,
        verif,
        topology,
        &rule_kinds,
        &mut tables.violation,
        extra_site_digests,
        site_paths,
    )?;
    populate_gaps(
        doc,
        verif,
        locations,
        &mut tables.gap,
        &mut tables.gap_location,
    )?;
    populate_limitations(doc, &mut tables.limitation)?;
    populate_access_conformance(verif, locations, &mut tables.access_conformance, site_paths)?;
    Ok(())
}

pub(crate) fn populate_limitations(
    doc: &Map<String, Value>,
    out: &mut Vec<LimitationRow>,
) -> Result<(), String> {
    let Some(items) = doc.get("limitations").and_then(Value::as_array) else {
        return Ok(());
    };
    for (idx, item) in items.iter().enumerate() {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let evidence_ids = obj
            .get("evidence_ids")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        out.push(LimitationRow {
            seq: i64::try_from(idx).unwrap_or(i64::MAX),
            producer: text_or(obj.get("producer"), ""),
            cause: text_or(obj.get("cause"), ""),
            producer_version: text_or(obj.get("producer_version"), ""),
            reason: text_or(obj.get("reason"), ""),
            code: opt_text(obj.get("code")),
            file: opt_text(obj.get("file")),
            line: obj.get("line").and_then(Value::as_i64),
            col: obj
                .get("col")
                .or_else(|| obj.get("column"))
                .and_then(Value::as_i64),
            evidence_ids_json: compact_json(&evidence_ids)?,
        });
    }
    Ok(())
}

fn build_verification_summary(
    doc: &Map<String, Value>,
    verif: &Map<String, Value>,
    topology: Option<&Map<String, Value>>,
) -> Result<VerificationSummaryRow, String> {
    let status = text_or(verif.get("status").or_else(|| doc.get("status")), "UNKNOWN");
    let counts = verif.get("counts").and_then(Value::as_object);
    let count_pass = count_of(counts, "PASS");
    let count_fail = count_of(counts, "FAIL");
    let count_unknown = count_of(counts, "UNKNOWN");
    let count_cp = count_of(counts, "CONDITIONAL_PASS");
    let exit_code = status_exit_code(&status);
    let view = build_verdict_view(doc, &status);
    let scope = opt_text(verif.get("scope").or_else(|| doc.get("scope")));
    let scope_holds = scope.as_deref().map(|s| s == "complete");
    let eng_unavail = doc
        .get("engineering_unavailable")
        .filter(|v| !v.is_null())
        .map(compact_json)
        .transpose()?;
    let missing_pkgs = verif
        .get("missing_packages")
        .filter(|v| !v.is_null())
        .map(compact_json)
        .transpose()?;

    Ok(VerificationSummaryRow {
        kind: text_or(verif.get("kind"), "current"),
        mode: text_or(
            verif.get("mode").or_else(|| doc.get("mode")),
            "verification",
        ),
        status,
        exit_code,
        scope,
        scope_holds,
        premise: opt_text(verif.get("assumption").or_else(|| doc.get("premise"))),
        engineering_unavailable: eng_unavail,
        declared_rules_count: verif.get("declared_rules_count").and_then(Value::as_i64),
        builtin_checks_count: verif.get("builtin_checks_count").and_then(Value::as_i64),
        evaluated_rules_count: verif.get("evaluated_rules_count").and_then(Value::as_i64),
        rules_violated: count_fail,
        unknown_rules: count_unknown,
        findings_count: verif
            .get("findings_count")
            .and_then(Value::as_i64)
            .unwrap_or(0),
        gaps_count: verif.get("gaps_count").and_then(Value::as_i64).unwrap_or(0),
        count_pass,
        count_fail,
        count_unknown,
        count_conditional_pass: count_cp,
        complete: topology
            .and_then(|t| t.get("complete"))
            .and_then(Value::as_bool),
        truncated: topology
            .and_then(|t| t.get("truncated"))
            .and_then(Value::as_bool),
        total: topology
            .and_then(|t| t.get("total"))
            .and_then(Value::as_i64),
        observed_only: Some(false),
        missing_packages_json: missing_pkgs,
        verdict_view_json: Some(compact_json(&view)?),
    })
}

fn populate_rationales(doc: &Map<String, Value>, out: &mut Vec<RationaleRow>) {
    if let Some(map) = doc.get("rule_rationales").and_then(Value::as_object) {
        for (rule, text) in map {
            if let Some(t) = text.as_str() {
                out.push(RationaleRow {
                    rule: rule.clone(),
                    text: t.to_owned(),
                });
            }
        }
    }
}

fn populate_rule_verdicts_and_holds(
    doc: &Map<String, Value>,
    verif: &Map<String, Value>,
    tables: &mut BaseTables,
) -> Result<BTreeMap<String, String>, String> {
    let mut rule_kinds = BTreeMap::new();
    let explained = doc.get("explained").and_then(Value::as_object);
    let declared_reach = doc
        .get("fail_from_declared_reach")
        .and_then(Value::as_object);
    let ctx = RuleViewContext::new(doc, verif);
    for (rule, tuple_val) in doc
        .get("rules")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        let (kind, status) = parse_rule_pair(tuple_val);
        rule_kinds.insert(rule.clone(), kind.clone());
        let view = build_rule_view(rule, &kind, &status, &ctx);
        let why = explained.and_then(|m| opt_text(m.get(rule)));
        let reach = declared_reach
            .and_then(|m| m.get(rule))
            .filter(|v| !v.is_null())
            .map(compact_json)
            .transpose()?;
        tables.rule_verdict.push(RuleVerdictRow {
            id: rule.clone(),
            kind,
            status,
            reason: opt_text(view.get("reason")),
            why_undecided: why,
            fail_from_declared_reach_json: reach,
            body_json: compact_json(&view)?,
        });
    }
    for (rule, items) in doc
        .get("rule_holds")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        for (seq, hold) in items.as_array().into_iter().flatten().enumerate() {
            let Some(obj) = hold.as_object() else {
                continue;
            };
            let gap_ids = obj
                .get("gap_ids")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let total = i64::try_from(gap_ids.len()).unwrap_or(i64::MAX);
            tables.rule_hold.push(RuleHoldRow {
                rule: rule.clone(),
                seq: i64::try_from(seq).unwrap_or(i64::MAX),
                cause: text_or(obj.get("kind"), "other"),
                detail: opt_text(obj.get("reason")),
                gap_ids_json: compact_json(&gap_ids)?,
                gap_ids_total: total,
            });
        }
    }
    Ok(rule_kinds)
}

fn count_of(counts: Option<&Map<String, Value>>, key: &str) -> i64 {
    counts
        .and_then(|c| c.get(key))
        .and_then(Value::as_i64)
        .unwrap_or(0)
}

#[cfg(test)]
#[path = "../../../tests/unit/base_store/verdict_rows_tests.rs"]
mod tests;
