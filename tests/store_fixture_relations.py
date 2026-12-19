# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Test-only format-26 relation, origin-site, and system_map_edge projection."""

from __future__ import annotations

import hashlib
import json
from collections.abc import Mapping
from typing import Any

from store_fixture_ddl import (
    STRIPPED_BODY_FIELDS,
    LocationIndex,
    Row,
    compact_json,
    extract_site_coords,
    metric_hint,
    record_key,
)
from store_fixture_elements import GraphState, resolve_module_endpoint

_RELATION_EXTRA_STRIP = frozenset(
    {
        "source_name",
        "target_name",
        "source_display_name",
        "target_display_name",
        "source_owner",
        "target_owner",
        "evidence",
        "evidence_ids",
        "source_definition_id",
    }
)
_QUALIFIES_PART = frozenset({"module_import", "component_import", "import_site", "call"})
_KNOWN_RES = frozenset({"external", "builtin", "unresolved", "unknown", "local"})


def _opt_str(val: object) -> str | None:
    return val if isinstance(val, str) else None


def _fact_locations(record: Mapping[str, Any], locations: Mapping[str, Any]) -> list[Row]:
    out: list[Row] = []
    for ev_id in record.get("evidence_ids") or ():
        if isinstance(ev_id, str) and isinstance(loc := locations.get(ev_id), Mapping):
            item = dict(loc)
            item["evidence_id"] = ev_id
            out.append(item)
    return out


def _build_call_and_connector_rows(
    topology: Mapping[str, Any], ctx: GraphState, locations: Mapping[str, Any]
) -> list[Row]:
    rows: list[Row] = []
    for part_obj in topology.get("explorer") or ():
        if not isinstance(part_obj, Mapping):
            continue
        scope = _opt_str(part_obj.get("part"))
        for data in part_obj.get("calls") or ():
            if not isinstance(data, Mapping):
                continue
            src_def = _opt_str(data.get("source_definition_id"))
            origin = (
                record_key("definition", src_def, scope)
                if src_def
                else resolve_module_endpoint(
                    str(data.get("source_module") or ""),
                    scope,
                    data.get("source_file"),
                    ctx.module_fact_ids,
                )
            )
            tgt_def = _opt_str(data.get("target_definition_id"))
            target = record_key("definition", tgt_def, scope) if tgt_def else None
            status = str(data.get("status") or "")
            res = "unresolved" if target is None and status == "resolved" else status
            row = dict(data)
            row.update(
                fact_id=data.get("id"),
                part=scope,
                source=origin,
                target=target,
                kind="call",
                candidates=list(data.get("targets") or ()),
                resolution=res,
                evidence=_fact_locations(data, locations),
            )
            rows.append(row)
    for conn in topology.get("connectors") or ():
        if not isinstance(conn, Mapping):
            continue
        scope_s = str(conn.get("source_part") or "")
        sdef = _opt_str(conn.get("source_definition_id"))
        src = record_key("definition", sdef, scope_s) if sdef else None
        tgt: str | None = None
        sites: list[tuple[str, str, str | None]] = [
            (scope_s, "call_evidence", _opt_str(conn.get("call_evidence"))),
            (scope_s, "import_evidence", _opt_str(conn.get("import_evidence"))),
        ]
        entry = conn.get("target")
        if isinstance(entry, Mapping) and conn.get("state") == "measured":
            tpart = str(entry.get("part") or "")
            tdef = _opt_str(entry.get("definition_id"))
            tgt = record_key("definition", tdef, tpart) if tdef else None
            sites.append((tpart, "definition_evidence", _opt_str(entry.get("definition_evidence"))))
            if conn.get("kind") == "http":
                sites.append((tpart, "route_evidence", _opt_str(entry.get("route_evidence"))))
                for reg in entry.get("registration_evidence") or ():
                    if isinstance(reg, str):
                        sites.append((tpart, "registration_evidence", reg))
        ev_list: list[Row] = []
        for p, role, rec in sites:
            if rec and isinstance(place := locations.get(rec), Mapping):
                lval = place.get("line")
                if type(lval) is int and lval > 0:
                    ev_list.append({**place, "part": p, "role": role, "evidence_id": rec})
        linked = src is not None and tgt is not None and len(ev_list) == len(sites)
        kstr = str(conn.get("kind") or "")
        cev = str(conn.get("call_evidence") or "")
        rows.append(
            {
                "id": f'["connector", "{kstr}", "{cev}"]',
                "part": scope_s,
                "connector": dict(conn),
                "source": src,
                "target": tgt if linked else None,
                "resolution": "resolved" if linked else "unresolved",
                "evidence": ev_list,
            }
        )
    return rows


