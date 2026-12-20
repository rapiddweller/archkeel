// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Single authoritative SQLite schema definition and Python schema descriptor generator.

use std::fmt::Write as _;

/// Current persistent SQLite store format stored in `PRAGMA user_version`.
pub const CURRENT_STORE_FORMAT: u32 = 34;
/// SQLite page size for newly built persistent stores.
pub const STORE_PAGE_SIZE: u64 = 16_384;
/// Lock file name serializing cold builds inside one repository cache directory.
pub const BUILDER_LOCK: &str = ".builder";
/// Lock file name serializing global cache usage scan, eviction, and final rename.
pub const PUBLISHER_LOCK: &str = ".publisher";
/// Prefix for bounded 256-slot reader/eviction lease lock files (`<cache-root>/.lease-<slot>`).
pub const LEASE_LOCK_PREFIX: &str = ".lease-";
/// Number of bounded lease slots (`sha256(abs_path)[:2]` = 256 hex buckets).
pub const LEASE_SLOTS: usize = 256;
/// Prefix for temporary in-progress store builds before atomic publish.
pub const BUILDING_PREFIX: &str = ".building-";
/// Column-duplicated fields stripped from trimmed `element.body` and `relation.body` JSON.
pub const STRIPPED_BODY_FIELDS: &[&str] = &[
    "id",
    "source",
    "target",
    "kind",
    "names",
    "owners",
    "coordinates",
    "digests",
];

/// Store layer discriminator written into `snapshot_meta.layer`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LayerKind {
    /// Primary structure, verification, discovery, or target store (`<decision_key>.sqlite3`).
    Base,
    /// Delta code-index store (`<evidence_key>--code-<code_key>.sqlite3`) attached as `code`.
    Code,
}

impl LayerKind {
    /// Stable lowercase wire word stored in `snapshot_meta.layer`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Base => "base",
            Self::Code => "code",
        }
    }
}

/// Snapshot artifact projection discriminator stored in `snapshot_meta.artifact_kind`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ArtifactKind {
    /// Full verification run with contract verdict.
    Verification,
    /// Observed discovery scan without a contract verdict.
    Discovery,
    /// Contract-only target projection without source collection.
    Target,
}

impl ArtifactKind {
    /// Stable lowercase wire word stored in `snapshot_meta.artifact_kind`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Verification => "verification",
            Self::Discovery => "discovery",
            Self::Target => "target",
        }
    }
}

/// Table spec: `(name, "col1 TYPE, ...[; TABLE CONSTRAINT]")`.
pub(crate) type TableSpec = (&'static str, &'static str);

pub(crate) fn table_ddl((name, spec): TableSpec) -> String {
    let (body, suffix) = match spec.strip_suffix("; WITHOUT ROWID") {
        Some(rest) => (rest, " WITHOUT ROWID"),
        None => (spec, ""),
    };
    format!("CREATE TABLE {name}({}){suffix}", body.replace(';', ","))
}

const SNAPSHOT_META_COLS: &str = "format_version INTEGER NOT NULL, layer TEXT NOT NULL, \
    artifact_kind TEXT NOT NULL, evidence_key TEXT NOT NULL, decision_key TEXT, code_key TEXT, \
    compiler_evidence_key TEXT, eval_build TEXT, root TEXT NOT NULL, contract_revision TEXT, \
    contract_digest TEXT, built_at_head TEXT, built_dirty INTEGER, system_id TEXT, \
    system_name TEXT, limitations_recorded INTEGER NOT NULL DEFAULT 0, \
    config_path TEXT NOT NULL DEFAULT 'archkeel.toml', system_mode INTEGER NOT NULL DEFAULT 0, \
    complete INTEGER NOT NULL DEFAULT 0";

const SOURCE_FILE_COLS: &str = "file_id INTEGER PRIMARY KEY, path TEXT NOT NULL UNIQUE, \
    digest TEXT, status TEXT, reason TEXT";

const LOCATION_COLS: &str = "loc_id INTEGER PRIMARY KEY, ref_id TEXT NOT NULL, \
    file_id INTEGER NOT NULL REFERENCES source_file(file_id), line INTEGER NOT NULL, \
    end_line INTEGER, col INTEGER";

