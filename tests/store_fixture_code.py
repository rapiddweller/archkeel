# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Test-only format-26 Code-layer projection (`code_file`, `code_file_gap`, `code_body`, `code_coverage`)."""

from __future__ import annotations

import hashlib
import json
import sqlite3
from collections import defaultdict
from collections.abc import Mapping
from pathlib import Path
from typing import Any

from archkeel.explorer.source.files import read_snapshot_bytes
from store_fixture_ddl import (
    CURRENT_STORE_FORMAT,
    Row,
    compact_json,
    init_code_schema,
    is_sha256_hex,
)


def _opt_str(val: object) -> str | None:
    return val if isinstance(val, str) else None


def _navigation(part: Mapping[str, Any], locations: Mapping[str, Any]) -> dict[str, Row]:
    candidates: dict[str, Mapping[str, Any]] = {}
    ambiguous: set[str] = set()
    for row in part.get("source_call_candidates") or ():
        if not isinstance(row, Mapping) or not isinstance(key := row.get("call_id"), str):
            continue
        if key in candidates or row.get("trust") != "linked":
            ambiguous.add(key)
        candidates[key] = row
    if not candidates:
        return {}
    imports = {
        str(r["id"]): [e for e in (r.get("evidence_ids") or ()) if isinstance(e, str)]
        for r in (part.get("imports") or ())
        if isinstance(r, Mapping) and isinstance(r.get("id"), str)
    }
    links: dict[str, Row] = {}
    for key, row in candidates.items():
        if key in ambiguous:
            continue
        binding = row.get("binding") if isinstance(row.get("binding"), Mapping) else {}
        chain = [row]
        if binding.get("kind") == "constructed":
            ctor = _opt_str(binding.get("constructor_id"))
            if not ctor or ctor in ambiguous or ctor not in candidates:
                continue
            origin = candidates[ctor]
            if origin.get("declaration_id") != binding.get("class_id"):
                continue
            chain.append(origin)
        ids: list[str] = []
        missing = False
        for cand in chain:
            ce, de = _opt_str(cand.get("call_evidence")), _opt_str(cand.get("declaration_evidence"))
            if not ce or not de:
                missing = True
                break
            ids.extend((ce, de))
            witness = cand.get("binding") if isinstance(cand.get("binding"), Mapping) else {}
            for fld in ("import_id", "export_id"):
                if fld in witness:
                    rec = imports.get(str(witness.get(fld) or ""))
                    if not rec:
                        missing = True
                        break
                    ids.extend(rec)
        if not missing and all(
            isinstance(loc := locations.get(i), Mapping) and loc.get("line") for i in ids
        ):
            links[key] = {
                "target_definition_id": row["declaration_id"],
                "status": "source_candidate",
                "binding": dict(binding),
                "evidence_ids": list(dict.fromkeys(ids)),
            }
    return links


def code_projection(topology: Mapping[str, Any]) -> Row:
    """Apply Code-layer call upgrades (TypeScript compiler signature + linked source candidates)."""
    locations = topology.get("locations") if isinstance(topology.get("locations"), Mapping) else {}
    parts: list[Row] = []
    for part in topology.get("explorer") or ():
        if not isinstance(part, Mapping):
            continue
        items = None
        if part.get("symbols") is not None:
            items = [
                {
                    k: sym[k]
                    for k in (
                        "id",
                        "kind",
                        "qualified_name",
                        "module",
                        "module_file",
                        "lexical_parent_id",
                        "is_test",
                        "body_end_line",
                        "evidence_ids",
                    )
                    if k in sym
                }
                for sym in (part.get("symbols") or ())
                if isinstance(sym, Mapping)
            ]
        links = _navigation(part, locations)
        ts = part.get("language") == "typescript"
        calls = None
        if part.get("calls") is not None:
            calls = []
            for call in part.get("calls") or ():
                if not isinstance(call, Mapping):
                    continue
                proj: Row = {
                    k: call[k]
                    for k in (
                        "id",
                        "source_definition_id",
                        "source_module",
                        "source_file",
                        "target_definition_id",
                        "expression",
                        "reason",
                        "targets",
                        "status",
                        "evidence_ids",
                    )
                    if k in call
                }
                if ts and call.get("target_definition_id") and call.get("status") == "partially_resolved":
                    proj["status"] = "source_candidate"
                    proj["binding"] = {"kind": "compiler_signature"}
                    if not proj.get("reason"):
                        proj["reason"] = "The compiler signature does not prove a runtime callee."
                cid = _opt_str(call.get("id")) or ""
                link = links.get(cid)
                if link and not call.get("target_definition_id") and call.get("source_definition_id"):
                    c_ev = [e for e in (call.get("evidence_ids") or ()) if isinstance(e, str)]
                    if link["evidence_ids"][0] in c_ev:
                        proj.update(link)
                calls.append(proj)
        parts.append(
            {
                **{k: part.get(k) for k in ("part", "language", "files", "imports")},
                "symbols": items,
                "calls": calls,
            }
        )
    return dict(topology) | {"explorer": parts}