def _resolve_origin_sites(
    row: Mapping[str, Any],
    refs: list[dict[str, Any]],
    locations: Mapping[str, Any],
    parts: set[str] | None,
    index: LocationIndex,
) -> tuple[list[dict[str, Any]], bool]:
    if "origin_facts" not in row and "origin_facts_complete" not in row:
        return refs, False
    complete = row.get("origin_facts_complete") is True
    incomplete = not isinstance(row.get("origin_facts_complete"), bool)
    raw_origins = row.get("origin_facts")
    origin_rows = raw_origins if isinstance(raw_origins, list) else []
    if not isinstance(raw_origins, list):
        incomplete = True
    fact_counts: dict[str, int] = {}
    ev_parts: dict[str, set[str | None]] = {}
    for obj in origin_rows:
        if not isinstance(obj, Mapping):
            continue
        fid = obj.get("id")
        if isinstance(fid, str) and fid.strip():
            fact_counts[fid] = fact_counts.get(fid, 0) + 1
        pval = obj.get("part")
        if pval is None or isinstance(pval, str):
            for ev in obj.get("evidence_ids") or ():
                if isinstance(ev, str) and ev.strip():
                    ev_parts.setdefault(ev, set()).add(pval)
    uncertain: set[str] = set()
    for obj in origin_rows:
        if isinstance(obj, Mapping):
            fid = obj.get("id")
            if not (isinstance(fid, str) and fact_counts.get(fid) == 1):
                for ev in obj.get("evidence_ids") or ():
                    if isinstance(ev, str):
                        uncertain.add(ev)
    row_part = _opt_str(row.get("part"))
    origins: dict[tuple[str | None, str], dict[str, Any]] = {}
    for item in origin_rows:
        if not isinstance(item, Mapping):
            incomplete = True
            continue
        fid = item.get("id")
        pval = item.get("part")
        ev_ids = item.get("evidence_ids")
        in_scope = (parts is None and pval is None) or (
            parts is not None and isinstance(pval, str) and pval in parts
        )
        if (
            not isinstance(fid, str)
            or not fid.strip()
            or fact_counts.get(fid) != 1
            or (pval is not None and not isinstance(pval, str))
            or not in_scope
            or (row_part is not None and pval != row_part)
            or not isinstance(ev_ids, list)
            or not ev_ids
        ):
            incomplete = True
            continue
        for ev in ev_ids:
            if (
                not isinstance(ev, str)
                or not ev.strip()
                or ev in uncertain
                or len(ev_parts.get(ev, ())) != 1
                or (coords := extract_site_coords(locations.get(ev))) is None
            ):
                incomplete = True
                continue
            lid, rid = index.register_location(*coords)
            origins[(pval, ev)] = {
                "loc_id": lid,
                "ref_id": rid,
                "path": coords[0],
                "line": coords[1],
                "role": None,
                "part": pval,
                "evidence_id": ev,
            }
    found = {(s["evidence_id"], s["ref_id"]) for s in origins.values()}
    kept = [
        r
        for r in refs
        if (
            r["evidence_id"] is None
            or (r["evidence_id"] not in uncertain and len(ev_parts.get(r["evidence_id"], ())) <= 1)
        )
        and (r["evidence_id"], r["ref_id"]) not in found
    ]
    kept.extend(origins.values())
    kept.sort(key=lambda s: (s["path"], s["line"], s["part"] or ""))
    return kept, (incomplete or not complete)


def _resolve_endpoints(
    domain: str | None,
    rel_kind: str,
    res: str | None,
    raw_src: str | None,
    raw_tgt: str | None,
    part: str | None,
    src_file: object,
    tgt_file: object,
    mod_fids: Mapping[str, str | None],
) -> tuple[str | None, str | None]:
    if domain is None:
        return raw_src, raw_tgt
    src = (
        resolve_module_endpoint(raw_src, part, src_file, mod_fids)
        if domain == "module" and raw_src is not None
        else (record_key(domain, raw_src) if raw_src is not None else None)
    )
    if res in ("external", "builtin", "unresolved"):
        tgt = record_key("open_module", raw_tgt) if raw_tgt else None
    elif rel_kind in ("import_site", "inferred_receiver") and res == "unknown":
        tgt = None
    elif domain == "module":
        tgt = (
            resolve_module_endpoint(raw_tgt, part, tgt_file, mod_fids)
            if raw_tgt is not None
            else None
        )
    else:
        tgt = record_key(domain, raw_tgt) if raw_tgt else None
    return src, tgt


