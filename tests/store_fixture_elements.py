# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Test-only format-26 element, symbol, relation, and system_map_edge projection."""

from __future__ import annotations

from collections.abc import Mapping
from dataclasses import dataclass, field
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
_ELEMENT_STRIP = frozenset({*STRIPPED_BODY_FIELDS, "name", "parent", "qualified_name", "evidence_ids"})
_KNOWN_RES = frozenset({"external", "builtin", "unresolved", "unknown", "local"})
_QUALIFIES_PART = frozenset({"module_import", "component_import", "import_site", "call"})


@dataclass
class GraphState:
    elements: list[tuple[Any, ...]] = field(default_factory=list)
    elem_meta: dict[str, tuple[str, str]] = field(default_factory=dict)
    elem_idx_by_id_path: dict[tuple[str, str], int] = field(default_factory=dict)
    module_fact_ids: dict[str, str | None] = field(default_factory=dict)
    relations: list[tuple[Any, ...]] = field(default_factory=list)
    relation_evidence: list[tuple[Any, ...]] = field(default_factory=list)


def _opt_str(val: object) -> str | None:
    return val if isinstance(val, str) else None


def resolve_module_endpoint(
    name: str,
    part: str | None,
    file_val: object,
    module_fact_ids: Mapping[str, str | None],
) -> str | None:
    if not name:
        return None
    key = record_key("module", name, part)
    if file_val is None:
        return key
    if not isinstance(file_val, Mapping) or file_val.get("kind") != "observed":
        return None
    fid = _opt_str(file_val.get("id"))
    expected = module_fact_ids.get(key)
    return key if expected is not None and expected == fid else None


def push_element(
    ctx: GraphState,
    el_id: str,
    name: str,
    kind: str,
    parent: str,
    source_loc_id: int | None,
    raw_body: Mapping[str, Any],
) -> None:
    body = dict(raw_body)
    part = _opt_str(body.get("part"))
    language = _opt_str(body.get("language"))
    path = _opt_str(body.get("path"))
    fact_id = _opt_str(body.get("fact_id"))
    bel = body.get("body_end_line")
    body_end_line = bel if type(bel) is int else None
    is_test = int(bool(body.get("is_test", False)))
    layer = _opt_str(body.get("layer"))
    ownership = _opt_str(body.get("ownership"))
    trimmed = {k: v for k, v in body.items() if k not in _ELEMENT_STRIP and v is not None}
    idx = len(ctx.elements)
    ctx.elem_meta[el_id] = (name, parent)
    if path is not None:
        ctx.elem_idx_by_id_path[(el_id, path)] = idx
    ctx.elements.append(
        (
            el_id,
            name,
            kind,
            parent,
            part,
            language,
            path,
            fact_id,
            source_loc_id,
            body_end_line,
            is_test,
            layer,
            ownership,
            compact_json(trimmed),
        )
    )


def _line_counts(topology: Mapping[str, Any]) -> dict[str, int]:
    counts: dict[str, int] = {}
    unavailable: set[str] = set()

    def observe(path: str, val: object) -> None:
        if type(val) is int and val >= 0:
            prev = counts.setdefault(path, val)
            if prev != val:
                unavailable.add(path)
        else:
            unavailable.add(path)

    for part in topology.get("explorer") or ():
        if isinstance(part, Mapping):
            for fobj in part.get("files") or ():
                if isinstance(fobj, Mapping) and isinstance(p := fobj.get("path"), str):
                    if "physical_lines" in fobj:
                        observe(p, fobj["physical_lines"])
    fsizes = topology.get("file_sizes")
    if isinstance(fsizes, Mapping):
        for sel in fsizes.values():
            if not isinstance(sel, Mapping):
                continue
            for unr in sel.get("unreadable") or ():
                if isinstance(unr, str):
                    unavailable.add(unr)
            lines = sel.get("lines")
            if isinstance(lines, Mapping):
                for p, val in lines.items():
                    if isinstance(p, str):
                        observe(p, val)
    for p in unavailable:
        counts.pop(p, None)
    return counts


