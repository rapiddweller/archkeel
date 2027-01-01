# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Read the attached Base + Code delta elements, relations, and locations."""

import json
import sqlite3
from collections.abc import Iterable
from dataclasses import dataclass
from typing import Literal, LiteralString, NamedTuple, TypedDict

from ...exchange.store_schema import RelationResolution
from ..records.locations import Row
from ..records.rows import record_object, row_iter

_SEARCH_LIMIT = 1000

# A module can have a source anchor on line one without declaring a symbol there.
DEFINITION_FILTER = "id GLOB 'definition[:@]*'"
LOCATED_DEFINITION = (
    f"{DEFINITION_FILTER} AND "
    "(source_loc_id IS NOT NULL OR json_type(body,'$.declaration_evidence')='array')"
)

# Location numbers belong to the store that recorded the evidence.
_ELEMENT_ROWS = (
    "SELECT e.id, e.name, e.kind, e.parent, e.part, e.language, e.path, e.fact_id, "
    "e.source_loc_id, e.body_end_line, e.is_test, e.body, "
    "sf.path AS loc_path, l.line AS loc_line, l.end_line AS loc_end_line, "
    # A legacy line row can contain a neighbouring declaration's column.
    "CASE WHEN json_type(e.body,'$.declaration_evidence[0]') IS NULL THEN l.col "
    "WHEN json_type(e.body,'$.declaration_evidence[0].column')='integer' "
    "THEN json_extract(e.body,'$.declaration_evidence[0].column') "
    "WHEN json_type(e.body,'$.declaration_evidence[0].column') IS NULL "
    "AND json_type(e.body,'$.declaration_evidence[0].col')='integer' "
    "THEN json_extract(e.body,'$.declaration_evidence[0].col') END AS loc_col, "
    "coalesce(json_extract(e.body,'$.declaration_evidence[0].reference'),l.ref_id) AS loc_ref "
    "FROM {store}.{table} e "
    "LEFT JOIN {store}.location l ON l.loc_id=e.source_loc_id "
    "LEFT JOIN {store}.source_file sf ON sf.file_id=l.file_id"
)
_SCAN_ELEMENTS = _ELEMENT_ROWS.format(store="main", table="element")
_CODE_ELEMENTS = _ELEMENT_ROWS.format(store="code", table="code_element")
ALL_ELEMENTS_CTE = f"all_el AS ({_SCAN_ELEMENTS} UNION ALL {_CODE_ELEMENTS})"
_SCAN_ELEMENTS_CTE = f"all_el AS ({_SCAN_ELEMENTS})"

# A module locates an unowned call. Only a callable can start a path.
_RELATION_COLUMNS = (
    "SELECT r.id, r.source AS source_key, CASE WHEN r.kind='call' AND "
    "(r.source='' OR r.source GLOB 'module[:@]*') THEN NULL ELSE r.source END AS source, "
    "r.target, r.kind, r.part, r.resolution, r.fact_id, "
    "r.edge_id, r.loc_id, r.count, r.evidence_count, r.source_name, r.target_name, r.body"
)


def _visible_rows(select: LiteralString, *, key: LiteralString) -> str:
    # Code supersedes a relation and all its evidence by relation ID.
    return (
        select.format(store="main", relation="main.relation")
        + f" WHERE NOT EXISTS (SELECT 1 FROM code.code_superseded_relation s WHERE s.id={key}) "
        + "UNION ALL "
        + select.format(store="code", relation="code.code_relation")
    )


ALL_RELATIONS_CTE = (
    "all_rel AS (" + _visible_rows(_RELATION_COLUMNS + " FROM {relation} r", key="r.id") + ")"
)
ALL_REL_EVIDENCE_CTE = (
    "all_rel_ev AS ("
    + _visible_rows(
        "SELECT re.relation_id, re.seq, re.role, re.part, re.evidence_id, "
        "sf.path, l.line, l.end_line, l.col, l.ref_id "
        "FROM {relation}_evidence re "
        "JOIN {store}.location l ON l.loc_id=re.loc_id "
        "JOIN {store}.source_file sf ON sf.file_id=l.file_id",
        key="re.relation_id",
    )
    + ")"
)
_CALL_SITE_ROWS = (
    _RELATION_COLUMNS + ", sf.path, l.ref_id, l.line, l.end_line, l.col "
    "FROM {relation} r "
    "LEFT JOIN {relation}_evidence re ON re.relation_id=r.id AND re.seq=0 "
    "LEFT JOIN {store}.location l ON l.loc_id=re.loc_id "
    "LEFT JOIN {store}.source_file sf ON sf.file_id=l.file_id"
)
# Join before UNION ALL so SQLite can use each store's (relation_id, seq) key.
_CALL_SITES = _visible_rows(_CALL_SITE_ROWS, key="r.id")
_SCAN_CALL_SITES = _CALL_SITE_ROWS.format(store="main", relation="main.relation")