const SLIM_ELEMENT_COLS: &str = "id TEXT PRIMARY KEY, name TEXT NOT NULL, kind TEXT NOT NULL, \
    parent TEXT NOT NULL, part TEXT, language TEXT, path TEXT, fact_id TEXT, \
    source_loc_id INTEGER, body_end_line INTEGER, is_test INTEGER, \
    layer TEXT, ownership TEXT, body TEXT NOT NULL";

const SLIM_RELATION_COLS: &str = "id TEXT PRIMARY KEY, source TEXT NOT NULL, target TEXT, \
    kind TEXT NOT NULL, part TEXT, resolution TEXT, fact_id TEXT, edge_id TEXT, loc_id INTEGER, \
    count INTEGER DEFAULT 1, evidence_count INTEGER NOT NULL DEFAULT 0, \
    origin_incomplete INTEGER NOT NULL DEFAULT 0, source_name TEXT, target_name TEXT, \
    body TEXT NOT NULL";

const RELATION_EVIDENCE_COLS: &str = "relation_id TEXT NOT NULL, seq INTEGER NOT NULL, \
    loc_id INTEGER NOT NULL, role TEXT, part TEXT, evidence_id TEXT; \
    PRIMARY KEY (relation_id, seq); WITHOUT ROWID";

/// Authoritative Base-layer tables (`<decision_key>.sqlite3`). No raw `frame` table exists.
pub(crate) const BASE_TABLES: &[TableSpec] = &[
    ("snapshot_meta", SNAPSHOT_META_COLS),
    ("verification_summary", "kind TEXT NOT NULL, mode TEXT NOT NULL, status TEXT NOT NULL, \
     exit_code INTEGER NOT NULL, scope TEXT, scope_holds INTEGER, premise TEXT, \
     engineering_unavailable TEXT, declared_rules_count INTEGER, builtin_checks_count INTEGER, \
     evaluated_rules_count INTEGER, rules_violated INTEGER NOT NULL, unknown_rules INTEGER NOT NULL, \
     findings_count INTEGER NOT NULL, gaps_count INTEGER NOT NULL, count_pass INTEGER NOT NULL, \
     count_fail INTEGER NOT NULL, count_unknown INTEGER NOT NULL, \
     count_conditional_pass INTEGER NOT NULL, complete INTEGER, truncated INTEGER, total INTEGER, \
     observed_only INTEGER, missing_packages_json TEXT, verdict_view_json TEXT"),
    ("rationale", "rule TEXT PRIMARY KEY, text TEXT NOT NULL"),
    ("rule_verdict", "id TEXT PRIMARY KEY, kind TEXT NOT NULL, status TEXT NOT NULL, reason TEXT, \
     why_undecided TEXT, fail_from_declared_reach_json TEXT, body_json TEXT NOT NULL"),
    ("rule_hold", "rule TEXT NOT NULL, seq INTEGER NOT NULL, cause TEXT NOT NULL, detail TEXT, \
     gap_ids_json TEXT NOT NULL, gap_ids_total INTEGER NOT NULL; PRIMARY KEY (rule, seq)"),
    ("violation", "id TEXT PRIMARY KEY, rule TEXT NOT NULL, finding_id TEXT, kind TEXT, \
     status TEXT NOT NULL, source_component TEXT, target_component TEXT, source TEXT, target TEXT, \
     cause TEXT, observed_binding TEXT, contract_declaration TEXT, at TEXT, body_json TEXT NOT NULL"),
    ("gap", "id TEXT PRIMARY KEY, kind TEXT NOT NULL, rule TEXT, subject TEXT NOT NULL, \
     reason TEXT NOT NULL, at TEXT, part TEXT, body_json TEXT NOT NULL"),
    ("gap_location", "gap_id TEXT NOT NULL, seq INTEGER NOT NULL, path TEXT NOT NULL, \
     line INTEGER NOT NULL, end_line INTEGER, col INTEGER; \
     PRIMARY KEY (gap_id, seq); WITHOUT ROWID"),
    ("limitation", "seq INTEGER PRIMARY KEY, producer TEXT NOT NULL, cause TEXT NOT NULL, \
     producer_version TEXT NOT NULL, reason TEXT NOT NULL, code TEXT, file TEXT, line INTEGER, \
     col INTEGER, evidence_ids_json TEXT NOT NULL"),
    ("access_conformance", "id INTEGER PRIMARY KEY, rule TEXT NOT NULL, \
     source_component TEXT NOT NULL, target_component TEXT NOT NULL, verdict TEXT NOT NULL, \
     fact_id TEXT, observed_binding TEXT, contract_declaration TEXT, granted_operation TEXT, \
     reason TEXT, evidence_json TEXT NOT NULL"),
    ("verification_window", "rule TEXT NOT NULL, id TEXT NOT NULL, window_kind TEXT NOT NULL, \
     component_kind TEXT, component_id TEXT, file TEXT, line INTEGER, \
     approved INTEGER NOT NULL DEFAULT 0, body_json TEXT NOT NULL; PRIMARY KEY (rule, id)"),
    ("rule_window", "rule TEXT PRIMARY KEY, ids_json TEXT NOT NULL, body_json TEXT"),
    ("window_pattern", "rule TEXT NOT NULL, seq INTEGER NOT NULL, pattern_id TEXT, \
     body_json TEXT NOT NULL; PRIMARY KEY (rule, seq)"),
    ("window_inventory", "rule TEXT PRIMARY KEY, body_json TEXT NOT NULL"),
    ("rule_premise", "rule TEXT NOT NULL, seq INTEGER NOT NULL, premise_id TEXT, kind TEXT, \
     body_json TEXT NOT NULL; PRIMARY KEY (rule, seq)"),
    ("engineering_observation", "id TEXT PRIMARY KEY, rule TEXT NOT NULL, effect TEXT, \
     complete INTEGER NOT NULL, body_json TEXT NOT NULL"),
    ("rust_indirect_call", "seq INTEGER PRIMARY KEY, part TEXT, site_id TEXT, body_json TEXT NOT NULL"),
    ("collection_gap", "seq INTEGER PRIMARY KEY, id TEXT, part TEXT, kind TEXT NOT NULL, \
     reason TEXT NOT NULL, evidence_json TEXT NOT NULL, body_json TEXT"),
    ("coverage_part", "part TEXT PRIMARY KEY, language TEXT, built_at_head TEXT, \
     built_dirty INTEGER, source_digest TEXT, state_source TEXT, state_windows TEXT, \
     state_source_calls TEXT, files_indexed INTEGER, files_with_symbols INTEGER, \
     files_with_calls INTEGER, symbols_count INTEGER, calls_count INTEGER, \
     imports_count INTEGER, entry_points_json TEXT, selected_files_json TEXT, \
     source_call_limitations_json TEXT, inputs_count INTEGER, gap_ids_json TEXT"),
    ("source", "path TEXT PRIMARY KEY, digest TEXT"),
    ("excluded", "path TEXT PRIMARY KEY"),
    ("topology_target_hold", "seq INTEGER PRIMARY KEY, fact_id TEXT NOT NULL, \
     source TEXT NOT NULL, part TEXT, evidence_total INTEGER NOT NULL, \
     evidence_truncated INTEGER NOT NULL, evidence_json TEXT NOT NULL"),
    ("system_map_edge", "seq INTEGER PRIMARY KEY, source TEXT NOT NULL, target TEXT, \
     kind TEXT NOT NULL, resolution TEXT NOT NULL, count INTEGER NOT NULL, \
     aggregate INTEGER NOT NULL, relation_id TEXT NOT NULL, aggregate_id TEXT NOT NULL, \
     origin TEXT, source_name TEXT, target_name TEXT"),
    ("contract_revision", "digest TEXT PRIMARY KEY, files_json TEXT NOT NULL, \
     rules_json TEXT NOT NULL, declarations_json TEXT"),
    ("declared_layers", "seq INTEGER PRIMARY KEY, part TEXT, layers_json TEXT NOT NULL, body_json TEXT"),
    ("declared_uml", "seq INTEGER PRIMARY KEY, body_json TEXT"),
    ("declared_document", "path TEXT PRIMARY KEY, component_id TEXT, body_json TEXT NOT NULL"),
    ("declared_hold", "seq INTEGER PRIMARY KEY, body_json TEXT NOT NULL"),
    ("source_file", SOURCE_FILE_COLS),
    ("location", LOCATION_COLS),
    ("element", SLIM_ELEMENT_COLS),
    ("relation", SLIM_RELATION_COLS),
    ("relation_evidence", RELATION_EVIDENCE_COLS),
];