def _measure_map(topology: Mapping[str, Any]) -> dict[tuple[str, str], Mapping[str, Any]]:
    out: dict[tuple[str, str], Mapping[str, Any]] = {}
    for part in topology.get("explorer") or ():
        if not isinstance(part, Mapping):
            continue
        scope = _opt_str(part.get("part"))
        for row in part.get("measures") or ():
            if isinstance(row, Mapping):
                key = record_key("module", str(row.get("module") or ""), scope)
                out[(key, str(row.get("file") or ""))] = row
    return out


def _file_fields(
    key: str,
    path: str,
    measures: Mapping[tuple[str, str], Mapping[str, Any]],
    lines: Mapping[str, int],
    index: LocationIndex,
) -> tuple[Row, int | None]:
    loc_id, ref_id = index.register_location(path, 1)
    fields: Row = {"source": ref_id}
    if (m := measures.get((key, path))) is not None:
        for name in ("calls_total", "typing_positions", "untyped_private_accesses"):
            val = m.get(name)
            if type(val) is not int or val < 0:
                raise ValueError(f"invalid {name} for {path}")
            fields[name] = val
    if path in lines:
        fields["physical_lines"] = metric_hint(lines[path], 301, 501, 1001, False)
    return fields, loc_id


def _declared_interface_metrics(topology: Mapping[str, Any]) -> dict[str, Row]:
    docs = topology.get("documents")
    if not isinstance(docs, Mapping):
        return {}
    metrics: dict[str, Row] = {}
    for doc in docs.values():
        if isinstance(doc, Mapping) and isinstance(cid := doc.get("id"), str):
            provides = doc.get("provides")
            count = len(provides) if isinstance(provides, list) else 0
            metrics[cid] = metric_hint(count, 5, None, 10, False)
    return metrics


