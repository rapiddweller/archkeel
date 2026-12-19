# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Test-only format-26 verdict, target metadata, coverage, and synthetic frame overrides."""

from __future__ import annotations

import json
import sqlite3
from collections.abc import Mapping
from pathlib import Path
from typing import Any

from archkeel.explorer.records.rows import ContractRevision
from archkeel.explorer.verification.finding import (
    VerdictRows,
    dict_list,
    finding_row_body,
    finding_sort_key,
    is_sha256_text,
    unknown_row_body,
)
from store_fixture_ddl import (
    CURRENT_STORE_FORMAT,
    LocationIndex,
    Row,
    compact_json,
    init_base_schema,
    is_sha256_hex,
)


def _opt_str(val: object) -> str | None:
    return val if isinstance(val, str) else None


def _status_exit_code(status: str) -> int:
    return 0 if status in ("PASS", "CONDITIONAL_PASS") else (1 if status == "FAIL" else (3 if status == "UNKNOWN" else 2))


def _ensure_meta(
    db: sqlite3.Connection,
    *,
    artifact_kind: str = "verification",
    root: Path | None = None,
    contract_revision: str | None = None,
    contract_digest: str | None = None,
    git_head: str | None = None,
    dirty: bool | None = None,
    system_id: str | None = None,
    system_name: str | None = None,
    limitations_recorded: bool = False,
) -> None:
    init_base_schema(db)
    existing = db.execute("SELECT rowid FROM snapshot_meta LIMIT 1").fetchone()
    root_str = str(root.resolve()) if root is not None else "."
    if existing is None:
        db.execute(
            "INSERT INTO snapshot_meta VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
            (
                CURRENT_STORE_FORMAT,
                "base",
                artifact_kind,
                "source",
                "contract",
                None,
                None,
                None,
                root_str,
                contract_revision,
                contract_digest,
                git_head,
                None if dirty is None else int(dirty),
                system_id,
                system_name,
                int(limitations_recorded),
                "archkeel.toml",
                0,
                1,
            ),
        )
    else:
        if contract_digest is not None:
            db.execute("UPDATE snapshot_meta SET contract_digest=?", (contract_digest,))
        if contract_revision is not None:
            db.execute("UPDATE snapshot_meta SET contract_revision=?", (contract_revision,))
        if git_head is not None:
            db.execute("UPDATE snapshot_meta SET built_at_head=?", (git_head,))
        if dirty is not None:
            db.execute("UPDATE snapshot_meta SET built_dirty=?", (int(dirty),))
        if system_id is not None or system_name is not None:
            db.execute(
                "UPDATE snapshot_meta SET system_id=coalesce(?,system_id), "
                "system_name=coalesce(?,system_name)",
                (system_id, system_name),
            )
        if limitations_recorded:
            db.execute("UPDATE snapshot_meta SET limitations_recorded=1")