pub(crate) const BASE_INDEXES: &[&str] = &[
    "CREATE INDEX children_order ON element(parent, id)",
    "CREATE INDEX element_by_name ON element(kind, name)",
    "CREATE INDEX element_by_path ON element(path)",
    "CREATE INDEX outbound ON relation(source, id)",
    "CREATE INDEX inbound ON relation(target, id)",
    "CREATE INDEX relation_kind_res ON relation(kind, resolution)",
    "CREATE UNIQUE INDEX location_by_ref ON location(ref_id)",
    "CREATE INDEX location_by_file ON location(file_id, line, loc_id)",
    "CREATE INDEX violation_rule ON violation(rule, id)",
    "CREATE INDEX violation_pair ON violation(source_component, target_component, cause)",
    "CREATE INDEX gap_kind ON gap(kind, id)",
    "CREATE INDEX access_conformance_pair ON access_conformance(source_component, target_component, verdict)",
    "CREATE INDEX window_by_component ON verification_window(component_id, rule, id)",
];

/// Authoritative Code-layer tables (`<evidence_key>--code-<code_key>.sqlite3`, attached as `code`).
pub(crate) const CODE_TABLES: &[TableSpec] = &[
    ("snapshot_meta", SNAPSHOT_META_COLS),
    ("source_file", SOURCE_FILE_COLS),
    ("location", LOCATION_COLS),
    ("code_file", "path TEXT NOT NULL, part TEXT, language TEXT, digest TEXT, \
     status TEXT NOT NULL, reason TEXT, source_state TEXT, source_calls_state TEXT, \
     definitions INTEGER, tests INTEGER, imports INTEGER, calls INTEGER, unlinked_calls INTEGER"),
    ("code_file_gap", "seq INTEGER PRIMARY KEY, path TEXT, part TEXT, kind TEXT NOT NULL, \
     reason TEXT NOT NULL, line INTEGER, end_line INTEGER, col INTEGER, evidence_id TEXT, body TEXT"),
    ("code_body", "id TEXT PRIMARY KEY, digest TEXT NOT NULL"),
    ("code_element", SLIM_ELEMENT_COLS),
    ("code_relation", SLIM_RELATION_COLS),
    ("code_relation_evidence", RELATION_EVIDENCE_COLS),
    ("code_superseded_relation", "id TEXT PRIMARY KEY"),
    ("code_navigation", "call_id TEXT PRIMARY KEY, part TEXT, declaration_id TEXT NOT NULL, \
     binding_kind TEXT NOT NULL, constructor_id TEXT, class_id TEXT, import_id TEXT, \
     export_id TEXT, evidence_ids_json TEXT NOT NULL, trust TEXT NOT NULL"),
    ("code_coverage", "singleton INTEGER PRIMARY KEY CHECK (singleton = 1), \
     test_definitions INTEGER NOT NULL, unlinked_calls INTEGER NOT NULL, \
     source_candidates INTEGER NOT NULL, statically_resolved_calls INTEGER NOT NULL, \
     call_coverage_partial INTEGER NOT NULL DEFAULT 0, \
     call_coverage_limitations_json TEXT"),
];

