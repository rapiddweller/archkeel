// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! SQLite batch writers for Code-layer delta and code-index tables.

use std::collections::BTreeSet;

use rusqlite::{ToSql, Transaction};

use crate::base_graph_write::{
    write_elements, write_files_and_locations, write_relations_and_evidence,
};
use crate::code_types::CodeTables;
use crate::error::StoreError;

/// Insert all Code-layer rows excluding `snapshot_meta`.
pub(crate) fn write_code_rows(tx: &Transaction<'_>, tables: &CodeTables) -> Result<(), StoreError> {
    write_files_and_locations(tx, &tables.source_file, &tables.location)?;
    write_elements(tx, "code_element", &tables.code_element)?;
    write_relations_and_evidence(
        tx,
        "code_relation",
        "code_relation_evidence",
        &tables.code_relation,
        &tables.code_relation_evidence,
    )?;
    write_superseded(tx, &tables.code_superseded_relation)?;
    write_code_files(tx, tables)?;
    write_code_file_gaps(tx, tables)?;
    write_code_bodies(tx, tables)?;
    write_code_navigation(tx, tables)?;
    write_code_coverage(tx, tables)?;
    Ok(())
}

fn write_superseded(tx: &Transaction<'_>, ids: &[String]) -> Result<(), StoreError> {
    let unique: BTreeSet<&str> = ids.iter().map(String::as_str).collect();
    let mut stmt = tx.prepare("INSERT INTO code_superseded_relation (id) VALUES (?1)")?;
    for id in unique {
        stmt.execute([&id as &dyn ToSql].as_slice())?;
    }
    Ok(())
}

fn write_code_files(tx: &Transaction<'_>, tables: &CodeTables) -> Result<(), StoreError> {
    let mut rows: Vec<_> = tables.code_file.iter().collect();
    rows.sort_by(|a, b| a.path.cmp(&b.path).then_with(|| a.part.cmp(&b.part)));
    let mut stmt = tx.prepare(
        "INSERT INTO code_file (path, part, language, digest, status, reason, source_state, \
         source_calls_state, definitions, tests, imports, calls, unlinked_calls) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
    )?;
    for row in rows {
        stmt.execute(
            [
                &row.path as &dyn ToSql,
                &row.part,
                &row.language,
                &row.digest,
                &row.status,
                &row.reason,
                &row.source_state,
                &row.source_calls_state,
                &row.definitions,
                &row.tests,
                &row.imports,
                &row.calls,
                &row.unlinked_calls,
            ]
            .as_slice(),
        )?;
    }
    Ok(())
}

fn write_code_file_gaps(tx: &Transaction<'_>, tables: &CodeTables) -> Result<(), StoreError> {
    let mut rows: Vec<_> = tables.code_file_gap.iter().collect();
    rows.sort_by_key(|row| row.seq);
    let mut stmt = tx.prepare(
        "INSERT INTO code_file_gap (seq, path, part, kind, reason, line, end_line, col, \
         evidence_id, body) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
    )?;
    for row in rows {
        stmt.execute(
            [
                &row.seq as &dyn ToSql,
                &row.path,
                &row.part,
                &row.kind,
                &row.reason,
                &row.line,
                &row.end_line,
                &row.col,
                &row.evidence_id,
                &row.body,
            ]
            .as_slice(),
        )?;
    }
    Ok(())
}

fn write_code_bodies(tx: &Transaction<'_>, tables: &CodeTables) -> Result<(), StoreError> {
    let mut rows: Vec<_> = tables.code_body.iter().collect();
    rows.sort_by(|a, b| a.id.cmp(&b.id));
    let mut stmt = tx.prepare("INSERT INTO code_body (id, digest) VALUES (?1, ?2)")?;
    for row in rows {
        stmt.execute([&row.id as &dyn ToSql, &row.digest].as_slice())?;
    }
    Ok(())
}

fn write_code_navigation(tx: &Transaction<'_>, tables: &CodeTables) -> Result<(), StoreError> {
    let mut rows: Vec<_> = tables.code_navigation.iter().collect();
    rows.sort_by(|a, b| a.call_id.cmp(&b.call_id));
    let mut stmt = tx.prepare(
        "INSERT INTO code_navigation (call_id, part, declaration_id, binding_kind, \
         constructor_id, class_id, import_id, export_id, evidence_ids_json, trust) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
    )?;
    for row in rows {
        stmt.execute(
            [
                &row.call_id as &dyn ToSql,
                &row.part,
                &row.declaration_id,
                &row.binding_kind,
                &row.constructor_id,
                &row.class_id,
                &row.import_id,
                &row.export_id,
                &row.evidence_ids_json,
                &row.trust,
            ]
            .as_slice(),
        )?;
    }
    Ok(())
}

fn write_code_coverage(tx: &Transaction<'_>, tables: &CodeTables) -> Result<(), StoreError> {
    let Some(cov) = &tables.code_coverage else {
        return Ok(());
    };
    let partial = i64::from(cov.call_coverage_partial);
    tx.execute(
        "INSERT INTO code_coverage (singleton, test_definitions, unlinked_calls, \
         source_candidates, statically_resolved_calls, call_coverage_partial, call_coverage_limitations_json) \
         VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6)",
        [
            &cov.test_definitions as &dyn ToSql,
            &cov.unlinked_calls,
            &cov.source_candidates,
            &cov.statically_resolved_calls,
            &partial,
            &cov.call_coverage_limitations_json,
        ]
        .as_slice(),
    )?;
    Ok(())
}