def store_verdict(
    db: sqlite3.Connection,
    rows: VerdictRows | None,
    *,
    topology: Mapping[str, Any] | None = None,
    root: Path | None = None,
    index: LocationIndex | None = None,
) -> None:
    """Populate format-26 verdict, violation, gap, rationale, and access tables from `VerdictRows`."""
    init_base_schema(db)
    if rows is None:
        return
    _ensure_meta(
        db,
        artifact_kind="verification",
        root=root,
        contract_digest=rows.contract_digest,
    )
    for table in (
        "verification_summary",
        "rationale",
        "rule_verdict",
        "rule_hold",
        "violation",
        "gap",
        "gap_location",
        "access_conformance",
        "source",
        "excluded",
    ):
        db.execute(f"DELETE FROM {table}")

    ordered_findings = (
        list(rows.findings)
        if all(f.canonical is not None for f in rows.findings)
        else sorted(rows.findings, key=finding_sort_key)
    )
    ordered_unknowns = sorted(
        rows.unknowns, key=lambda r: (r.kind, r.subject, r.at or "", r.reason)
    )
    count_pass = sum(1 for r in rows.rules if r.get("status") == "PASS")
    count_cp = sum(1 for r in rows.rules if r.get("status") == "CONDITIONAL_PASS")
    view = dict(rows.presentation) if rows.presentation is not None else None
    if view is not None and topology is not None and "total" in topology:
        view["topology_total"] = topology["total"]
    db.execute(
        "INSERT INTO verification_summary VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
        (
            "current",
            "verification",
            rows.status,
            rows.exit_code,
            "complete" if (topology or {}).get("complete") else None,
            int(bool((topology or {}).get("complete"))) if topology and "complete" in topology else None,
            None,
            None,
            len(rows.rules) or None,
            None,
            len(rows.rules) or None,
            rows.rules_violated,
            rows.unknown_rules,
            len(ordered_findings),
            len(ordered_unknowns),
            count_pass,
            rows.rules_violated,
            rows.unknown_rules,
            count_cp,
            None if topology is None or topology.get("complete") is None else int(bool(topology.get("complete"))),
            None if topology is None or topology.get("truncated") is None else int(bool(topology.get("truncated"))),
            topology.get("total") if topology and type(topology.get("total")) is int else None,
            0,
            None,
            None if view is None else compact_json(view),
        ),
    )
    db.executemany("INSERT INTO rationale VALUES (?,?)", sorted(rows.rationales.items()))
    for r in rows.rules:
        rule_id = str(r["rule"])
        db.execute(
            "INSERT INTO rule_verdict VALUES (?,?,?,?,?,?,?)",
            (
                rule_id,
                str(r.get("kind") or ""),
                str(r.get("status") or "UNKNOWN"),
                _opt_str(r.get("reason")),
                None,
                None,
                compact_json(r),
            ),
        )
    db.executemany("INSERT INTO source VALUES (?,?)", sorted(rows.sources.items()))
    db.executemany("INSERT INTO excluded VALUES (?)", [(p,) for p in sorted(set(rows.excluded))])

    for num, finding in enumerate(ordered_findings):
        body = finding_row_body(finding)
        if index is not None and finding.canonical is not None:
            for loc in dict_list(finding.canonical.get("locations")):
                p, ln = loc.get("path"), loc.get("line")
                if isinstance(p, str) and type(ln) is int and ln >= 1 and is_sha256_text(d := rows.sources.get(p)):
                    index.record_digest(p, str(d))
                    index.register_location(p, ln)
        db.execute(
            "INSERT INTO violation VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
            (
                f"{num:08d}",
                finding.rule,
                _opt_str(body.get("id")),
                _opt_str(body.get("kind")),
                str(body.get("status") or "FAIL"),
                _opt_str(body.get("source_component")),
                _opt_str(body.get("target_component")),
                _opt_str(body.get("source")),
                _opt_str(body.get("target")),
                _opt_str(body.get("cause")),
                _opt_str(body.get("observed_binding")),
                _opt_str(body.get("contract_declaration")),
                finding.at,
                compact_json(body),
            ),
        )
    for num, unk in enumerate(ordered_unknowns):
        gid = f"{num:08d}"
        ubody = unknown_row_body(unk)
        db.execute(
            "INSERT INTO gap VALUES (?,?,?,?,?,?,?,?)",
            (gid, unk.kind, unk.rule, unk.subject, unk.reason, unk.at, unk.part, compact_json(ubody)),
        )
        if unk.rule and unk.holds:
            for seq, hold in enumerate(unk.holds):
                if isinstance(hold, Mapping):
                    gids = list(hold.get("gap_ids") or ())
                    gtot = hold.get("gap_ids_total")
                    db.execute(
                        "INSERT OR REPLACE INTO rule_hold VALUES (?,?,?,?,?,?)",
                        (
                            unk.rule,
                            seq,
                            str(hold.get("kind") or hold.get("cause") or "other"),
                            _opt_str(hold.get("reason") or hold.get("detail")),
                            compact_json(gids),
                            gtot if type(gtot) is int else len(gids),
                        ),
                    )
    for idx, acc in enumerate(rows.access_conformance):
        if index is not None:
            for loc in dict_list(acc.get("locations")):
                p, ln = loc.get("path"), loc.get("line")
                if isinstance(p, str) and type(ln) is int and ln >= 1:
                    index.register_location(p, ln)
        db.execute(
            "INSERT INTO access_conformance VALUES (?,?,?,?,?,?,?,?,?,?,?)",
            (
                idx,
                str(acc.get("rule") or ""),
                str(acc.get("source_component") or ""),
                str(acc.get("target_component") or ""),
                str(acc.get("verdict") or ""),
                _opt_str(acc.get("fact_id")),
                _opt_str(acc.get("observed_binding")),
                _opt_str(acc.get("contract_declaration")),
                _opt_str(acc.get("granted_operation")),
                _opt_str(acc.get("reason")),
                compact_json(dict(acc)),
            ),
        )


