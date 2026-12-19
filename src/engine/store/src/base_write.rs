// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! SQLite batch writers for Base-layer verification, window, coverage, and declaration tables.

use rusqlite::{ToSql, Transaction};

use crate::base_graph_write::write_graph_rows;
use crate::base_types::BaseTables;
use crate::error::StoreError;

/// Insert all Base-layer rows excluding `snapshot_meta`.
pub(crate) fn write_base_rows(tx: &Transaction<'_>, tables: &BaseTables) -> Result<(), StoreError> {
    write_summary_and_verdicts(tx, tables)?;
    write_windows_and_observations(tx, tables)?;
    write_coverage_and_sources(tx, tables)?;
    write_declared_rows(tx, tables)?;
    write_graph_rows(tx, tables)?;
    Ok(())
}

fn write_summary_and_verdicts(tx: &Transaction<'_>, tables: &BaseTables) -> Result<(), StoreError> {
    if let Some(s) = &tables.verification_summary {
        let mut stmt = tx.prepare(
            "INSERT INTO verification_summary (kind, mode, status, exit_code, scope, scope_holds, \
             premise, engineering_unavailable, declared_rules_count, builtin_checks_count, \
             evaluated_rules_count, rules_violated, unknown_rules, findings_count, gaps_count, \
             count_pass, count_fail, count_unknown, count_conditional_pass, complete, truncated, \
             total, observed_only, missing_packages_json, verdict_view_json) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, \
             ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25)",
        )?;
        let scope_holds = s.scope_holds.map(i64::from);
        let complete = s.complete.map(i64::from);
        let truncated = s.truncated.map(i64::from);
        let observed_only = s.observed_only.map(i64::from);
        stmt.execute(
            [
                &s.kind as &dyn ToSql,
                &s.mode,
                &s.status,
                &s.exit_code,
                &s.scope,
                &scope_holds,
                &s.premise,
                &s.engineering_unavailable,
                &s.declared_rules_count,
                &s.builtin_checks_count,
                &s.evaluated_rules_count,
                &s.rules_violated,
                &s.unknown_rules,
                &s.findings_count,
                &s.gaps_count,
                &s.count_pass,
                &s.count_fail,
                &s.count_unknown,
                &s.count_conditional_pass,
                &complete,
                &truncated,
                &s.total,
                &observed_only,
                &s.missing_packages_json,
                &s.verdict_view_json,
            ]
            .as_slice(),
        )?;
    }
    write_rationale_and_rules(tx, tables)?;
    write_findings(tx, tables)?;
    write_access_conformance(tx, tables)
}

