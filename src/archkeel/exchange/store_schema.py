# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT

"""Generated from archkeel-store. Do not edit."""

from enum import StrEnum
from typing import Final

CURRENT_STORE_FORMAT: Final[int] = 32
STORE_PAGE_SIZE: Final[int] = 16384
BUILDER_LOCK: Final[str] = ".builder"
PUBLISHER_LOCK: Final[str] = ".publisher"
LEASE_LOCK_PREFIX: Final[str] = ".lease-"
LEASE_SLOTS: Final[int] = 256
BUILDING_PREFIX: Final[str] = ".building-"

STRIPPED_BODY_FIELDS: Final[tuple[str, ...]] = (
    "id",
    "source",
    "target",
    "kind",
    "names",
    "owners",
    "coordinates",
    "digests",
)


class RelationKind(StrEnum):
    """Values published by the Rust store."""

    REQUIRES = "requires"
    INTERFACE = "interface"
    IMPORT = "import"
    IMPORT_SITE = "import_site"
    CALL = "call"
    SOURCE_CALL = "source_call"
    INFERRED_RECEIVER = "inferred_receiver"


class RelationResolution(StrEnum):
    """Values published by the Rust store."""

    RESOLVED = "resolved"
    PARTIALLY_RESOLVED = "partially_resolved"
    UNRESOLVED = "unresolved"
    UNKNOWN = "unknown"
    DECIDED = "decided"
    LOCAL = "local"
    EXTERNAL = "external"
    BUILTIN = "builtin"
    CANDIDATE = "candidate"
    DECLARED = "declared"
    SOURCE_CANDIDATE = "source_candidate"


class LayerKind(StrEnum):
    """Persistent store layer discriminator."""

    BASE = "base"
    CODE = "code"


class ArtifactKind(StrEnum):
    """Snapshot artifact projection discriminator."""

    VERIFICATION = "verification"
    DISCOVERY = "discovery"
    TARGET = "target"


BASE_TABLES: Final[dict[str, tuple[str, ...]]] = {
    "snapshot_meta": (
        "format_version",
        "layer",
        "artifact_kind",
        "evidence_key",
        "decision_key",
        "code_key",
        "compiler_evidence_key",
        "eval_build",
        "root",
        "contract_revision",
        "contract_digest",
        "built_at_head",
        "built_dirty",
        "system_id",
        "system_name",
        "limitations_recorded",
        "config_path",
        "system_mode",
        "complete",
    ),
    "verification_summary": (
        "kind",
        "mode",
        "status",
        "exit_code",
        "scope",
        "scope_holds",
        "premise",
        "engineering_unavailable",
        "declared_rules_count",
        "builtin_checks_count",
        "evaluated_rules_count",
        "rules_violated",
        "unknown_rules",
        "findings_count",
        "gaps_count",
        "count_pass",
        "count_fail",
        "count_unknown",
        "count_conditional_pass",
        "complete",
        "truncated",
        "total",
        "observed_only",
        "missing_packages_json",
        "verdict_view_json",
    ),
    "rationale": ("rule", "text"),
    "rule_verdict": (
        "id",
        "kind",
        "status",
        "reason",
        "why_undecided",
        "fail_from_declared_reach_json",
        "body_json",
    ),
    "rule_hold": ("rule", "seq", "cause", "detail", "gap_ids_json", "gap_ids_total"),
    "violation": (
        "id",
        "rule",
        "finding_id",
        "kind",
        "status",
        "source_component",
        "target_component",
        "source",
        "target",
        "cause",
        "observed_binding",
        "contract_declaration",
        "at",
        "body_json",
    ),
    "gap": ("id", "kind", "rule", "subject", "reason", "at", "part", "body_json"),
    "gap_location": ("gap_id", "seq", "path", "line", "end_line", "col"),
    "limitation": (
        "seq",
        "producer",
        "cause",
        "producer_version",
        "reason",
        "code",
        "file",
        "line",
        "col",
        "evidence_ids_json",
    ),
    "access_conformance": (
        "id",
        "rule",
        "source_component",
        "target_component",
        "verdict",
        "fact_id",
        "observed_binding",
        "contract_declaration",
        "granted_operation",
        "reason",
        "evidence_json",
    ),
    "verification_window": (
        "rule",
        "id",
        "window_kind",
        "component_kind",
        "component_id",
        "file",
        "line",
        "approved",
        "body_json",
    ),
    "rule_window": ("rule", "ids_json", "body_json"),
    "window_pattern": ("rule", "seq", "pattern_id", "body_json"),
    "window_inventory": ("rule", "body_json"),
    "rule_premise": ("rule", "seq", "premise_id", "kind", "body_json"),
    "engineering_observation": ("id", "rule", "effect", "complete", "body_json"),
    "rust_indirect_call": ("seq", "part", "site_id", "body_json"),
    "collection_gap": ("seq", "id", "part", "kind", "reason", "evidence_json", "body_json"),
    "coverage_part": (
        "part",
        "language",
        "built_at_head",
        "built_dirty",
        "source_digest",
        "state_source",
        "state_windows",
        "state_source_calls",
        "files_indexed",
        "files_with_symbols",
        "files_with_calls",
        "symbols_count",
        "calls_count",
        "imports_count",
        "entry_points_json",
        "selected_files_json",
        "source_call_limitations_json",
        "inputs_count",
        "gap_ids_json",
    ),
    "source": ("path", "digest"),
    "excluded": ("path",),
    "topology_target_hold": (
        "seq",
        "fact_id",
        "source",
        "part",
        "evidence_total",
        "evidence_truncated",
        "evidence_json",
    ),
    "system_map_edge": (
        "seq",
        "source",
        "target",
        "kind",
        "resolution",
        "count",
        "aggregate",
        "relation_id",
        "aggregate_id",
        "origin",
        "source_name",
        "target_name",
    ),
    "contract_revision": ("digest", "files_json", "rules_json", "declarations_json"),
    "declared_layers": ("seq", "part", "layers_json", "body_json"),
    "declared_uml": ("seq", "body_json"),
    "declared_document": ("path", "component_id", "body_json"),
    "declared_hold": ("seq", "body_json"),
    "source_file": ("file_id", "path", "digest", "status", "reason"),
    "location": ("loc_id", "ref_id", "file_id", "line", "end_line", "col"),
    "element": (
        "id",
        "name",
        "kind",
        "parent",
        "part",
        "language",
        "path",
        "fact_id",
        "source_loc_id",
        "body_end_line",
        "is_test",
        "layer",
        "ownership",
        "body",
    ),
    "relation": (
        "id",
        "source",
        "target",
        "kind",
        "part",
        "resolution",
        "fact_id",
        "edge_id",
        "loc_id",
        "count",
        "evidence_count",
        "origin_incomplete",
        "source_name",
        "target_name",
        "body",
    ),
    "relation_evidence": ("relation_id", "seq", "loc_id", "role", "part", "evidence_id"),
}

