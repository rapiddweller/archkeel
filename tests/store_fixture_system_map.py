# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Test-only format-26 system_map_edge computation and call/attribute unit helpers."""

from __future__ import annotations

import json
import sqlite3
from collections import deque
from collections.abc import Iterator, Mapping
from typing import Any

from archkeel.delivery.words import readable
from store_fixture_ddl import Row, compact_json, extract_site_coords, record_key


def _opt_str(val: object) -> str | None:
    return val if isinstance(val, str) else None


def call_records(
    _db: sqlite3.Connection, part_obj: Mapping[str, Any], locations: Mapping[str, Any]
) -> list[Row]:
    """Expand one explorer part's `calls` array matching `relation_records.rs`."""
    scope = _opt_str(part_obj.get("part"))
    rows: list[Row] = []
    for data in part_obj.get("calls") or ():
        if not isinstance(data, Mapping):
            continue
        src_def = _opt_str(data.get("source_definition_id"))
        origin = record_key("definition", src_def, scope) if src_def else None
        tgt_def = _opt_str(data.get("target_definition_id"))
        target = record_key("definition", tgt_def, scope) if tgt_def else None
        status = str(data.get("status") or "")
        resolution = "unresolved" if target is None and status == "resolved" else status
        ev = [
            dict(loc)
            for ev_id in (data.get("evidence_ids") or ())
            if isinstance(ev_id, str) and isinstance(loc := locations.get(ev_id), Mapping)
        ]
        row = dict(data)
        row.update(
            fact_id=data.get("id"),
            part=scope,
            source=origin,
            target=target,
            kind="call",
            candidates=list(data.get("targets") or ()),
            resolution=resolution,
            evidence=ev,
        )
        rows.append(row)
    return rows


def _field_sources(
    body: Mapping[str, Any],
    files: list[Mapping[str, Any]],
    locations: Mapping[str, Any],
    counts: Mapping[str, int],
    ref: Any,
) -> Row:
    """Validate single-owner attribute evidence before linking source coordinates."""
    owner = body.get("module_file")
    if not isinstance(owner, Mapping) or owner.get("kind") != "observed":
        return dict(body)
    fid = owner.get("id")
    if not isinstance(fid, str) or not fid.strip():
        return dict(body)
    matches = [f for f in files if f.get("id") == fid]
    if len(matches) != 1 or matches[0].get("module") != body.get("module"):
        return dict(body)
    owner_path = matches[0].get("path")
    if not isinstance(owner_path, str) or not owner_path:
        return dict(body)
    cids = body.get("evidence_ids")
    if not isinstance(cids, list) or len(cids) != 1 or not isinstance(cids[0], str):
        return dict(body)
    csite = locations.get(cids[0])
    if not isinstance(csite, Mapping) or csite.get("path") != owner_path:
        return dict(body)
    attrs = body.get("attributes")
    if not isinstance(attrs, list):
        return dict(body)
    out_attrs: list[Any] = []
    for attr in attrs:
        if not isinstance(attr, Mapping):
            out_attrs.append(attr)
            continue
        acopy = dict(attr)
        afact = _opt_str(acopy.get("definition_id"))
        aids = acopy.get("evidence_ids")
        if (
            afact
            and counts.get(afact) == 1
            and isinstance(aids, list)
            and len(aids) == 1
            and isinstance(aids[0], str)
        ):
            asite = locations.get(aids[0])
            coords = extract_site_coords(asite)
            if coords and coords[0] == owner_path and coords[1] <= (2**31 - 1):
                dsite = dict(asite) if isinstance(asite, Mapping) else {}
                dsite["evidence_id"] = aids[0]
                dsite["reference"] = ref(coords[0], coords[1])
                acopy["declaration_evidence"] = [dsite]
        out_attrs.append(acopy)
    result = dict(body)
    result["attributes"] = out_attrs
    return result