def store_metadata_and_coverage(
    db: sqlite3.Connection,
    topology: Mapping[str, Any],
    root: Path,
    verdict: VerdictRows | None,
    contract_revision: ContractRevision | None,
    target_layers: tuple[Row, ...],
    target_rules: tuple[Row, ...],
    target_declarations: Row | None,
    index: LocationIndex,
) -> None:
    sys_ident = topology.get("system_identity")
    sys_id = _opt_str(sys_ident.get("id")) if isinstance(sys_ident, Mapping) else None
    sys_name = _opt_str(sys_ident.get("name")) if isinstance(sys_ident, Mapping) else None
    if contract_revision is not None:
        if verdict is not None:
            raise ValueError("a target artifact cannot contain a verdict")
        _ensure_meta(
            db,
            artifact_kind="target",
            root=root,
            contract_revision=contract_revision.digest,
            system_id=sys_id,
            system_name=sys_name,
        )
        db.execute(
            "INSERT OR REPLACE INTO contract_revision VALUES (?,?,?,?)",
            (
                contract_revision.digest,
                compact_json(dict(contract_revision.files)),
                compact_json(list(target_rules)),
                None if target_declarations is None else compact_json(dict(target_declarations)),
            ),
        )
        for seq, layer in enumerate(target_layers):
            db.execute(
                "INSERT INTO declared_layers VALUES (?,?,?,?)",
                (
                    seq,
                    _opt_str(layer.get("part")),
                    compact_json(list(layer.get("order") or layer.get("layers") or ())),
                    compact_json(layer),
                ),
            )
        if isinstance(docs := topology.get("documents"), Mapping):
            for path, doc in sorted(docs.items()):
                if isinstance(path, str) and isinstance(doc, Mapping):
                    db.execute(
                        "INSERT OR REPLACE INTO declared_document VALUES (?,?,?)",
                        (path, _opt_str(doc.get("id")), compact_json(doc)),
                    )
        return

    observed_only = bool(topology.get("observed_only"))
    art_kind = "discovery" if (verdict is None and observed_only) else "verification"
    crev = _opt_str(topology.get("contract_revision"))
    _ensure_meta(
        db,
        artifact_kind=art_kind,
        root=root,
        contract_revision=crev,
        contract_digest=verdict.contract_digest if verdict else None,
        system_id=sys_id,
        system_name=sys_name,
    )
    if verdict is not None:
        store_verdict(db, verdict, topology=topology, root=root, index=index)
    else:
        t_tot = topology.get("total")
        view_obj = {"topology_total": t_tot} if isinstance(t_tot, Mapping) else None
        db.execute(
            "INSERT INTO verification_summary VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
            (
                "current",
                "discovery" if observed_only else "verification",
                str(topology.get("verdict") or "UNKNOWN"),
                3,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                None if topology.get("complete") is None else int(bool(topology.get("complete"))),
                None if topology.get("truncated") is None else int(bool(topology.get("truncated"))),
                t_tot if type(t_tot) is int else None,
                int(observed_only),
                None,
                None if view_obj is None else compact_json(view_obj),
            ),
        )
    _populate_coverage_and_gaps(db, topology)


