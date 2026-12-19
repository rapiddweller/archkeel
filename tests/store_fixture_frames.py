# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Test-only projection of synthetic `frame` documents into format-26 Base tables."""

from __future__ import annotations

import json
import sqlite3
from collections.abc import Mapping
from typing import Any

from store_fixture_ddl import compact_json, is_sha256_hex
from store_fixture_verdict import (
    _ensure_meta,
    _opt_str,
    _populate_coverage_and_gaps,
    _status_exit_code,
)


def apply_frame_overrides(db: sqlite3.Connection, doc: Mapping[str, Any]) -> None:
    """Apply synthetic `frame` document sections directly into format-26 Base tables."""
    verif = doc.get("verification") if isinstance(doc.get("verification"), Mapping) else None
    rev = (
        verif.get("revision")
        if isinstance(verif, Mapping) and isinstance(verif.get("revision"), Mapping)
        else {}
    )
    _ensure_meta(
        db,
        artifact_kind="verification" if verif is not None else "discovery",
        contract_revision=_opt_str(rev.get("contract_revision"))
        or _opt_str(doc.get("contract_revision")),
        contract_digest=_opt_str(doc.get("contract_digest")),
        git_head=_opt_str(rev.get("git_head")),
        dirty=rev.get("dirty") if isinstance(rev.get("dirty"), bool) else None,
        limitations_recorded=bool(doc.get("limitations_recorded")),
    )
    if "git_head" in rev:
        db.execute("UPDATE snapshot_meta SET built_at_head=?", (_opt_str(rev.get("git_head")),))
        db.execute("CREATE TEMP TABLE IF NOT EXISTS _explicit_head(flag INTEGER)")
    _populate_coverage_and_gaps(db, doc)
    locations = doc.get("locations") if isinstance(doc.get("locations"), Mapping) else {}
    if isinstance(rats := doc.get("rule_rationales"), Mapping):
        for rule, text in rats.items():
            if isinstance(rule, str) and isinstance(text, str):
                db.execute("INSERT OR REPLACE INTO rationale VALUES (?,?)", (rule, text))
    if isinstance(lims := doc.get("limitations"), list):
        db.execute("DELETE FROM limitation")
        for seq, lim in enumerate(lims):
            if isinstance(lim, Mapping):
                col_raw = lim.get("col") if "col" in lim else lim.get("column")
                db.execute(
                    "INSERT INTO limitation VALUES (?,?,?,?,?,?,?,?,?,?)",
                    (
                        seq,
                        str(lim.get("producer") or ""),
                        str(lim.get("cause") or ""),
                        str(lim.get("producer_version") or ""),
                        str(lim.get("reason") or ""),
                        _opt_str(lim.get("code")),
                        _opt_str(lim.get("file")),
                        lim.get("line") if type(lim.get("line")) is int else None,
                        col_raw if type(col_raw) is int else None,
                        compact_json(list(lim.get("evidence_ids") or ())),
                    ),
                )
    _apply_windows_and_engineering(db, doc, locations)
    _apply_verif_section(db, doc, verif, locations)


