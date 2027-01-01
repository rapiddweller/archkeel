# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Read the direct outgoing calls of one definition across Base and Code stores."""

from __future__ import annotations

import json
import sqlite3
from collections.abc import Callable, Iterable
from contextlib import nullcontext
from pathlib import Path

from ..records.locations import Row
from ..records.rows import record_object
from ..snapshot.store import open_snapshot

_OPEN_CALL_RESOLUTIONS = frozenset({"unresolved", "unknown", "candidate", "source_candidate"})


def _outgoing_evidence_state(
    target: str | None, resolution: str, declaration_origin: str | None
) -> str:
    """Match Inspector's six-state classifier without promoting candidates to resolved."""
    if target is not None and resolution in ("resolved", "local"):
        return "direct"
    if resolution == "partially_resolved":
        return "partial"
    if declaration_origin is not None:
        return declaration_origin
    return "candidate" if resolution in ("source_candidate", "candidate") else "unknown"


def linked_declarations(
    db: sqlite3.Connection,
    rel_ids: list[str],
    *,
    same_page: bool,
) -> dict[str, tuple[str, str, str]]:
    """Return unique linked declaration targets keyed by relation ID.

    A code call can supersede an unresolved call while keeping the scan's declaration.
    Match navigation.rs: duplicate, unverified, dangling, ambiguous or cross-part links stay open.
    """
    if not rel_ids:
        return {}
    found: dict[str, tuple[str, str, str]] = {}
    # Bind chunks of 450 because each relation ID list is passed twice (900 parameters total).
    for start in range(0, len(rel_ids), 450):
        chunk = rel_ids[start : start + 450]
        marks = ",".join("?" * len(chunk))
        rows = db.execute(
            "WITH calls AS MATERIALIZED ("
            f"SELECT r.id, r.part, r.fact_id FROM main.relation r WHERE r.id IN ({marks}) "
            "AND NOT EXISTS (SELECT 1 FROM code.code_superseded_relation s WHERE s.id=r.id) "
            f"UNION ALL SELECT id, part, fact_id FROM code.code_relation WHERE id IN ({marks})), "
            "links AS ("
            "SELECT r.part, r.body, 1 AS scanned FROM main.relation r "
            "WHERE r.kind='source_call' AND NOT EXISTS "
            "(SELECT 1 FROM code.code_superseded_relation s WHERE s.id=r.id) "
            "UNION ALL SELECT part, body, 0 AS scanned FROM code.code_relation "
            "WHERE kind='source_call'), "
            "elements AS ("
            "SELECT id, part, fact_id, name FROM main.element "
            "UNION ALL SELECT id, part, fact_id, name FROM code.code_element) "
            "SELECT c.id, min(e.id), min(e.name), max(h.scanned) FROM calls c "
            "JOIN links h ON c.part IS h.part AND c.fact_id=json_extract(h.body,'$.call_id') "
            "LEFT JOIN elements e ON e.part IS h.part "
            "AND e.fact_id=json_extract(h.body,'$.declaration_id') "
            "WHERE c.fact_id IS NOT NULL AND c.fact_id!='' "
            "GROUP BY c.id "
            "HAVING count(*)=1 AND count(e.id)=1 "
            "AND min(coalesce(json_extract(h.body,'$.trust'),''))='linked'",
            (*chunk, *chunk),
        )
        for rel_id, decl_id, decl_name, scanned in rows:
            if isinstance(decl_id, str) and decl_id:
                origin = "snapshot" if same_page and scanned else "index"
                name = decl_name if isinstance(decl_name, str) else ""
                found[str(rel_id)] = (decl_id, name, origin)
    return found


def _element_names(db: sqlite3.Connection, ids: list[str], part: str | None) -> dict[str, str]:
    if not ids:
        return {}
    found: dict[str, str] = {}
    for start in range(0, len(ids), 900):
        chunk = ids[start : start + 900]
        marks = ",".join("?" * len(chunk))
        for elem_id, name in db.execute(
            "WITH elements AS ("
            "SELECT id, part, name FROM main.element "
            "UNION ALL SELECT id, part, name FROM code.code_element) "
            f"SELECT id, name FROM elements WHERE id IN ({marks}) AND part IS ?",
            (*chunk, part),
        ):
            if isinstance(name, str) and name:
                found[str(elem_id)] = name
    return found