def populate_code_layer(
    db: sqlite3.Connection,
    topology: Mapping[str, Any],
    root: Path,
    auto_digests: Mapping[str, str],
    explicit_digests: Mapping[str, str] | None,
) -> None:
    """Attach an in-memory `code` schema and populate format-26 Code tables."""
    init_code_schema(db)
    for tbl in ("snapshot_meta", "code_file", "code_file_gap", "code_body", "code_coverage"):
        db.execute(f"DELETE FROM code.{tbl}")
    base_ev = db.execute("SELECT evidence_key FROM snapshot_meta LIMIT 1").fetchone()
    ev_key = str(base_ev[0]) if base_ev else "source"
    db.execute(
        "INSERT INTO code.snapshot_meta VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
        (
            CURRENT_STORE_FORMAT, "code", "discovery", ev_key, None, "code", None, None,
            str(root.resolve()), None, None, None, None, None, None, 0, "archkeel.toml", 0, 1,
        ),
    )

    locations = topology.get("locations") if isinstance(topology.get("locations"), Mapping) else {}
    gapped: set[tuple[str | None, str | None]] = set()
    gap_seq = 0
    for gap in topology.get("collection_gaps") or ():
        if not isinstance(gap, Mapping):
            continue
        ev_ids = [e for e in (gap.get("evidence") or ()) if isinstance(e, str)]
        gpart = _opt_str(gap.get("part"))
        for key in ev_ids or (None,):
            site = locations.get(key) if key and isinstance(locations.get(key), Mapping) else {}
            gpath = _opt_str(site.get("path"))
            gapped.add((gpart, gpath))
            detail = {**gap, **site, "evidence": key}
            db.execute(
                "INSERT INTO code.code_file_gap VALUES (?,?,?,?,?,?,?,?,?,?)",
                (
                    gap_seq,
                    gpath,
                    gpart,
                    str(gap.get("kind") or ""),
                    str(gap.get("reason") or ""),
                    site.get("line") if type(site.get("line")) is int else None,
                    site.get("end_line") if type(site.get("end_line")) is int else None,
                    (site.get("column") if "column" in site else site.get("col"))
                    if type(site.get("column") if "column" in site else site.get("col")) is int
                    else None,
                    key,
                    compact_json(detail),
                ),
            )
            gap_seq += 1

    defs = {
        (part, path): (syms, tests)
        for part, path, syms, tests in db.execute(
            "SELECT e.part, sf.path, count(*), count(*) FILTER(WHERE e.is_test=1) "
            "FROM element e JOIN location l ON l.loc_id=e.source_loc_id "
            "JOIN source_file sf ON sf.file_id=l.file_id "
            "WHERE e.id GLOB 'definition[:@]*' GROUP BY 1,2"
        )
    }
    rels = {
        (part, path): (imps, calls, unlinked)
        for part, path, imps, calls, unlinked in db.execute(
            "SELECT r.part, sf.path, "
            "count(*) FILTER(WHERE r.kind='import_site'), "
            "count(*) FILTER(WHERE r.kind='call'), "
            "count(*) FILTER(WHERE r.kind='call' AND (r.target IS NULL OR "
            "coalesce(r.resolution,'') NOT IN ('resolved','source_candidate'))) "
            "FROM relation r LEFT JOIN location l ON l.loc_id=r.loc_id "
            "LEFT JOIN source_file sf ON sf.file_id=l.file_id "
            "WHERE r.kind IN ('call','import_site') GROUP BY 1,2"
        )
    }
    digests = explicit_digests if explicit_digests is not None else auto_digests
    cov_map = {
        c.get("part"): c
        for c in (topology.get("coverage") or ())
        if isinstance(c, Mapping)
    }
    remaining = set(digests)
    for inv in topology.get("explorer") or ():
        if not isinstance(inv, Mapping):
            continue
        part = _opt_str(inv.get("part"))
        report = cov_map.get(part) if isinstance(cov_map.get(part), Mapping) else {}
        states = report.get("states") if isinstance(report.get("states"), Mapping) else {}
        observed = {
            str(f["path"])
            for f in (inv.get("files") or ())
            if isinstance(f, Mapping) and isinstance(f.get("path"), str)
        }
        selected = (
            {s for s in (report.get("selected_files") or ()) if isinstance(s, str)}
            if "selected_files" in report
            else set()
        )
        has_syms = inv.get("symbols") is not None
        has_imps = inv.get("imports") is not None
        has_calls = inv.get("calls") is not None
        for path in sorted(observed | selected):
            remaining.discard(path)
            s_cnt, t_cnt = defs.get((part, path), (0, 0))
            i_cnt, c_cnt, u_cnt = rels.get((part, path), (0, 0, 0))
            raw_d = digests.get(path)
            status, reason = _classify_file(
                raw_d,
                _opt_str(states.get("source")),
                _opt_str(states.get("source_calls")),
                path in observed,
                (part, path) in gapped,
                u_cnt,
                has_syms and has_imps and has_calls,
            )
            db.execute(
                "INSERT INTO code.code_file VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?)",
                (
                    path,
                    part,
                    _opt_str(inv.get("language")),
                    raw_d if is_sha256_hex(raw_d) else None,
                    status,
                    reason,
                    _opt_str(states.get("source")),
                    _opt_str(states.get("source_calls")),
                    s_cnt if has_syms else None,
                    t_cnt if has_syms else None,
                    i_cnt if has_imps else None,
                    c_cnt if has_calls else None,
                    u_cnt if has_calls else None,
                ),
            )
    exp_parts = [e for e in (topology.get("explorer") or ()) if isinstance(e, Mapping)]
    selection_known = bool(exp_parts) and all(
        "selected_files" in (cov_map.get(_opt_str(e.get("part"))) or {}) for e in exp_parts
    )
    for path in sorted(remaining):
        raw_d = digests.get(path)
        if raw_d == "missing":
            st, rsn = "missing", "absent_at_scan"
        elif not is_sha256_hex(raw_d):
            st, rsn = "excluded", "not_regular"
        elif selection_known:
            st, rsn = "excluded", "not_selected"
        else:
            st, rsn = "unknown", "no_file_observation"
        db.execute(
            "INSERT INTO code.code_file VALUES (?,?,?,?,?,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL)"
            if rsn is None
            else "INSERT INTO code.code_file VALUES (?,?,?,?,?,?,NULL,NULL,NULL,NULL,NULL,NULL,NULL)",
            (path, None, None, raw_d if is_sha256_hex(raw_d) else None, st, *(() if rsn is None else (rsn,))),
        )

    test_defs = db.execute(
        "SELECT count(*) FROM element WHERE id GLOB 'definition[:@]*' AND is_test=1"
    ).fetchone()[0]
    unlinked_tot, cand_tot = db.execute(
        "SELECT count(*) FILTER(WHERE target IS NULL OR coalesce(resolution,'') NOT IN ('resolved','source_candidate')), "
        "count(*) FILTER(WHERE resolution='source_candidate') FROM relation WHERE kind='call'"
    ).fetchone()
    db.execute(
        "INSERT INTO code.code_coverage VALUES (1,?,?,?,?,NULL)",
        (test_defs, unlinked_tot, cand_tot, 0),
    )
    _populate_code_bodies(db, root, digests)