pub(crate) const CODE_INDEXES: &[&str] = &[
    "CREATE INDEX code_children_order ON code_element(parent, id)",
    "CREATE INDEX code_element_by_name ON code_element(kind, name)",
    "CREATE INDEX code_element_by_path ON code_element(path)",
    "CREATE INDEX code_outbound ON code_relation(source, id)",
    "CREATE INDEX code_inbound ON code_relation(target, id)",
    "CREATE INDEX code_relation_kind_res ON code_relation(kind, resolution)",
    "CREATE UNIQUE INDEX code_location_by_ref ON location(ref_id)",
    "CREATE INDEX code_location_by_file ON location(file_id, line, loc_id)",
    "CREATE INDEX code_files_by_path ON code_file(path, part)",
    "CREATE INDEX code_file_gaps_by_path ON code_file_gap(path, part)",
];

fn write_table_dict(out: &mut String, name: &str, tables: &[TableSpec]) {
    let _ = writeln!(out, "{name}: Final[dict[str, tuple[str, ...]]] = {{");
    for (table, spec) in tables {
        let cols = spec.split(';').next().unwrap_or(spec);
        let names: Vec<&str> = cols
            .split(',')
            .filter_map(|part| part.split_ascii_whitespace().next())
            .collect();
        let single: String = names
            .iter()
            .map(|c| format!("{c:?}"))
            .collect::<Vec<_>>()
            .join(", ");
        let suffix = if names.len() == 1 { "," } else { "" };
        let one_line = format!("    {table:?}: ({single}{suffix}),");
        if one_line.len() <= 100 {
            let _ = writeln!(out, "{one_line}");
        } else {
            let _ = writeln!(out, "    {table:?}: (");
            for col in names {
                let _ = writeln!(out, "        {col:?},");
            }
            out.push_str("    ),\n");
        }
    }
    out.push_str("}\n");
}