def _outgoing_evidence(
    db: sqlite3.Connection, rel_ids: list[str]
) -> dict[str, list[dict[str, object]]]:
    """Batch-load deduplicated ordered evidence sites for Base + Code relations."""
    if not rel_ids:
        return {}
    found: dict[str, list[dict[str, object]]] = {}
    for start in range(0, len(rel_ids), 900):
        chunk = rel_ids[start : start + 900]
        marks = ",".join("?" * len(chunk))
        # Use UNION so an identical non-superseded rel_id in main and code is emitted once.
        rows = db.execute(
            "WITH ev AS ("
            "SELECT re.relation_id, re.seq, sf.path, l.line, l.ref_id "
            "FROM main.relation_evidence re "
            "JOIN main.location l ON l.loc_id=re.loc_id "
            "JOIN main.source_file sf ON sf.file_id=l.file_id "
            "WHERE NOT EXISTS (SELECT 1 FROM code.code_superseded_relation s "
            "WHERE s.id=re.relation_id) "
            "UNION "
            "SELECT re.relation_id, re.seq, sf.path, l.line, l.ref_id "
            "FROM code.code_relation_evidence re "
            "JOIN code.location l ON l.loc_id=re.loc_id "
            "JOIN code.source_file sf ON sf.file_id=l.file_id) "
            "SELECT relation_id, path, line, ref_id FROM ev "
            f"WHERE relation_id IN ({marks}) ORDER BY relation_id, seq",
            chunk,
        )
        for rel_id, path, line, ref_id in rows:
            found.setdefault(str(rel_id), []).append(
                {"path": str(path), "line": int(line), "reference": str(ref_id)}
            )
    return found