def build_elements_and_symbols(
    topology: Mapping[str, Any], index: LocationIndex
) -> GraphState:
    ctx = GraphState()
    parts = [p for p in (topology.get("system_parts") or ()) if isinstance(p, Mapping)]
    part_ids = {str(p["id"]) for p in parts if isinstance(p.get("id"), str)}
    modules = [m for m in (topology.get("modules") or ()) if isinstance(m, Mapping)]
    components = [c for c in (topology.get("components") or ()) if isinstance(c, Mapping)]

    parents = {
        str(c["id"]): _opt_str(c.get("parent"))
        for c in components
        if isinstance(c.get("id"), str)
    }
    comp_parts: dict[str, set[str]] = {}
    unknown_parts: set[str] = set()
    comp_langs: dict[str, set[str]] = {}
    unknown_langs: set[str] = set()
    for m in modules:
        owner_init = _opt_str(m.get("component"))
        if not owner_init:
            continue
        if mp := _opt_str(m.get("part")):
            comp_parts.setdefault(owner_init, set()).add(mp)
        else:
            unknown_parts.add(owner_init)
        lang = _opt_str(m.get("language")) or None
        seen: set[str] = set()
        cur: str | None = owner_init
        while cur and cur not in seen:
            seen.add(cur)
            if lang:
                comp_langs.setdefault(cur, set()).add(lang)
            else:
                unknown_langs.add(cur)
            cur = parents.get(cur)

    for part in parts:
        pid = str(part.get("id") or "")
        title = str(part.get("title") or "")
        langs: set[str] = set()
        has_files = False
        any_unk = False
        for m in modules:
            if m.get("part") == pid:
                has_files = True
                if ml := _opt_str(m.get("language")):
                    langs.add(ml)
                else:
                    any_unk = True
        unk = not has_files or any_unk
        lvec = sorted(langs)
        body = dict(part)
        body["languages"] = lvec
        body["language_unknown"] = unk
        body["language"] = lvec[0] if len(lvec) == 1 and not unk else None
        push_element(ctx, record_key("part", pid), title, "part", "system", None, body)

    ifaces = _declared_interface_metrics(topology)
    for comp in components:
        cid = str(comp.get("id") or "")
        cname = str(comp.get("name") or "")
        owners = comp_parts.get(cid)
        cpart = _opt_str(comp.get("part"))
        if "part" not in comp and owners and len(owners) == 1 and cid not in unknown_parts:
            cpart = next(iter(owners))
        pcomp = _opt_str(comp.get("parent"))
        parent_el = record_key("component", pcomp) if pcomp else None
        assigned_part = cpart if cpart in part_ids else None
        parent = (
            parent_el
            if parent_el
            else (record_key("part", assigned_part) if assigned_part else "system")
        )
        lvec = sorted(comp_langs.get(cid, ()))
        lang_unk = cid in unknown_langs or not lvec
        body = dict(comp)
        if cid in ifaces:
            body.setdefault("declared_interfaces", ifaces[cid])
        body["language"] = lvec[0] if len(lvec) == 1 and cid not in unknown_langs else None
        body["languages"] = lvec
        body["language_unknown"] = lang_unk
        if assigned_part:
            body["part"] = assigned_part
        elif cpart:
            body["part"] = cpart
        push_element(ctx, record_key("component", cid), cname, "component", parent, None, body)

    lines = _line_counts(topology)
    measures = _measure_map(topology)
    module_keys: set[str] = set()
    for m in modules:
        mname = str(m.get("name") or "")
        mpart = _opt_str(m.get("part"))
        key = record_key("module", mname, mpart)
        owner = record_key("component", c) if (c := _opt_str(m.get("component"))) else None
        mpath = str(m.get("path") or "")
        fields, loc_id = _file_fields(key, mpath, measures, lines, index)
        body = dict(m)
        body["component"] = owner
        body.update(fields)
        ctx.module_fact_ids[key] = _opt_str(m.get("fact_id"))
        push_element(ctx, key, mname, "module", owner or "system", loc_id, body)
        module_keys.add(key)

    explorer = [e for e in (topology.get("explorer") or ()) if isinstance(e, Mapping)]
    for part_obj in explorer:
        scope = _opt_str(part_obj.get("part"))
        if part_ids and scope not in part_ids:
            raise ValueError("invalid Explorer part")
        observed: set[str] = set()
        for fobj in part_obj.get("files") or ():
            if not isinstance(fobj, Mapping):
                continue
            mname = str(fobj.get("module") or "")
            if scope is not None:
                if mname in observed:
                    raise ValueError(f"repeated module {mname}")
                observed.add(mname)
            key = record_key("module", mname, scope)
            if key in module_keys:
                continue
            fpath = str(fobj.get("path") or "")
            fields, loc_id = _file_fields(key, fpath, measures, lines, index)
            body = dict(fields)
            body["path"] = fpath
            if "language" in part_obj:
                body["language"] = part_obj["language"]
            body["ownership"] = "unknown"
            if scope is not None:
                body["part"] = scope
            if "id" in fobj:
                body["fact_id"] = fobj["id"]
            if "evidence_id" in fobj:
                body["evidence_id"] = fobj["evidence_id"]
            ctx.module_fact_ids[key] = _opt_str(fobj.get("id"))
            push_element(ctx, key, mname, "module", "system", loc_id, body)
            module_keys.add(key)

    _build_symbols(topology, explorer, index, ctx)
    return ctx


def _verified_owner_file(
    body: Mapping[str, Any],
    files: list[Mapping[str, Any]],
    locations: Mapping[str, Any] | None,
) -> str | None:
    owner = body.get("module_file")
    if not isinstance(owner, Mapping) or owner.get("kind") != "observed":
        return None
    fid = owner.get("id")
    if not isinstance(fid, str) or not fid.strip():
        return None
    matches = [f for f in files if f.get("id") == fid]
    if len(matches) != 1 or matches[0].get("module") != body.get("module"):
        return None
    path = matches[0].get("path")
    if not isinstance(path, str) or not path:
        return None
    cids = body.get("evidence_ids")
    if not isinstance(cids, list) or len(cids) != 1 or not isinstance(cids[0], str):
        return None
    if not isinstance(locations, Mapping):
        return None
    csite = locations.get(cids[0])
    return path if isinstance(csite, Mapping) and csite.get("path") == path else None