/// Generate the Python module `src/archkeel/exchange/store_schema.py` from Rust DDL definitions.
#[must_use]
pub fn schema_python_module() -> String {
    let mut out = String::from(
        "# Archkeel\n# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.\n# SPDX-License-Identifier: MIT\n\n\
         \"\"\"Generated from archkeel-store. Do not edit.\"\"\"\n\n\
         from enum import StrEnum\nfrom typing import Final\n\n",
    );
    let _ = writeln!(
        out,
        "CURRENT_STORE_FORMAT: Final[int] = {CURRENT_STORE_FORMAT}"
    );
    let _ = writeln!(out, "STORE_PAGE_SIZE: Final[int] = {STORE_PAGE_SIZE}");
    let _ = writeln!(out, "BUILDER_LOCK: Final[str] = {BUILDER_LOCK:?}");
    let _ = writeln!(out, "PUBLISHER_LOCK: Final[str] = {PUBLISHER_LOCK:?}");
    let _ = writeln!(out, "LEASE_LOCK_PREFIX: Final[str] = {LEASE_LOCK_PREFIX:?}");
    let _ = writeln!(out, "LEASE_SLOTS: Final[int] = {LEASE_SLOTS}");
    let _ = writeln!(out, "BUILDING_PREFIX: Final[str] = {BUILDING_PREFIX:?}\n");
    out.push_str("STRIPPED_BODY_FIELDS: Final[tuple[str, ...]] = (\n");
    for field in STRIPPED_BODY_FIELDS {
        let _ = writeln!(out, "    {field:?},");
    }
    out.push_str(")\n\n\n");
    for (name, words) in [
        ("RelationKind", crate::RelationKind::WORDS),
        ("RelationResolution", crate::RelationResolution::WORDS),
    ] {
        let _ = writeln!(out, "class {name}(StrEnum):");
        let _ = writeln!(out, "    \"\"\"Values published by the Rust store.\"\"\"\n");
        for word in words {
            let _ = writeln!(out, "    {} = {word:?}", word.to_ascii_uppercase());
        }
        out.push_str("\n\n");
    }
    out.push_str(
        "class LayerKind(StrEnum):\n    \"\"\"Persistent store layer discriminator.\"\"\"\n\n",
    );
    for kind in [LayerKind::Base, LayerKind::Code] {
        let _ = writeln!(
            out,
            "    {} = {:?}",
            kind.as_str().to_ascii_uppercase(),
            kind.as_str()
        );
    }
    out.push_str("\n\nclass ArtifactKind(StrEnum):\n    \"\"\"Snapshot artifact projection discriminator.\"\"\"\n\n");
    for kind in [
        ArtifactKind::Verification,
        ArtifactKind::Discovery,
        ArtifactKind::Target,
    ] {
        let _ = writeln!(
            out,
            "    {} = {:?}",
            kind.as_str().to_ascii_uppercase(),
            kind.as_str()
        );
    }
    out.push_str("\n\n");
    write_table_dict(&mut out, "BASE_TABLES", BASE_TABLES);
    out.push('\n');
    write_table_dict(&mut out, "CODE_TABLES", CODE_TABLES);
    out
}