fn write_rationale_and_rules(tx: &Transaction<'_>, tables: &BaseTables) -> Result<(), StoreError> {
    let mut stmt = tx.prepare("INSERT INTO rationale (rule, text) VALUES (?1, ?2)")?;
    for row in &tables.rationale {
        stmt.execute([&row.rule as &dyn ToSql, &row.text].as_slice())?;
    }

    let mut stmt = tx.prepare(
        "INSERT INTO rule_verdict (id, kind, status, reason, why_undecided, \
         fail_from_declared_reach_json, body_json) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )?;
    for row in &tables.rule_verdict {
        stmt.execute(
            [
                &row.id as &dyn ToSql,
                &row.kind,
                &row.status,
                &row.reason,
                &row.why_undecided,
                &row.fail_from_declared_reach_json,
                &row.body_json,
            ]
            .as_slice(),
        )?;
    }

    let mut stmt = tx.prepare(
        "INSERT INTO rule_hold (rule, seq, cause, detail, gap_ids_json, gap_ids_total) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?;
    for row in &tables.rule_hold {
        stmt.execute(
            [
                &row.rule as &dyn ToSql,
                &row.seq,
                &row.cause,
                &row.detail,
                &row.gap_ids_json,
                &row.gap_ids_total,
            ]
            .as_slice(),
        )?;
    }
    Ok(())
}

fn write_findings(tx: &Transaction<'_>, tables: &BaseTables) -> Result<(), StoreError> {
    let mut stmt = tx.prepare(
        "INSERT INTO violation (id, rule, finding_id, kind, status, source_component, \
         target_component, source, target, cause, observed_binding, contract_declaration, at, \
         body_json) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
    )?;
    for row in &tables.violation {
        stmt.execute(
            [
                &row.id as &dyn ToSql,
                &row.rule,
                &row.finding_id,
                &row.kind,
                &row.status,
                &row.source_component,
                &row.target_component,
                &row.source,
                &row.target,
                &row.cause,
                &row.observed_binding,
                &row.contract_declaration,
                &row.at,
                &row.body_json,
            ]
            .as_slice(),
        )?;
    }

    let mut stmt = tx.prepare(
        "INSERT INTO gap (id, kind, rule, subject, reason, at, part, body_json) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
    )?;
    for row in &tables.gap {
        stmt.execute(
            [
                &row.id as &dyn ToSql,
                &row.kind,
                &row.rule,
                &row.subject,
                &row.reason,
                &row.at,
                &row.part,
                &row.body_json,
            ]
            .as_slice(),
        )?;
    }

    let mut stmt = tx.prepare(
        "INSERT INTO gap_location (gap_id, seq, path, line, end_line, col) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?;
    for row in &tables.gap_location {
        stmt.execute(
            [
                &row.gap_id as &dyn ToSql,
                &row.seq,
                &row.path,
                &row.line,
                &row.end_line,
                &row.col,
            ]
            .as_slice(),
        )?;
    }

    let mut stmt = tx.prepare(
        "INSERT INTO limitation (seq, producer, cause, producer_version, reason, code, file, \
         line, col, evidence_ids_json) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
    )?;
    for row in &tables.limitation {
        stmt.execute(
            [
                &row.seq as &dyn ToSql,
                &row.producer,
                &row.cause,
                &row.producer_version,
                &row.reason,
                &row.code,
                &row.file,
                &row.line,
                &row.col,
                &row.evidence_ids_json,
            ]
            .as_slice(),
        )?;
    }

    Ok(())
}

fn write_access_conformance(tx: &Transaction<'_>, tables: &BaseTables) -> Result<(), StoreError> {
    let mut stmt = tx.prepare(
        "INSERT INTO access_conformance (id, rule, source_component, target_component, verdict, \
         fact_id, observed_binding, contract_declaration, granted_operation, reason, evidence_json) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
    )?;
    for row in &tables.access_conformance {
        stmt.execute(
            [
                &row.id as &dyn ToSql,
                &row.rule,
                &row.source_component,
                &row.target_component,
                &row.verdict,
                &row.fact_id,
                &row.observed_binding,
                &row.contract_declaration,
                &row.granted_operation,
                &row.reason,
                &row.evidence_json,
            ]
            .as_slice(),
        )?;
    }
    Ok(())
}

fn write_windows_and_observations(
    tx: &Transaction<'_>,
    tables: &BaseTables,
) -> Result<(), StoreError> {
    let mut stmt = tx.prepare(
        "INSERT INTO verification_window (rule, id, window_kind, component_kind, component_id, \
         file, line, approved, body_json) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
    )?;
    for row in &tables.verification_window {
        let approved = i64::from(row.approved);
        stmt.execute(
            [
                &row.rule as &dyn ToSql,
                &row.id,
                &row.window_kind,
                &row.component_kind,
                &row.component_id,
                &row.file,
                &row.line,
                &approved,
                &row.body_json,
            ]
            .as_slice(),
        )?;
    }

    let mut stmt =
        tx.prepare("INSERT INTO rule_window (rule, ids_json, body_json) VALUES (?1, ?2, ?3)")?;
    for row in &tables.rule_window {
        stmt.execute([&row.rule as &dyn ToSql, &row.ids_json, &row.body_json].as_slice())?;
    }

    let mut stmt = tx.prepare(
        "INSERT INTO window_pattern (rule, seq, pattern_id, body_json) VALUES (?1, ?2, ?3, ?4)",
    )?;
    for row in &tables.window_pattern {
        stmt.execute(
            [
                &row.rule as &dyn ToSql,
                &row.seq,
                &row.pattern_id,
                &row.body_json,
            ]
            .as_slice(),
        )?;
    }

    let mut stmt = tx.prepare("INSERT INTO window_inventory (rule, body_json) VALUES (?1, ?2)")?;
    for row in &tables.window_inventory {
        stmt.execute([&row.rule as &dyn ToSql, &row.body_json].as_slice())?;
    }

    write_premises_and_engineering(tx, tables)
}

fn write_premises_and_engineering(
    tx: &Transaction<'_>,
    tables: &BaseTables,
) -> Result<(), StoreError> {
    let mut stmt = tx.prepare(
        "INSERT INTO rule_premise (rule, seq, premise_id, kind, body_json) \
         VALUES (?1, ?2, ?3, ?4, ?5)",
    )?;
    for row in &tables.rule_premise {
        stmt.execute(
            [
                &row.rule as &dyn ToSql,
                &row.seq,
                &row.premise_id,
                &row.kind,
                &row.body_json,
            ]
            .as_slice(),
        )?;
    }

    let mut stmt = tx.prepare(
        "INSERT INTO engineering_observation (id, rule, effect, complete, body_json) \
         VALUES (?1, ?2, ?3, ?4, ?5)",
    )?;
    for row in &tables.engineering_observation {
        let complete = i64::from(row.complete);
        stmt.execute(
            [
                &row.id as &dyn ToSql,
                &row.rule,
                &row.effect,
                &complete,
                &row.body_json,
            ]
            .as_slice(),
        )?;
    }

    let mut stmt = tx.prepare(
        "INSERT INTO rust_indirect_call (seq, part, site_id, body_json) VALUES (?1, ?2, ?3, ?4)",
    )?;
    for row in &tables.rust_indirect_call {
        stmt.execute(
            [
                &row.seq as &dyn ToSql,
                &row.part,
                &row.site_id,
                &row.body_json,
            ]
            .as_slice(),
        )?;
    }

    let mut stmt = tx.prepare(
        "INSERT INTO collection_gap (seq, id, part, kind, reason, evidence_json, body_json) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )?;
    for row in &tables.collection_gap {
        stmt.execute(
            [
                &row.seq as &dyn ToSql,
                &row.id,
                &row.part,
                &row.kind,
                &row.reason,
                &row.evidence_json,
                &row.body_json,
            ]
            .as_slice(),
        )?;
    }
    Ok(())
}

fn write_coverage_and_sources(tx: &Transaction<'_>, tables: &BaseTables) -> Result<(), StoreError> {
    let mut stmt = tx.prepare(
        "INSERT INTO coverage_part (part, language, built_at_head, built_dirty, source_digest, \
         state_source, state_windows, state_source_calls, files_indexed, files_with_symbols, \
         files_with_calls, symbols_count, calls_count, imports_count, entry_points_json, \
         selected_files_json, source_call_limitations_json, inputs_count, gap_ids_json) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, \
         ?17, ?18, ?19)",
    )?;
    for row in &tables.coverage_part {
        let dirty = row.built_dirty.map(i64::from);
        stmt.execute(
            [
                &row.part as &dyn ToSql,
                &row.language,
                &row.built_at_head,
                &dirty,
                &row.source_digest,
                &row.state_source,
                &row.state_windows,
                &row.state_source_calls,
                &row.files_indexed,
                &row.files_with_symbols,
                &row.files_with_calls,
                &row.symbols_count,
                &row.calls_count,
                &row.imports_count,
                &row.entry_points_json,
                &row.selected_files_json,
                &row.source_call_limitations_json,
                &row.inputs_count,
                &row.gap_ids_json,
            ]
            .as_slice(),
        )?;
    }

    let mut stmt = tx.prepare("INSERT INTO source (path, digest) VALUES (?1, ?2)")?;
    for row in &tables.source {
        stmt.execute([&row.path as &dyn ToSql, &row.digest].as_slice())?;
    }

    let mut stmt = tx.prepare("INSERT INTO excluded (path) VALUES (?1)")?;
    for path in &tables.excluded {
        stmt.execute([path as &dyn ToSql].as_slice())?;
    }
    Ok(())
}

fn write_declared_rows(tx: &Transaction<'_>, tables: &BaseTables) -> Result<(), StoreError> {
    if let Some(rev) = &tables.contract_revision {
        let mut stmt = tx.prepare(
            "INSERT INTO contract_revision (digest, files_json, rules_json, declarations_json) \
             VALUES (?1, ?2, ?3, ?4)",
        )?;
        stmt.execute(
            [
                &rev.digest as &dyn ToSql,
                &rev.files_json,
                &rev.rules_json,
                &rev.declarations_json,
            ]
            .as_slice(),
        )?;
    }

    let mut stmt = tx.prepare(
        "INSERT INTO declared_layers (seq, part, layers_json, body_json) VALUES (?1, ?2, ?3, ?4)",
    )?;
    for row in &tables.declared_layers {
        stmt.execute(
            [
                &row.seq as &dyn ToSql,
                &row.part,
                &row.layers_json,
                &row.body_json,
            ]
            .as_slice(),
        )?;
    }

    let mut stmt = tx.prepare("INSERT INTO declared_uml (seq, body_json) VALUES (?1, ?2)")?;
    for row in &tables.declared_uml {
        stmt.execute([&row.seq as &dyn ToSql, &row.body_json].as_slice())?;
    }

    let mut stmt = tx.prepare(
        "INSERT INTO declared_document (path, component_id, body_json) VALUES (?1, ?2, ?3)",
    )?;
    for row in &tables.declared_document {
        stmt.execute([&row.path as &dyn ToSql, &row.component_id, &row.body_json].as_slice())?;
    }

    let mut stmt = tx.prepare("INSERT INTO declared_hold (seq, body_json) VALUES (?1, ?2)")?;
    for row in &tables.declared_hold {
        stmt.execute([&row.seq as &dyn ToSql, &row.body_json].as_slice())?;
    }
    Ok(())
}