def _apply_windows_and_engineering(
    db: sqlite3.Connection, doc: Mapping[str, Any], locations: Mapping[str, Any]
) -> None:
    if isinstance(wins := doc.get("windows"), Mapping):
        db.execute("DELETE FROM verification_window")
        for rule, items in wins.items():
            for w in items if isinstance(items, list) else ():
                if isinstance(w, Mapping):
                    comp = w.get("component") if isinstance(w.get("component"), Mapping) else {}
                    ev = w.get("evidence")
                    ev0 = ev[0] if isinstance(ev, list) and ev else None
                    loc = (
                        locations.get(ev0)
                        if isinstance(ev0, str) and isinstance(locations.get(ev0), Mapping)
                        else {}
                    )
                    line = (
                        loc.get("line")
                        if type(loc.get("line")) is int
                        else (w.get("line") if type(w.get("line")) is int else None)
                    )
                    db.execute(
                        "INSERT OR REPLACE INTO verification_window VALUES (?,?,?,?,?,?,?,?,?)",
                        (
                            str(rule),
                            str(w.get("id") or ""),
                            str(w.get("window_kind") or ""),
                            _opt_str(comp.get("kind")),
                            _opt_str(comp.get("component_id")),
                            _opt_str(loc.get("path")) or _opt_str(w.get("file")),
                            line,
                            int(w.get("approval") is not None),
                            compact_json(w),
                        ),
                    )
    if isinstance(rw := doc.get("rule_windows"), Mapping):
        db.execute("DELETE FROM rule_window")
        for rule, item in rw.items():
            if isinstance(item, Mapping):
                db.execute(
                    "INSERT INTO rule_window VALUES (?,?,?)",
                    (str(rule), compact_json(list(item.get("ids") or ())), compact_json(item)),
                )
    if isinstance(wp := doc.get("window_patterns"), Mapping):
        db.execute("DELETE FROM window_pattern")
        for rule, pmap in wp.items():
            if isinstance(pmap, Mapping):
                for seq, (pid, body) in enumerate(pmap.items()):
                    db.execute(
                        "INSERT INTO window_pattern VALUES (?,?,?,?)",
                        (str(rule), seq, str(pid), compact_json(body)),
                    )
    if isinstance(wi := doc.get("window_inventory"), Mapping):
        db.execute("DELETE FROM window_inventory")
        for rule, body in wi.items():
            db.execute("INSERT INTO window_inventory VALUES (?,?)", (str(rule), compact_json(body)))
    if isinstance(eng := doc.get("engineering"), Mapping):
        db.execute("DELETE FROM engineering_observation")
        for rule, body in eng.items():
            if isinstance(body, Mapping):
                enriched = json.loads(json.dumps(body))
                for site in enriched.get("sites") or ():
                    if isinstance(site, dict):
                        res_locs = [
                            locations[eid]
                            for eid in (site.get("evidence") or ())
                            if isinstance(eid, str) and eid in locations
                        ]
                        if res_locs:
                            site["locations"] = res_locs
                db.execute(
                    "INSERT INTO engineering_observation VALUES (?,?,?,?,?)",
                    (
                        str(rule),
                        str(rule),
                        _opt_str(body.get("effect")),
                        int(bool(body.get("complete"))),
                        compact_json(enriched),
                    ),
                )