def locations(body: Row, field: str) -> list[Row]:
    """Keep ordered locations that have a source reference."""
    return [
        {
            key: item[key]
            for key in ("path", "line", "end_line", "reference", "part", "role")
            if key in item
        }
        for item in row_iter(body.get(field))
        if item.get("path") and item.get("reference") and item.get("line")
    ]


def written_place(edge: Row) -> list[Row]:
    """Return the located site that a `written_name` binding names as its witness."""
    witness = record_object(edge["binding"]).get("evidence")
    if witness is None:
        return []
    places = [item for item in row_iter(edge.get("evidence")) if item.get("evidence_id") == witness]
    return locations({"evidence": places}, "evidence")


def declaration_locations(
    loc_path: object,
    loc_line: object,
    loc_end_line: object,
    loc_ref: object,
    part: object,
    body: Row,
) -> list[Row]:
    """Return ordered declaration locations from typed columns or multi-site `body`."""
    explicit = locations(body, "declaration_evidence")
    if explicit:
        return explicit
    if isinstance(loc_path, str) and isinstance(loc_line, int) and isinstance(loc_ref, str):
        item: Row = {"path": loc_path, "line": loc_line, "reference": loc_ref}
        if isinstance(loc_end_line, int):
            item["end_line"] = loc_end_line
        if isinstance(part, str):
            item["part"] = part
        return [item]
    return []


def code_relation_evidence(db: sqlite3.Connection, rel_ids: list[str]) -> dict[str, list[Row]]:
    """Batch-load ordered evidence sites for Base + Code relations."""
    if not rel_ids:
        return {}
    found: dict[str, list[Row]] = {}
    for start in range(0, len(rel_ids), 900):
        chunk = rel_ids[start : start + 900]
        marks = ",".join("?" * len(chunk))
        for rel_id, role, part, ev_id, path, line, end_line, col, ref_id in db.execute(
            f"WITH {ALL_REL_EVIDENCE_CTE} "
            "SELECT relation_id, role, part, evidence_id, path, line, end_line, col, ref_id "
            f"FROM all_rel_ev WHERE relation_id IN ({marks}) ORDER BY relation_id, seq",
            chunk,
        ):
            item: Row = {"path": str(path), "line": int(line), "reference": str(ref_id)}
            if end_line is not None:
                item["end_line"] = int(end_line)
            if col is not None:
                item["column"] = int(col)
            if role is not None:
                item["role"] = str(role)
            if part is not None:
                item["part"] = str(part)
            if ev_id is not None:
                item["evidence_id"] = str(ev_id)
            found.setdefault(str(rel_id), []).append(item)
    return found


def _definition_from_row(key: str, hit: tuple[object, ...]) -> Row | None:
    name, part, is_test, loc_path, loc_line, loc_end_line, column, loc_ref, raw = hit
    body = record_object(json.loads(str(raw))) if raw else {}
    places = declaration_locations(loc_path, loc_line, loc_end_line, loc_ref, part, body)
    if not places:
        return None
    if isinstance(column, int) and places[0].get("reference") == loc_ref:
        places[0]["column"] = column
    return {
        "id": key,
        "name": str(name),
        "part": str(part) if part is not None else None,
        "is_test": bool(is_test) if is_test is not None else None,
        "location": places[0],
    }


def definition(db: sqlite3.Connection, key: str) -> Row | None:
    """Require a declaration location before a definition can appear in a path."""
    return definitions(db, (key,)).get(key)


def definitions(db: sqlite3.Connection, keys: Iterable[str]) -> dict[str, Row | None]:
    """Batch-load located definitions preserving `main` before `code` first-row semantics."""
    unique = list(dict.fromkeys(keys))
    if not unique:
        return {}
    found: dict[str, Row | None] = {}
    for start in range(0, len(unique), 900):
        chunk = unique[start : start + 900]
        marks = ",".join("?" * len(chunk))
        for row in db.execute(
            f"WITH {ALL_ELEMENTS_CTE} "
            "SELECT id, name, part, is_test, loc_path, loc_line, loc_end_line, loc_col, loc_ref, "
            f"body FROM all_el WHERE id IN ({marks}) AND {DEFINITION_FILTER}",
            chunk,
        ):
            key = str(row[0])
            if key not in found:
                found[key] = _definition_from_row(key, tuple(row[1:]))
    return {key: found.get(key) for key in unique}


@dataclass(frozen=True, slots=True)
class CallQuery:
    """Find written expressions, optionally in one exact file."""

    text: str
    file: str | None = None