def populate_system_map_edges(db: sqlite3.Connection) -> None:
    """Compute and write `system_map_edge` rows matching `system_map.rs`."""
    elements = db.execute("SELECT id, name, kind, parent, path FROM element").fetchall()
    if not elements:
        return
    has_parts = any(r[3] == "system" and r[2] == "part" for r in elements)
    has_comps = any(r[3] == "system" and r[2] == "component" for r in elements)
    visible = sorted(
        r[0]
        for r in elements
        if r[3] == "system"
        and (
            r[2] in ("part", "component")
            if has_parts
            else (r[2] == "component" if has_comps else r[2] == "module")
        )
    )
    children: dict[str, list[str]] = {}
    mods = [(r[0], r[1], r[4] or "", r[3]) for r in elements if r[2] == "module"]
    for r in elements:
        children.setdefault(r[3], []).append(r[0])
    twins: dict[str, list[str]] = {}
    for sid, sname, spath, _ in mods:
        for tid, tname, tpath, tparent in mods:
            if tparent == "system" and tid != sid and tname == sname and tpath == spath:
                twins.setdefault(sid, []).append(tid)
    seed_ids = set(visible)
    visited: set[tuple[str, str]] = {(v, v) for v in seed_ids}
    queue: deque[tuple[str, str]] = deque((v, v) for v in seed_ids)
    while queue:
        vis, cur = queue.popleft()
        for nxt in (*children.get(cur, ()), *twins.get(cur, ())):
            if nxt not in seed_ids and (vis, nxt) not in visited:
                visited.add((vis, nxt))
                queue.append((vis, nxt))
    owners: dict[str, set[str]] = {}
    for vis, eid in visited:
        owners.setdefault(eid, set()).add(vis)
    if any(r[0] == "system" for r in elements):
        owners.setdefault("system", set()).add("system")
    elem_kinds = {r[0]: r[2] for r in elements}

    groups: dict[tuple[str, str | None, str, str], list[tuple[Any, ...]]] = {}
    for rel in db.execute(
        "SELECT id, source, target, kind, coalesce(resolution,'declared'), count, "
        "source_name, target_name FROM relation"
    ):
        rid, rsrc, rtgt, rkind, rres, rcnt, rsname, rtname = rel
        s_own, t_own = owners.get(rsrc), (owners.get(rtgt) if rtgt else None)
        if s_own is None and t_own is None:
            continue
        if rkind == "import_site" and rres != "local":
            continue
        prio = int(rkind == "import" and elem_kinds.get(rsrc) == "component")
        s_list = sorted(s_own) if s_own else [rsrc]
        t_list: list[str | None] = [None] if rtgt is None else (sorted(t_own) if t_own else [rtgt])
        for es in s_list:
            for et in t_list:
                groups.setdefault((es, et, rkind, rres), []).append(
                    (rid, rcnt, rsname, rtname, es != rsrc or et != rtgt, prio, rkind)
                )

    pairs: list[tuple[str, tuple[Any, ...]]] = []
    for (src, tgt, kind, res), items in sorted(
        groups.items(), key=lambda x: (x[0][0], x[0][1] or "", x[0][2], x[0][3])
    ):
        p0 = [i for i in items if i[5] == 0]
        p1 = [i for i in items if i[5] == 1]
        ev = min(p0 or p1, key=lambda i: i[0])
        agg = len(items) > 1 or any(i[4] or i[6] in ("source_call", "import_site") for i in items)
        cnt = sum(i[1] for i in (p0 if p0 else p1))
        origin = (
            "declared"
            if kind in ("requires", "interface")
            else (
                "observed_static"
                if kind in ("call", "source_call", "import", "import_site", "inferred_receiver")
                else "unknown"
            )
        )
        agg_id = (
            compact_json(["system", "components", "", src, tgt, kind, res, False]) if agg else ""
        )
        sname = None if agg else (readable(ev[2]) if ev[2] is not None else None)
        tname = readable(ev[3]) if ev[3] is not None else None
        sort_key = ev[0] if agg else items[0][0]
        pairs.append(
            (sort_key, (src, tgt, kind, res, cnt, int(agg), ev[0], agg_id, origin, sname, tname))
        )
    pairs.sort(key=lambda p: p[0])
    db.execute("DELETE FROM system_map_edge")
    db.executemany(
        "INSERT INTO system_map_edge VALUES (?,?,?,?,?,?,?,?,?,?,?,?)",
        [(seq, *row) for seq, (_, row) in enumerate(pairs)],
    )


def system_map_edges(db: sqlite3.Connection) -> Iterator[str]:
    """Yield canonical system map edges as JSON strings matching legacy `system_map_edges`."""
    populate_system_map_edges(db)
    from archkeel.explorer.snapshot.store import read_system_map

    for edge in read_system_map(db) or ():
        yield json.dumps(edge)
