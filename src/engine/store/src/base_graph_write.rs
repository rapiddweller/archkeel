// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! SQLite batch writers for Base-layer graph, source location, and system map tables.

use rusqlite::{ToSql, Transaction};

use crate::base_types::BaseTables;
use crate::error::StoreError;

/// Insert `topology_target_hold`, `system_map_edge`, `source_file`, `location`, `element`,
/// `relation`, and `relation_evidence`.
pub(crate) fn write_graph_rows(
    tx: &Transaction<'_>,
    tables: &BaseTables,
) -> Result<(), StoreError> {
    write_target_holds_and_map(tx, tables)?;
    write_files_and_locations(tx, tables)?;
    write_elements(tx, tables)?;
    write_relations_and_evidence(tx, tables)?;
    Ok(())
}

fn write_target_holds_and_map(tx: &Transaction<'_>, tables: &BaseTables) -> Result<(), StoreError> {
    let mut stmt = tx.prepare(
        "INSERT INTO topology_target_hold (seq, fact_id, source, part, evidence_total, \
         evidence_truncated, evidence_json) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )?;
    for row in &tables.topology_target_hold {
        stmt.execute(
            [
                &row.seq as &dyn ToSql,
                &row.fact_id,
                &row.source,
                &row.part,
                &row.evidence_total,
                &row.evidence_truncated,
                &row.evidence_json,
            ]
            .as_slice(),
        )?;
    }

    let mut stmt = tx.prepare(
        "INSERT INTO system_map_edge (seq, source, target, kind, resolution, count, aggregate, \
         relation_id, aggregate_id, origin, source_name, target_name) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
    )?;
    for row in &tables.system_map_edge {
        let agg = i64::from(row.aggregate);
        stmt.execute(
            [
                &row.seq as &dyn ToSql,
                &row.source,
                &row.target,
                &row.kind,
                &row.resolution,
                &row.count,
                &agg,
                &row.relation_id,
                &row.aggregate_id,
                &row.origin,
                &row.source_name,
                &row.target_name,
            ]
            .as_slice(),
        )?;
    }
    Ok(())
}

fn write_files_and_locations(tx: &Transaction<'_>, tables: &BaseTables) -> Result<(), StoreError> {
    // Insert `source_file` before `location` to satisfy `location.file_id` foreign key.
    let mut stmt = tx.prepare(
        "INSERT INTO source_file (file_id, path, digest, status, reason) \
         VALUES (?1, ?2, ?3, ?4, ?5)",
    )?;
    for row in &tables.source_file {
        stmt.execute(
            [
                &row.file_id as &dyn ToSql,
                &row.path,
                &row.digest,
                &row.status,
                &row.reason,
            ]
            .as_slice(),
        )?;
    }

    let mut stmt = tx.prepare(
        "INSERT INTO location (loc_id, ref_id, file_id, line, end_line, col) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?;
    for row in &tables.location {
        stmt.execute(
            [
                &row.loc_id as &dyn ToSql,
                &row.ref_id,
                &row.file_id,
                &row.line,
                &row.end_line,
                &row.col,
            ]
            .as_slice(),
        )?;
    }
    Ok(())
}

fn write_elements(tx: &Transaction<'_>, tables: &BaseTables) -> Result<(), StoreError> {
    let mut rows: Vec<_> = tables.element.iter().collect();
    rows.sort_by(|a, b| a.id.cmp(&b.id));
    let mut stmt = tx.prepare(
        "INSERT INTO element (id, name, kind, parent, part, language, path, fact_id, \
         source_loc_id, body_end_line, is_test, layer, ownership, body) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
    )?;
    for row in rows {
        let is_test = i64::from(row.is_test);
        stmt.execute(
            [
                &row.id as &dyn ToSql,
                &row.name,
                &row.kind,
                &row.parent,
                &row.part,
                &row.language,
                &row.path,
                &row.fact_id,
                &row.source_loc_id,
                &row.body_end_line,
                &is_test,
                &row.layer,
                &row.ownership,
                &row.body,
            ]
            .as_slice(),
        )?;
    }
    Ok(())
}

fn write_relations_and_evidence(
    tx: &Transaction<'_>,
    tables: &BaseTables,
) -> Result<(), StoreError> {
    let mut rel_rows: Vec<_> = tables.relation.iter().collect();
    rel_rows.sort_by(|a, b| a.id.cmp(&b.id));
    let mut stmt = tx.prepare(
        "INSERT INTO relation (id, source, target, kind, part, resolution, fact_id, edge_id, \
         loc_id, count, evidence_count, origin_incomplete, source_name, target_name, body) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
    )?;
    for row in rel_rows {
        let incomp = i64::from(row.origin_incomplete);
        stmt.execute(
            [
                &row.id as &dyn ToSql,
                &row.source,
                &row.target,
                &row.kind,
                &row.part,
                &row.resolution,
                &row.fact_id,
                &row.edge_id,
                &row.loc_id,
                &row.count,
                &row.evidence_count,
                &incomp,
                &row.source_name,
                &row.target_name,
                &row.body,
            ]
            .as_slice(),
        )?;
    }

    let mut ev_rows: Vec<_> = tables.relation_evidence.iter().collect();
    ev_rows.sort_by(|a, b| a.relation_id.cmp(&b.relation_id).then(a.seq.cmp(&b.seq)));
    let mut stmt = tx.prepare(
        "INSERT INTO relation_evidence (relation_id, seq, loc_id, role, part) \
         VALUES (?1, ?2, ?3, ?4, ?5)",
    )?;
    for row in ev_rows {
        stmt.execute(
            [
                &row.relation_id as &dyn ToSql,
                &row.seq,
                &row.loc_id,
                &row.role,
                &row.part,
            ]
            .as_slice(),
        )?;
    }
    Ok(())
}