def _populate_coverage_and_gaps(db: sqlite3.Connection, doc: Mapping[str, Any]) -> None:
    cov_by_part = {
        (_opt_str(c.get("part")) or ""): c
        for c in (doc.get("coverage") or ())
        if isinstance(c, Mapping)
    }
    exp_list = [e for e in (doc.get("explorer") or ()) if isinstance(e, Mapping)]
    exp_by_part = {(_opt_str(e.get("part")) or ""): e for e in exp_list}
    seen: set[str] = set()
    ordered_parts: list[str] = []
    for e in exp_list:
        p = _opt_str(e.get("part")) or ""
        if p not in seen:
            seen.add(p)
            ordered_parts.append(p)
    for p in cov_by_part:
        if p not in seen:
            seen.add(p)
            ordered_parts.append(p)
    if ordered_parts:
        db.execute("DELETE FROM coverage_part")
    for p in ordered_parts:
        cov, exp = cov_by_part.get(p), exp_by_part.get(p)
        snap = cov.get("snapshot") if isinstance(cov, Mapping) and isinstance(cov.get("snapshot"), Mapping) else {}
        states = cov.get("states") if isinstance(cov, Mapping) and isinstance(cov.get("states"), Mapping) else {}
        counts = cov.get("counts") if isinstance(cov, Mapping) and isinstance(cov.get("counts"), Mapping) else {}
        files = exp.get("files") if isinstance(exp, Mapping) else None
        mod_paths = [
            (f.get("module"), f.get("path"))
            for f in (files if isinstance(files, list) else ())
            if isinstance(f, Mapping) and isinstance(f.get("module"), str) and isinstance(f.get("path"), str)
        ]
        f_idx = len({path for _, path in mod_paths}) if isinstance(files, list) else None

        def _cnt(sec: str, mkey: str) -> tuple[int | None, int | None]:
            if not isinstance(exp, Mapping) or not isinstance(arr := exp.get(sec), list):
                return None, None
            if not mkey or not isinstance(files, list):
                return len(arr), None
            mods = {r.get(mkey) for r in arr if isinstance(r, Mapping) and isinstance(r.get(mkey), str)}
            return len(arr), len({path for m, path in mod_paths if m in mods})

        syms, f_syms = _cnt("symbols", "module")
        calls, f_calls = _cnt("calls", "source_module")
        imps, _ = _cnt("imports", "")
        inputs_arr = cov.get("inputs") if isinstance(cov, Mapping) else None
        inputs_cnt = (
            len(inputs_arr)
            if isinstance(inputs_arr, list)
            else (counts.get("inputs") if type(counts.get("inputs")) is int else (counts.get("files") if type(counts.get("files")) is int else None))
        )
        db.execute(
            "INSERT OR REPLACE INTO coverage_part VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
            (
                p,
                (_opt_str(exp.get("language")) if isinstance(exp, Mapping) else None)
                or (_opt_str(cov.get("language")) if isinstance(cov, Mapping) else None),
                _opt_str(snap.get("git_head")),
                None if snap.get("dirty") is None else int(bool(snap.get("dirty"))),
                _opt_str(cov.get("source_digest")) if isinstance(cov, Mapping) else None,
                _opt_str(states.get("source")),
                _opt_str(states.get("windows")),
                _opt_str(states.get("source_calls")),
                f_idx,
                f_syms,
                f_calls,
                syms,
                calls,
                imps,
                compact_json(ep) if isinstance(exp, Mapping) and (ep := exp.get("entry_points")) is not None else None,
                compact_json(sf) if isinstance(cov, Mapping) and (sf := cov.get("selected_files")) is not None else None,
                compact_json(sl) if isinstance(cov, Mapping) and (sl := cov.get("source_call_limitations")) is not None else None,
                inputs_cnt,
                compact_json(gi) if isinstance(cov, Mapping) and (gi := cov.get("gap_ids")) is not None else None,
            ),
        )
    if isinstance(cgaps := doc.get("collection_gaps"), list):
        db.execute("DELETE FROM collection_gap")
        for seq, g in enumerate(cgaps):
            if isinstance(g, Mapping):
                db.execute(
                    "INSERT INTO collection_gap VALUES (?,?,?,?,?,?,?)",
                    (
                        seq,
                        _opt_str(g.get("id")),
                        _opt_str(g.get("part")),
                        str(g.get("kind") or ""),
                        str(g.get("reason") or ""),
                        compact_json(list(g.get("evidence") or ())),
                        compact_json(g),
                    ),
                )
    if isinstance(topo := doc.get("topology"), Mapping):
        if isinstance(layers := topo.get("layers"), list):
            db.execute("DELETE FROM declared_layers")
            for seq, lyr in enumerate(layers):
                if isinstance(lyr, Mapping):
                    db.execute(
                        "INSERT INTO declared_layers VALUES (?,?,?,?)",
                        (seq, _opt_str(lyr.get("part")), compact_json(list(lyr.get("order") or lyr.get("layers") or ())), compact_json(lyr)),
                    )
        if isinstance(th := topo.get("target_holds"), Mapping) and isinstance(items := th.get("items"), list):
            db.execute("DELETE FROM topology_target_hold")
            for seq, item in enumerate(items):
                if isinstance(item, Mapping):
                    ev = list(item.get("evidence") or ())
                    db.execute(
                        "INSERT INTO topology_target_hold VALUES (?,?,?,?,?,?,?)",
                        (
                            seq,
                            str(item.get("fact_id") or ""),
                            str(item.get("source") or ""),
                            _opt_str(item.get("part")),
                            item.get("evidence_total") if type(item.get("evidence_total")) is int else len(ev),
                            int(bool(item.get("evidence_truncated"))),
                            compact_json(ev),
                        ),
                    )