def _apply_verif_section(
    db: sqlite3.Connection,
    doc: Mapping[str, Any],
    verif: Mapping[str, Any] | None,
    locations: Mapping[str, Any],
) -> None:
    sys_parts = (
        doc.get("system", {}).get("parts") or ()
        if isinstance(doc.get("system"), Mapping)
        else ()
    )
    ind_seq = 0
    for part_id, ind in [
        (None, doc.get("rust_indirect_calls")),
        *[(_opt_str(p.get("id")), p.get("rust_indirect_calls")) for p in sys_parts if isinstance(p, Mapping)],
    ]:
        if isinstance(ind, Mapping) and isinstance(wins := ind.get("windows"), list):
            if ind_seq == 0:
                db.execute("DELETE FROM rust_indirect_call")
            for w in wins:
                db.execute(
                    "INSERT INTO rust_indirect_call VALUES (?,?,?,?)",
                    (
                        ind_seq,
                        part_id,
                        _opt_str(w.get("site")) if isinstance(w, Mapping) else None,
                        compact_json(w),
                    ),
                )
                ind_seq += 1
    if verif is None:
        if ("premise" in doc or "engineering_unavailable" in doc) and db.execute(
            "SELECT 1 FROM verification_summary"
        ).fetchone():
            if "premise" in doc:
                db.execute(
                    "UPDATE verification_summary SET premise=?", (_opt_str(doc.get("premise")),)
                )
            if doc.get("engineering_unavailable") is not None:
                db.execute(
                    "UPDATE verification_summary SET engineering_unavailable=?",
                    (compact_json(doc["engineering_unavailable"]),),
                )
        return
    status = str(verif.get("status") or doc.get("status") or "UNKNOWN")
    counts = verif.get("counts") if isinstance(verif.get("counts"), Mapping) else {}
    published = {
        k: verif[k]
        for k in (
            "access_causes", "applied_premises", "contract_mode", "coverage", "gap_breakdown",
            "gap_groups", "gaps", "rules", "shared_window_gap_ids", "undecided_accesses",
            "undecided_evidence_ids", "unknown", "window_rules", "windows",
        )
        if k in verif
    }
    existing = db.execute("SELECT verdict_view_json FROM verification_summary LIMIT 1").fetchone()
    base_view = (
        json.loads(existing[0])
        if existing and existing[0]
        else {"status": status, "label": status.replace("_", " "), "premise_ids": []}
    )
    if published:
        base_view["published"] = published
    topo = doc.get("topology") if isinstance(doc.get("topology"), Mapping) else {}
    if "total" in topo:
        base_view["topology_total"] = topo["total"]
    scope = _opt_str(verif.get("scope") or doc.get("scope"))
    eng_unavail = (
        compact_json(doc["engineering_unavailable"])
        if doc.get("engineering_unavailable") is not None
        else None
    )
    missing_pkgs = (
        compact_json(verif["missing_packages"])
        if verif.get("missing_packages") is not None
        else None
    )
    c_fail = int(counts.get("FAIL") or 0)
    c_unk = int(counts.get("UNKNOWN") or 0)
    db.execute("DELETE FROM verification_summary")
    db.execute(
        "INSERT INTO verification_summary VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
        (
            str(verif.get("kind") or "current"),
            str(verif.get("mode") or doc.get("mode") or "verification"),
            status,
            _status_exit_code(status),
            scope,
            None if scope is None else int(scope == "complete"),
            _opt_str(verif.get("assumption") or doc.get("premise")),
            eng_unavail,
            verif.get("declared_rules_count") if type(verif.get("declared_rules_count")) is int else None,
            verif.get("builtin_checks_count") if type(verif.get("builtin_checks_count")) is int else None,
            verif.get("evaluated_rules_count") if type(verif.get("evaluated_rules_count")) is int else None,
            c_fail,
            c_unk,
            int(
                verif.get("findings_count")
                if type(verif.get("findings_count")) is int
                else len(verif.get("findings") or ())
            ),
            int(
                verif.get("gaps_count")
                if type(verif.get("gaps_count")) is int
                else len(verif.get("gaps") or ())
            ),
            int(counts.get("PASS") or 0),
            c_fail,
            c_unk,
            int(counts.get("CONDITIONAL_PASS") or 0),
            None if topo.get("complete") is None else int(bool(topo.get("complete"))),
            None if topo.get("truncated") is None else int(bool(topo.get("truncated"))),
            topo.get("total") if type(topo.get("total")) is int else None,
            0,
            missing_pkgs,
            compact_json(base_view),
        ),
    )
    _apply_verif_rows(db, doc, verif, locations)