def read_outgoing(
    db: sqlite3.Connection,
    symbol: str,
    index: str,
    page: Path,
    offset: int,
    page_size: int,
    summary: tuple[Row, frozenset[str]],
    source: Callable[[dict[str, int]], Row],
    *,
    same_page: bool,
    definition_rows: Callable[
        [sqlite3.Connection, sqlite3.Connection, Iterable[str]],
        dict[str, tuple[str, str, str | None]],
    ],
    cut: Callable[[str], tuple[str, bool]],
    not_indexed_reason: str,
    deeper_gap: str,
) -> Row:
    """Page the outgoing calls of `symbol` across Base and Code stores without name joins."""
    coverage, observed_gaps = summary
    with nullcontext(db) if same_page else open_snapshot(page) as shown_page:
        selected = definition_rows(db, shown_page, (symbol,)).get(symbol)
        if selected is None:
            return {"index": index, "direction": "out", "reason": not_indexed_reason}
        selected_name, _, selected_part = selected
        raw_rows = db.execute(
            "WITH calls AS ("
            "SELECT r.id, r.source, r.target, r.part, r.resolution, r.fact_id, "
            "r.source_name, r.target_name, r.count, r.body FROM main.relation r "
            "WHERE r.kind='call' AND r.source=? AND r.part IS ? "
            "AND NOT EXISTS (SELECT 1 FROM code.code_superseded_relation s WHERE s.id=r.id) "
            "UNION ALL "
            "SELECT r.id, r.source, r.target, r.part, r.resolution, r.fact_id, "
            "r.source_name, r.target_name, r.count, r.body FROM code.code_relation r "
            "WHERE r.kind='call' AND r.source=? AND r.part IS ?) "
            "SELECT id, source, target, part, resolution, fact_id, "
            "source_name, target_name, count, body FROM calls ORDER BY id",
            (symbol, selected_part, symbol, selected_part),
        ).fetchall()
        unique: dict[str, tuple[object, ...]] = {}
        for row in raw_rows:
            rel_id = str(row[0])
            existing = unique.get(rel_id)
            if existing is not None:
                if tuple(existing) != tuple(row):
                    raise ValueError("duplicate call site identity")
                continue
            unique[rel_id] = row
        rows = list(unique.values())
        open_ids = [
            str(row[0])
            for row in rows
            if row[2] is None and str(row[4] or "") in _OPEN_CALL_RESOLUTIONS
        ]
        declarations = {
            rel_id: (decl_id, decl_name, origin)
            for rel_id, (decl_id, decl_name, origin) in linked_declarations(
                db, open_ids, same_page=same_page
            ).items()
            if decl_name
        }
        counts = {
            "direct": 0,
            "partial": 0,
            "snapshot": 0,
            "index": 0,
            "candidate": 0,
            "unknown": 0,
        }
        for row in rows:
            rel_id = str(row[0])
            target = None if row[2] is None else str(row[2])
            resolution = str(row[4] or "unknown")
            decl = declarations.get(rel_id)
            state = _outgoing_evidence_state(target, resolution, decl[2] if decl else None)
            counts[state] += 1
        shown = rows[offset : offset + page_size]
        rel_ids = [str(row[0]) for row in shown]
        ev_by_rel = _outgoing_evidence(db, rel_ids)
        missing_names = [str(row[2]) for row in shown if row[2] is not None and not row[7]]
        fallback_names = _element_names(db, missing_names, selected_part)
        target_ids = [str(row[2]) for row in shown if row[2] is not None]
        on_page_targets = set(definition_rows(db, shown_page, target_ids))
        references: dict[str, int] = {}
        items: list[Row] = []
        for row in shown:
            rel_id = str(row[0])
            target = None if row[2] is None else str(row[2])
            resolution = str(row[4] or "unknown")
            body = record_object(json.loads(str(row[9]))) if row[9] else {}
            sites = ev_by_rel.get(rel_id, [])
            primary = sites[0] if sites else None
            path = str(primary["path"]) if primary and primary.get("path") else None
            raw_line = primary.get("line") if primary else None
            line = (
                raw_line if isinstance(raw_line, int) and not isinstance(raw_line, bool) else None
            )
            raw_ref = primary.get("reference") if primary else None
            ref = raw_ref if isinstance(raw_ref, str) else None
            if ref is not None and line is not None:
                references[ref] = line
            binding = body.get("binding")
            binding_kind = (
                binding["kind"]
                if isinstance(binding, dict) and isinstance(binding.get("kind"), str)
                else None
            )
            expression = body.get("expression") if isinstance(body.get("expression"), str) else None
            detail = body.get("reason") if isinstance(body.get("reason"), str) else None
            callee_name = (
                str(row[7])
                if isinstance(row[7], str) and row[7]
                else (fallback_names.get(target) if target is not None else None)
            )
            item: Row = {
                "relation": rel_id,
                "caller": symbol,
                "caller_name": str(row[6]) if isinstance(row[6], str) and row[6] else selected_name,
                "callee": target,
                "callee_name": callee_name,
                "on_page": target in on_page_targets if target is not None else False,
                "path": path,
                "line": line,
                "resolution": resolution,
                "expression": expression,
                "binding_kind": binding_kind,
                "detail": detail,
                "reference": ref,
            }
            if decl := declarations.get(rel_id):
                item["declaration_id"] = decl[0]
                item["declaration_name"] = decl[1]
                item["declaration_origin"] = decl[2]
            items.append(item)
        texts = source(references) if references else {}
        for item in items:
            item_ref = item.pop("reference")
            text = texts.get(item_ref) if isinstance(item_ref, str) else None
            item["text"], item["text_cut"] = (
                cut(text.strip()) if isinstance(text, str) else (None, False)
            )
    end = offset + len(shown)
    gaps = sorted(gap for gap in observed_gaps if gap != deeper_gap)
    return {
        "index": index,
        "direction": "out",
        "reason": None,
        "items": items,
        "total": len(rows),
        "counts": counts,
        "next_cursor": f"{index}:{end}" if end < len(rows) else None,
        "gaps": gaps,
        "limitations": coverage["call_coverage_limitations"],
        "limitations_total": coverage["call_coverage_limitations_total"],
    }