@dataclass(frozen=True, slots=True)
class DefinitionQuery:
    """Find declarations by name, file or known test status."""

    text: str
    file: str | None = None
    tests_only: bool = False
    # False reads a store without the code layer, for an answer while the code index builds.
    code_layer: bool = True


def caller_reason(source_key: object) -> str:
    """Classify why a call row has no callable caller ID."""
    if isinstance(source_key, str) and source_key.startswith(("module:", "module@")):
        return "module_level"
    return "missing_caller_id"


_EXPRESSION_CAP = 300
_OPEN_SITE_LIST_BYTES = 2048
_OPEN_SITE_LOCATIONS_BYTES = 512


def _bound_locations(raw: list[Row]) -> tuple[list[Row], bool]:
    kept: list[Row] = []
    used = 2
    for loc in raw:
        size = len(json.dumps(loc).encode()) + 2
        if used + size > _OPEN_SITE_LOCATIONS_BYTES:
            return kept, True
        kept.append(loc)
        used += size
    return kept, False


def fit_open_sites(sites: list[Row]) -> list[Row]:
    """Return as many open-site samples as fit inside `_OPEN_SITE_LIST_BYTES`."""
    kept: list[Row] = []
    used = 2
    for entry in sites:
        size = len(json.dumps(entry).encode()) + 2
        if used + size > _OPEN_SITE_LIST_BYTES:
            break
        kept.append(entry)
        used += size
    return kept


def open_site(edge: Row, reason: str) -> Row:
    """Describe one unfollowed call site without treating it as a resolved caller."""
    all_locs = locations(edge, "evidence")
    kept_locs, locs_truncated = _bound_locations(all_locs)
    entry: Row = {
        "relation": edge["id"],
        "reason": reason,
        "source_key": edge.get("source_key"),
        "locations": kept_locs,
    }
    if locs_truncated:
        entry["locations_total"] = len(all_locs)
        entry["locations_truncated"] = True
    if reason == "missing_definition_evidence" and edge.get("target") is not None:
        entry["target"] = edge["target"]
    if isinstance(expr := edge.get("expression"), str):
        expr_truncated = len(expr) > _EXPRESSION_CAP
        entry["expression"] = expr[:_EXPRESSION_CAP] if expr_truncated else expr
        if expr_truncated:
            entry["expression_truncated"] = True
    return entry


def is_absence_proven(
    gaps: set[str], starts: list[str], coverage: Row, *, tests_only: bool
) -> bool:
    """Return True only when queried starts finished with complete, gap-free coverage."""
    return (
        not gaps
        and bool(starts)
        and coverage.get("call_coverage_partial") is False
        and not coverage.get("collection_gaps_total")
        and coverage.get("call_coverage_limitations_total") == 0
        and (not tests_only or coverage.get("test_coverage") == "complete")
    )


class _Call(TypedDict):
    id: str
    expression: str
    kind: Literal["call"]
    caller: str | None
    caller_name: str | None
    caller_reason: str | None
    callee: str | None
    resolution: RelationResolution | None
    reason: str | None
    reference: str | None
    path: str | None
    line: int | None
    end_line: int | None
    column: int | None
    part: str | None


class _Definition(TypedDict):
    id: str
    name: str
    kind: str
    reference: str | None
    is_test: bool | None
    part: str | None
    path: str | None
    line: int | None
    end_line: int | None
    column: int | None


class CallPage(TypedDict):
    """Ordered sites, including calls with no known caller or target."""

    items: list[_Call]
    truncated: bool


class DefinitionPage(TypedDict):
    """Ordered declarations with their published locations."""

    items: list[_Definition]
    truncated: bool


def read_calls(db: sqlite3.Connection, query: CallQuery, *, code_layer: bool = True) -> CallPage:
    """Select the first evidence site of each call. Base alone shows written sites only."""
    # A nullable condition prevents SQLite from using the path index for missing files.
    file_filter = "AND r.path=:file " if query.file is not None else ""
    sites = _CALL_SITES if code_layer else _SCAN_CALL_SITES
    rows = db.execute(
        f"WITH sites AS ({sites}) "
        "SELECT r.id, json_extract(r.body,'$.expression') AS expression, r.kind, "
        "r.source AS caller, r.source_name AS caller_name, r.source_key, "
        "r.target AS callee, r.resolution, "
        "json_extract(r.body,'$.reason') AS reason, "
        "r.ref_id AS reference, r.path, r.line, r.end_line, r.col, r.part FROM sites r "
        "WHERE r.kind='call' AND instr(lower(expression),lower(:text))>0 "
        f"{file_filter}ORDER BY r.path, r.line, r.id LIMIT :limit",
        {"text": query.text, "file": query.file, "limit": _SEARCH_LIMIT + 1},
    ).fetchall()
    return {
        "items": [
            _Call(
                id=key,
                expression=expression,
                kind=kind,
                caller=caller,
                caller_name=caller_name if caller is not None else None,
                caller_reason=None if caller is not None else caller_reason(source_key),
                callee=callee if code_layer else None,
                resolution=RelationResolution(resolution)
                if code_layer and resolution is not None
                else None,
                reason=reason if code_layer else "Target not checked.",
                reference=reference,
                path=path,
                line=line,
                end_line=end_line,
                column=column,
                part=part,
            )
            for (
                key,
                expression,
                kind,
                caller,
                caller_name,
                source_key,
                callee,
                resolution,
                reason,
                reference,
                path,
                line,
                end_line,
                column,
                part,
            ) in rows[:_SEARCH_LIMIT]
        ],
        "truncated": len(rows) > _SEARCH_LIMIT,
    }