def _apply_verif_rows(
    db: sqlite3.Connection,
    doc: Mapping[str, Any],
    verif: Mapping[str, Any],
    locations: Mapping[str, Any],
) -> None:
    if isinstance(prems := verif.get("premises"), list):
        db.execute("DELETE FROM rule_premise")
        for seq, p in enumerate(prems):
            if isinstance(p, Mapping):
                db.execute(
                    "INSERT INTO rule_premise VALUES (?,?,?,?,?)",
                    (
                        str(p.get("rule") or ""),
                        seq,
                        _opt_str(p.get("premise_id")),
                        _opt_str(p.get("kind")),
                        compact_json(p),
                    ),
                )
    if isinstance(ac := verif.get("access_conformance"), Mapping) and isinstance(
        ac_items := ac.get("items"), list
    ):
        db.execute("DELETE FROM access_conformance")
        for idx, item in enumerate(ac_items):
            if isinstance(item, Mapping):
                res_locs = [
                    locations[ev]
                    for ev in (item.get("evidence") or ())
                    if isinstance(ev, str) and ev in locations
                ]
                enriched = {
                    **item,
                    "locations": item.get("locations")
                    if isinstance(item.get("locations"), list)
                    else res_locs,
                }
                db.execute(
                    "INSERT INTO access_conformance VALUES (?,?,?,?,?,?,?,?,?,?,?)",
                    (
                        idx,
                        str(item.get("rule") or ""),
                        str(item.get("source_component") or ""),
                        str(item.get("target_component") or ""),
                        str(item.get("verdict") or ""),
                        _opt_str(item.get("fact_id")),
                        _opt_str(item.get("observed_binding")),
                        _opt_str(item.get("contract_declaration")),
                        _opt_str(item.get("granted_operation")),
                        _opt_str(item.get("reason")),
                        compact_json(enriched),
                    ),
                )
    if (
        isinstance(findings := verif.get("findings"), list)
        and not db.execute("SELECT 1 FROM violation LIMIT 1").fetchone()
    ):
        for idx, f in enumerate(findings):
            if isinstance(f, Mapping):
                locs = f.get("locations") if isinstance(f.get("locations"), list) else []
                at = (
                    f"{locs[0]['path']}:{locs[0]['line']}"
                    if locs
                    and isinstance(locs[0], Mapping)
                    and "path" in locs[0]
                    and "line" in locs[0]
                    else None
                )
                src_s = str(f.get("source") or "")
                tgt_s = _opt_str(f.get("target"))
                subj = src_s if tgt_s is None else f"{src_s} -> {tgt_s}"
                comps = sorted(
                    {
                        c
                        for c in (
                            f.get("source_component"),
                            f.get("target_component"),
                            f.get("component"),
                        )
                        if isinstance(c, str) and c
                    }
                )
                basis = (
                    "proven"
                    if f.get("origin") == "observed"
                    else ("declared" if f.get("origin") == "declared" else "unknown")
                )
                body = {**f, "subject": subj, "basis": basis, "components": comps, **({"at": at} if at else {})}
                db.execute(
                    "INSERT INTO violation VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
                    (
                        f"{idx:08d}",
                        str(f.get("rule") or ""),
                        _opt_str(f.get("id")),
                        _opt_str(f.get("kind")),
                        str(f.get("status") or "FAIL"),
                        _opt_str(f.get("source_component")),
                        _opt_str(f.get("target_component")),
                        _opt_str(f.get("source")),
                        tgt_s,
                        _opt_str(f.get("cause")),
                        _opt_str(f.get("observed_binding")),
                        _opt_str(f.get("contract_declaration")),
                        at,
                        compact_json(body),
                    ),
                )
    if (
        isinstance(v_rules := verif.get("rules"), list)
        and not db.execute("SELECT 1 FROM rule_verdict LIMIT 1").fetchone()
    ):
        for r in v_rules:
            if isinstance(r, Mapping) and isinstance(rid := (r.get("id") or r.get("rule")), str):
                st = str(r.get("status") or "UNKNOWN")
                rbody = {
                    "rule": rid,
                    "kind": str(r.get("kind") or ""),
                    "status": st,
                    "label": st.replace("_", " "),
                    "premise_ids": [],
                    "windows": 0,
                }
                db.execute(
                    "INSERT OR REPLACE INTO rule_verdict VALUES (?,?,?,?,?,?,?)",
                    (rid, str(r.get("kind") or ""), st, None, None, None, compact_json(rbody)),
                )
    if isinstance(srcs := doc.get("sources"), Mapping):
        for p, d in srcs.items():
            if isinstance(p, str) and is_sha256_hex(d):
                db.execute("INSERT OR REPLACE INTO source VALUES (?,?)", (p, d))