CODE_TABLES: Final[dict[str, tuple[str, ...]]] = {
    "snapshot_meta": (
        "format_version",
        "layer",
        "artifact_kind",
        "evidence_key",
        "decision_key",
        "code_key",
        "compiler_evidence_key",
        "eval_build",
        "root",
        "contract_revision",
        "contract_digest",
        "built_at_head",
        "built_dirty",
        "system_id",
        "system_name",
        "limitations_recorded",
        "config_path",
        "system_mode",
        "complete",
    ),
    "source_file": ("file_id", "path", "digest", "status", "reason"),
    "location": ("loc_id", "ref_id", "file_id", "line", "end_line", "col"),
    "code_file": (
        "path",
        "part",
        "language",
        "digest",
        "status",
        "reason",
        "source_state",
        "source_calls_state",
        "definitions",
        "tests",
        "imports",
        "calls",
        "unlinked_calls",
    ),
    "code_file_gap": (
        "seq",
        "path",
        "part",
        "kind",
        "reason",
        "line",
        "end_line",
        "col",
        "evidence_id",
        "body",
    ),
    "code_body": ("id", "digest"),
    "code_element": (
        "id",
        "name",
        "kind",
        "parent",
        "part",
        "language",
        "path",
        "fact_id",
        "source_loc_id",
        "body_end_line",
        "is_test",
        "layer",
        "ownership",
        "body",
    ),
    "code_relation": (
        "id",
        "source",
        "target",
        "kind",
        "part",
        "resolution",
        "fact_id",
        "edge_id",
        "loc_id",
        "count",
        "evidence_count",
        "origin_incomplete",
        "source_name",
        "target_name",
        "body",
    ),
    "code_relation_evidence": ("relation_id", "seq", "loc_id", "role", "part", "evidence_id"),
    "code_superseded_relation": ("id",),
    "code_navigation": (
        "call_id",
        "part",
        "declaration_id",
        "binding_kind",
        "constructor_id",
        "class_id",
        "import_id",
        "export_id",
        "evidence_ids_json",
        "trust",
    ),
    "code_coverage": (
        "singleton",
        "test_definitions",
        "unlinked_calls",
        "source_candidates",
        "statically_resolved_calls",
        "call_coverage_partial",
        "call_coverage_limitations_json",
    ),
}