def _build_symbols(
    topology: Mapping[str, Any],
    explorer: list[Mapping[str, Any]],
    index: LocationIndex,
    ctx: GraphState,
) -> None:
    locations = topology.get("locations") if isinstance(topology.get("locations"), Mapping) else None
    for part_obj in explorer:
        scope = _opt_str(part_obj.get("part"))
        symbols = [s for s in (part_obj.get("symbols") or ()) if isinstance(s, Mapping)]
        files = [f for f in (part_obj.get("files") or ()) if isinstance(f, Mapping)]
        counts: dict[str, int] = {}
        for s in symbols:
            if isinstance(sid := s.get("id"), str):
                counts[sid] = counts.get(sid, 0) + 1
            for attr in s.get("attributes") or ():
                if isinstance(attr, Mapping) and isinstance(aid := attr.get("definition_id"), str):
                    counts[aid] = counts.get(aid, 0) + 1
        for sym in symbols:
            qname = _opt_str(sym.get("qualified_name"))
            mname = _opt_str(sym.get("module"))
            if qname is None or not mname:
                continue
            sym_id = str(sym.get("id") or "")
            key = record_key("definition", sym_id, scope)
            lparent = _opt_str(sym.get("lexical_parent_id"))
            owner = (
                record_key("definition", lparent, scope)
                if lparent
                else resolve_module_endpoint(
                    mname, scope, sym.get("module_file"), ctx.module_fact_ids
                )
            )
            loc_id: int | None = None
            anchor_ref: str | None = None
            decl_ev: list[Row] = []
            for ev in sym.get("evidence_ids") or ():
                if not isinstance(ev, str) or not isinstance(locations, Mapping):
                    continue
                site_val = locations.get(ev)
                coords = extract_site_coords(site_val)
                if coords is None:
                    continue
                lid, rid = index.register_location(*coords)
                if loc_id is None:
                    loc_id, anchor_ref = lid, rid
                dsite = dict(site_val) if isinstance(site_val, Mapping) else {}
                dsite["evidence_id"] = ev
                dsite["reference"] = rid
                decl_ev.append(dsite)

            body = dict(sym)
            body["fact_id"] = sym_id
            body["display_name"] = qname.rsplit(".", 1)[-1]
            owner_path = _verified_owner_file(body, files, locations)
            if owner_path and isinstance(body.get("attributes"), list):
                new_attrs: list[Any] = []
                for attr in body["attributes"]:
                    if not isinstance(attr, Mapping):
                        new_attrs.append(attr)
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
                        and isinstance(locations, Mapping)
                    ):
                        asite = locations.get(aids[0])
                        acoords = extract_site_coords(asite)
                        if acoords and acoords[0] == owner_path and acoords[1] <= (2**31 - 1):
                            _, arid = index.register_location(*acoords)
                            adsite = dict(asite) if isinstance(asite, Mapping) else {}
                            adsite["evidence_id"] = aids[0]
                            adsite["reference"] = arid
                            acopy["declaration_evidence"] = [adsite]
                    new_attrs.append(acopy)
                body["attributes"] = new_attrs
            if anchor_ref is not None:
                body["source"] = anchor_ref
            if "language" in part_obj:
                body["language"] = part_obj["language"]
            if scope is not None:
                body["part"] = scope
            if len(decl_ev) > 1:
                body["declaration_evidence"] = decl_ev
            push_element(
                ctx,
                key,
                qname,
                str(sym.get("kind") or ""),
                owner or "system",
                loc_id,
                body,
            )