def _classify_file(
    raw_d: str | None,
    s_src: str | None,
    s_calls: str | None,
    observed: bool,
    is_gapped: bool,
    unlinked: int,
    complete_inv: bool,
) -> tuple[str, str | None]:
    if raw_d == "missing":
        return "missing", "absent_at_scan"
    if s_src == "unsupported":
        return "unsupported", "unsupported_source"
    if not observed:
        return "unknown", "no_file_observation"
    if not is_sha256_hex(raw_d):
        return "unknown", "no_snapshot_digest"
    if is_gapped:
        return "partial", "collection_gap"
    if unlinked > 0:
        return "partial", "unlinked_calls"
    if not complete_inv:
        return "unknown", "incomplete_inventory"
    if s_src is None or s_calls is None:
        return "unknown", "missing_part_coverage"
    if s_src != "complete" or s_calls != "complete":
        return "partial", "part_coverage_incomplete"
    return "indexed", None


def _populate_code_bodies(
    db: sqlite3.Connection, root: Path, digests: Mapping[str, str]
) -> None:
    ranges: dict[str, list[tuple[str, int, int]]] = defaultdict(list)
    for eid, path, start, end_l, raw_body in db.execute(
        "SELECT e.id, sf.path, l.line, coalesce(e.body_end_line, l.end_line), e.body "
        "FROM element e JOIN location l ON l.loc_id=e.source_loc_id "
        "JOIN source_file sf ON sf.file_id=l.file_id "
        "WHERE e.id GLOB 'definition[:@]*'"
    ):
        if path not in digests or not is_sha256_hex(digests.get(path)):
            continue
        body = json.loads(raw_body) if raw_body else {}
        if isinstance(body.get("declaration_evidence"), list) and len(body["declaration_evidence"]) > 1:
            continue
        end_line = end_l if type(end_l) is int else start
        if type(start) is int and start >= 1 and end_line >= start:
            ranges[str(path)].append((str(eid), start, end_line))
    for path, spans in ranges.items():
        data = read_snapshot_bytes(root, path, digests[path])
        if data is None:
            continue
        lines = data.split(b"\n")
        for key, start, end in spans:
            if not 1 <= start <= end <= len(lines):
                raise ValueError("definition outside measured source")
            digest = hashlib.sha256(b"\n".join(lines[start - 1 : end])).hexdigest()
            db.execute("INSERT INTO code.code_body VALUES (?,?)", (key, digest))