def read_definitions(db: sqlite3.Connection, query: DefinitionQuery) -> DefinitionPage:
    """Keep declarations with a source location or explicit declaration evidence."""
    clauses = [LOCATED_DEFINITION]
    params: list[str | int] = []
    if query.text:
        clauses.append("instr(lower(name),lower(?))>0")
        params.append(query.text)
    if query.file is not None:
        clauses.append("coalesce(loc_path, json_extract(body,'$.declaration_evidence[0].path'))=?")
        params.append(query.file)
    if query.tests_only:
        clauses.append("is_test=1")
    elements = ALL_ELEMENTS_CTE if query.code_layer else _SCAN_ELEMENTS_CTE
    rows = db.execute(
        f"WITH {elements} "
        "SELECT id, name, kind, loc_ref, is_test, part, "
        "coalesce(loc_path, json_extract(body,'$.declaration_evidence[0].path')) AS path, "
        "coalesce(loc_line, json_extract(body,'$.declaration_evidence[0].line')) AS line, "
        "coalesce(body_end_line, loc_end_line, "
        "json_extract(body,'$.declaration_evidence[0].end_line')) AS end_line, loc_col "
        f"FROM all_el WHERE {' AND '.join(clauses)} "
        "ORDER BY path, line, id LIMIT ?",
        (*params, _SEARCH_LIMIT + 1),
    ).fetchall()
    return {
        "items": [
            _Definition(
                id=key,
                name=name,
                kind=kind,
                reference=reference,
                is_test=bool(is_test) if is_test is not None else None,
                part=part,
                path=path,
                line=line,
                end_line=end_line,
                column=column,
            )
            for (key, name, kind, reference, is_test, part, path, line, end_line, column) in rows[
                :_SEARCH_LIMIT
            ]
        ],
        "truncated": len(rows) > _SEARCH_LIMIT,
    }


def defines(db: sqlite3.Connection, query: DefinitionQuery) -> bool:
    """Whether a definition has exactly the searched name, in the searched file if one is given.

    A published name holds its owners (`p.Order.run`) and can end with a place (`run [3:9]`).
    """
    return (
        db.execute(
            f"WITH {ALL_ELEMENTS_CTE} SELECT 1 FROM all_el WHERE {LOCATED_DEFINITION} "
            "AND instr('.'||name||' [', '.'||:text||' [')>0 AND (:file IS NULL OR "
            "coalesce(loc_path, json_extract(body,'$.declaration_evidence[0].path'))=:file) "
            "LIMIT 1",
            {"text": query.text, "file": query.file},
        ).fetchone()
        is not None
    )


def _connector_bindings(db: sqlite3.Connection) -> dict[str, tuple[str, str]]:
    """Compare only Core-measured deployments. Do not bind a deployment in the shell."""
    return {
        key: (target, json.dumps(json.loads(binding), sort_keys=True))
        for key, target, binding in db.execute(
            f"WITH {ALL_RELATIONS_CTE} "
            "SELECT id, target, json_extract(body,'$.connector.binding') FROM all_rel "
            "WHERE kind='call' AND target IS NOT NULL "
            "AND json_type(body,'$.connector.binding')='object'"
        )
    }


class BindingChanges(NamedTuple):
    """Call IDs grouped by the target they lost or gained on each side."""

    removed: dict[str, set[str]]
    added: dict[str, set[str]]


def binding_changes(before: sqlite3.Connection, after: sqlite3.Connection) -> BindingChanges:
    """Compare published connector bindings by call identity and target."""
    left, right = _connector_bindings(before), _connector_bindings(after)
    removed: dict[str, set[str]] = {}
    added: dict[str, set[str]] = {}
    for key, (target, _) in left.items() - right.items():
        removed.setdefault(target, set()).add(key)
    for key, (target, _) in right.items() - left.items():
        added.setdefault(target, set()).add(key)
    return BindingChanges(removed, added)