def build_relations(
    topology: Mapping[str, Any], ctx: GraphState, index: LocationIndex
) -> None:
    locations = topology.get("locations") if isinstance(topology.get("locations"), Mapping) else {}
    raw_pids = topology.get("system_part_ids")
    if isinstance(raw_pids, list):
        part_ids: set[str] | None = {p for p in raw_pids if isinstance(p, str)}
    else:
        sp = [p for p in (topology.get("system_parts") or ()) if isinstance(p, Mapping)]
        part_ids = {str(p["id"]) for p in sp if isinstance(p.get("id"), str)} if sp else None

    source_calls: list[Row] = []
    import_sites: list[Row] = []
    for part_obj in topology.get("explorer") or ():
        if not isinstance(part_obj, Mapping):
            continue
        scope = part_obj.get("part")
        for sc in part_obj.get("source_call_candidates") or ():
            if not isinstance(sc, Mapping):
                continue
            site, decl = str(sc.get("call_evidence") or ""), str(sc.get("declaration_evidence") or "")
            sc_id = f'["source_call", {json.dumps(scope)}, {json.dumps(site)}, {json.dumps(decl)}]'
            ev = [
                {**(locations.get(k) if isinstance(locations.get(k), Mapping) else {}), "role": role}
                for k, role in ((site, "call_site"), (decl, "declaration"))
            ]
            source_calls.append(
                {
                    **sc,
                    "id": sc_id,
                    "part": scope,
                    "source": sc.get("source_module"),
                    "target": sc.get("target_module"),
                    "declaration": sc.get("target"),
                    "resolution": "candidate",
                    "evidence": ev,
                }
            )
        for imp in part_obj.get("imports") or ():
            if isinstance(imp, Mapping):
                import_sites.append(
                    {
                        **imp,
                        "fact_id": imp.get("id"),
                        "part": scope,
                        "source": imp.get("source_module"),
                        "target": imp.get("target_module"),
                        "evidence": _fact_locations(imp, locations),
                    }
                )

    sections: list[tuple[str, str, str | None, list[Mapping[str, Any]]]] = [
        ("call", "call", None, _build_call_and_connector_rows(topology, ctx, locations)),
        ("source_call", "source_call", "module", source_calls),
        ("import_site", "import_site", "module", import_sites),
        ("interface", "interface", "part", [r for r in (topology.get("interfaces") or ()) if isinstance(r, Mapping)]),
        ("module_import", "import", "module", [r for r in (topology.get("edges") or ()) if isinstance(r, Mapping)]),
        ("component_import", "import", "component", [r for r in (topology.get("component_edges") or ()) if isinstance(r, Mapping)]),
        ("requires", "requires", "component", [r for r in (topology.get("requires") or ()) if isinstance(r, Mapping)]),
    ]
    declarations: dict[str, int] = {}
    imp_targets: dict[str, set[str]] = {}
    partial_mods: set[str] = set()
    complete_parts = {
        _opt_str(c.get("part"))
        for c in (topology.get("coverage") or ())
        if isinstance(c, Mapping)
        and isinstance(st := c.get("states"), Mapping)
        and st.get("source") == "complete"
    }

    for section, base_kind, domain, rows in sections:
        for row in rows:
            rel_kind = (
                "inferred_receiver"
                if base_kind == "import_site" and row.get("inferred_receiver") is True
                else base_kind
            )
            raw_src, raw_tgt = _opt_str(row.get("source")), _opt_str(row.get("target"))
            part = _opt_str(row.get("part"))
            res_chk = (
                r
                if base_kind in ("import", "import_site")
                and (r := _opt_str(row.get("resolution"))) in _KNOWN_RES
                else None
            )
            src, tgt = _resolve_endpoints(
                domain,
                rel_kind,
                res_chk,
                raw_src,
                raw_tgt,
                part,
                row.get("source_file"),
                row.get("target_file"),
                ctx.module_fact_ids,
            )
            if rel_kind == "import_site":
                if src is None:
                    complete_parts.discard(part)
                elif tgt is not None and res_chk in ("local", "builtin", "external"):
                    imp_targets.setdefault(src, set()).add(tgt)
                else:
                    partial_mods.add(src)
            if section == "requires":
                canonical = json.dumps(dict(sorted(row.items())), separators=(",", ":"), ensure_ascii=False)
                digest = hashlib.sha256(canonical.encode()).hexdigest()
                occ = declarations.get(digest, 0)
                declarations[digest] = occ + 1
                ident = compact_json([digest, occ])
            else:
                ident = _opt_str(row.get("id")) or f"[{json.dumps(src)}, {json.dumps(tgt)}]"
            if part is not None and section in _QUALIFIES_PART:
                ident = compact_json([part, ident])
            key = record_key(f"relation:{section}", ident)

            init_refs: list[dict[str, Any]] = []
            for ev in row.get("evidence") or ():
                if (coords := extract_site_coords(ev)) is not None:
                    lid, rid = index.register_location(*coords)
                    init_refs.append(
                        {
                            "loc_id": lid,
                            "ref_id": rid,
                            "path": coords[0],
                            "line": coords[1],
                            "role": _opt_str(ev.get("role")) if isinstance(ev, Mapping) else None,
                            "part": (_opt_str(ev.get("part")) if isinstance(ev, Mapping) else None) or part,
                            "evidence_id": _opt_str(ev.get("evidence_id")) if isinstance(ev, Mapping) else None,
                        }
                    )
            refs, incomplete = _resolve_origin_sites(row, init_refs, locations, part_ids, index)
            for seq, r in enumerate(refs):
                ctx.relation_evidence.append(
                    (key, seq, r["loc_id"], r["role"], r["part"], r["evidence_id"])
                )
            if domain is not None or base_kind != "call":
                sname, tname = raw_src, raw_tgt
            else:
                sname = ctx.elem_meta[src][0] if src and src in ctx.elem_meta else None
                tname = ctx.elem_meta[tgt][0] if tgt and tgt in ctx.elem_meta else None
            stored_res = _opt_str(row.get("resolution")) or "declared"
            edge_id = (
                _opt_str(row.get("id"))
                if section in ("module_import", "component_import") and _opt_str(row.get("id"))
                else _opt_str(row.get("edge_id"))
            )
            body = dict(row)
            if section == "requires" and "effective_uses" in body:
                eff = body.pop("effective_uses")
                body["uses"] = [
                    {
                        "type": str(u.get("type_name") or ""),
                        "members": list(u.get("members") or ()),
                        **({"projection": True} if u.get("projection") is True else {}),
                    }
                    for u in (eff if isinstance(eff, list) else ())
                    if isinstance(u, Mapping)
                ]
            body.setdefault("resolution", "declared")
            if edge_id is not None:
                body["edge_id"] = edge_id
            if incomplete:
                body["origin_evidence_incomplete"] = True
            for k in (*STRIPPED_BODY_FIELDS, *_RELATION_EXTRA_STRIP):
                body.pop(k, None)
            first_path = refs[0]["path"] if refs else None
            sf = row.get("source_file")
            smod = _opt_str(row.get("source_module"))
            if (
                rel_kind in ("call", "import_site", "inferred_receiver")
                and first_path
                and smod
                and isinstance(sf, Mapping)
                and sf.get("kind") == "observed"
                and isinstance(sfid := sf.get("id"), str)
                and sfid.startswith("FILE-")
            ):
                mkey = record_key("module", smod, part)
                if (mkey, first_path) in ctx.elem_idx_by_id_path and ctx.module_fact_ids.get(mkey) == sfid:
                    body.pop("source_file", None)
            body = {k: v for k, v in body.items() if v is not None or k == "binding_import_id"}
            count_val = row.get("count")
            ctx.relations.append(
                (
                    key,
                    src or "",
                    tgt,
                    rel_kind,
                    part,
                    stored_res,
                    _opt_str(row.get("fact_id")),
                    edge_id,
                    refs[0]["loc_id"] if refs else None,
                    count_val if type(count_val) is int else 1,
                    len(refs),
                    int(incomplete),
                    sname,
                    tname,
                    compact_json(body),
                )
            )

    for inv in topology.get("explorer") or ():
        if not isinstance(inv, Mapping) or inv.get("imports") is None:
            continue
        scope = _opt_str(inv.get("part"))
        for fobj in inv.get("files") or ():
            if not isinstance(fobj, Mapping):
                continue
            mkey = record_key("module", str(fobj.get("module") or ""), scope)
            idx = ctx.elem_idx_by_id_path.get((mkey, str(fobj.get("path") or "")))
            if idx is None:
                continue
            ebody = json.loads(ctx.elements[idx][13])
            ebody["import_targets"] = metric_hint(
                len(imp_targets.get(mkey, ())),
                15,
                None,
                30,
                scope not in complete_parts or mkey in partial_mods,
            )
            row_list = list(ctx.elements[idx])
            row_list[13] = compact_json(ebody)
            ctx.elements[idx] = tuple(row_list)
