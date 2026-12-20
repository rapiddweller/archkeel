# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Select observed access sites and resolve their snapshot ownership."""

from __future__ import annotations

import json
import sqlite3
from collections import Counter
from collections.abc import Mapping
from itertools import chain
from typing import Literal, NamedTuple, TypedDict, TypeVar

from ..records.definitions import definition_evidence
from ..records.locations import Direction, Row, indexed_location_reference, relation_evidence_items
from ..records.ownership import element_owners, owned_elements
from ..records.rows import record_key, site_locations
from ..verification.finding import dict_list, str_list


class _InterfaceEvidence(TypedDict):
    provider: str
    interface: str
    operation: str
    binding: str | None
    definition_id: str | None
    definition_evidence: Literal["observed", "unknown"]
    source_reference: str | None
    source_evidence: Literal["reference_published", "binding_reference", "unknown"]
    covered_sites: int
    violation_sites: int


def _interface_evidence(
    db: sqlite3.Connection,
    docs: Mapping[str, Row],
    components: Mapping[str, Row],
    *,
    targets: set[str] | None,
    has_scan: bool,
    operation: str,
    sites: list[Row],
    definition_id: str = "",
) -> list[_InterfaceEvidence]:
    # Count the classified sites before paging. A grant names its operation. A finding
    # can identify one only if its exact binding belongs to a single operation.
    covered: Counter[tuple[str, str]] = Counter()
    violations: Counter[tuple[str, str]] = Counter()
    for site in sites:
        provider = site.get("target_component")
        if not isinstance(provider, str) or provider == site.get("source_component"):
            continue
        granted, binding = site.get("granted_operation"), site.get("binding")
        if site.get("condition") == "covered" and isinstance(granted, str):
            covered[provider, granted] += 1
        elif (
            site.get("condition") == "uncovered"
            and isinstance(binding, str)
            and any(str_list(site.get("finding_ids")))
        ):
            violations[provider, binding] += 1
    target_ids = None if targets is None else {t.removeprefix("component:") for t in targets}
    result: list[_InterfaceEvidence] = []
    for cid in sorted(components):
        component_id = cid.removeprefix("component:")
        if target_ids is not None and component_id not in target_ids:
            continue
        interfaces = dict_list(docs.get(component_id, {}).get("provides"))
        bindings = Counter(
            b
            for iface in interfaces
            for item in dict_list(iface.get("operations"))
            if isinstance(b := item.get("binding"), str) and b
        )
        for iface in interfaces:
            interface = iface.get("id")
            if not isinstance(interface, str) or not interface:
                continue
            for item in dict_list(iface.get("operations")):
                op = item.get("name")
                if not isinstance(op, str) or not op:
                    continue
                if operation and operation != f"{interface}.{op}":
                    continue
                binding = item.get("binding")
                observed, definition, source = (
                    definition_evidence(db, binding, cid)
                    if has_scan and isinstance(binding, str) and binding
                    else (None, None, None)
                )
                # An operation without an observed definition can still bind the selected one.
                if definition_id and definition not in (definition_id, None):
                    continue
                # A reference without snapshot source bytes cannot be opened reliably.
                if (
                    source
                    and not db.execute(
                        "SELECT 1 FROM location l JOIN source_file sf ON sf.file_id=l.file_id "
                        "WHERE l.ref_id=? AND sf.digest IS NOT NULL AND sf.digest != ''",
                        (source,),
                    ).fetchone()
                ):
                    source = None
                result.append(
                    {
                        "provider": component_id,
                        "interface": interface,
                        "operation": op,
                        "binding": binding if isinstance(binding, str) and binding else None,
                        "definition_id": definition,
                        "definition_evidence": "observed" if observed is True else "unknown",
                        "source_reference": source,
                        "source_evidence": (
                            "unknown"
                            if not source
                            else "reference_published"
                            if observed
                            else "binding_reference"
                        ),
                        "covered_sites": covered[component_id, f"{interface}.{op}"],
                        "violation_sites": (
                            violations[component_id, binding]
                            if isinstance(binding, str) and bindings[binding] == 1
                            else 0
                        ),
                    }
                )
    return result


WRITTEN_ACCESS = "written_access"
# `source_call` rows mirror `CallFact` navigation candidates without an independent `fact_id`;
# `call` rows already carry Eval conformance and findings for those sites.
_SITE_KINDS = ("import_site", "inferred_receiver", "call")
_IMPORT_KINDS = {"import_site", "import", "inferred_receiver"}


def _endpoint_clauses(
    c_owned: set[str],
    p_owned: set[str],
    k_owned: set[str],
    direction: Direction | None,
    scope_only: bool,
    allow_null_target: bool = False,
) -> tuple[list[str], list[object]]:
    in_json = "IN (SELECT value FROM json_each(?))"
    null_tgt = " OR (target IS NULL AND kind IN ('call','inferred_receiver'))"
    tgt = f"(target {in_json}{null_tgt})" if allow_null_target else f"target {in_json}"
    clauses, qp = list[str](), list[object]()
    if c_owned and p_owned:
        clauses.extend((f"source {in_json}", tgt))
        qp.extend((json.dumps(sorted(c_owned)), json.dumps(sorted(p_owned))))
    elif c_owned or p_owned or k_owned:
        seed = json.dumps(sorted(c_owned or p_owned or k_owned))
        if c_owned or (k_owned and direction is Direction.OUTBOUND):
            clauses, qp = [f"source {in_json}"], [seed]
        elif p_owned or (k_owned and direction is Direction.INBOUND):
            clauses, qp = [tgt], [seed]
        elif scope_only:
            clauses, qp = [f"source {in_json}", f"target {in_json}"], [seed, seed]
        else:
            clauses, qp = [f"(source {in_json} OR {tgt})"], [seed, seed]
    return clauses, qp


def _site_rows(
    db: sqlite3.Connection,
    c_owned: set[str],
    p_owned: set[str],
    k_owned: set[str],
    direction: Direction | None,
    scope_only: bool,
) -> list[tuple[object, ...]]:
    ep_clauses, ep_qp = _endpoint_clauses(c_owned, p_owned, k_owned, direction, scope_only, True)
    where = " AND ".join([f"kind IN ({','.join('?' * len(_SITE_KINDS))})", *ep_clauses])
    cols = "id,source,target,kind,part,resolution,fact_id,source_name,target_name,body"
    rows = db.execute(
        f"SELECT {cols} FROM relation WHERE {where} ORDER BY id",
        [*_SITE_KINDS, *ep_qp],
    ).fetchall()
    if rows:
        return rows
    imp_ep, imp_qp = _endpoint_clauses(c_owned, p_owned, k_owned, direction, scope_only, False)
    imp_where = " AND ".join(["kind='import'", "source LIKE 'module:%'", *imp_ep])
    return db.execute(
        f"SELECT {cols} FROM relation WHERE {imp_where} ORDER BY id", imp_qp
    ).fetchall()


def _definition_modules(db: sqlite3.Connection, def_ids: set[str]) -> dict[str, str]:
    if not def_ids:
        return {}
    rows = db.execute(
        "WITH RECURSIVE climb(origin,id,parent,kind,name) AS ("
        "SELECT id,id,parent,kind,name FROM element "
        "WHERE id IN (SELECT value FROM json_each(?)) UNION "
        "SELECT climb.origin,element.id,element.parent,element.kind,element.name "
        "FROM climb JOIN element ON element.id=climb.parent WHERE climb.kind!='module'"
        ") SELECT origin,name FROM climb WHERE kind='module'",
        (json.dumps(sorted(def_ids)),),
    ).fetchall()
    return {str(origin): str(name) for origin, name in rows}


def _resolve_target_mod(
    dst: str | None, body: Row, def_mods: Mapping[str, str], mod_names: list[str]
) -> object:
    if isinstance(tmod := body.get("target_module"), str) and tmod:
        return tmod.removeprefix("module:")
    for ep in (dst, body.get("target_owner")):
        if isinstance(ep, str) and ep.startswith(("definition:", "definition@")) and ep in def_mods:
            return def_mods[ep]
    if isinstance(dst, str) and dst.startswith("module:"):
        return dst.removeprefix("module:")
    if isinstance(owner := body.get("target_owner"), str) and not owner.startswith("definition:"):
        return owner.removeprefix("module:")
    if targets := str_list(body.get("targets")):
        t0 = targets[0]
        if hit := next((m for m in mod_names if t0 == m or t0.startswith(m + ".")), None):
            return hit
    return body.get("target_name")


_Key = TypeVar("_Key")


def _record_unique(index: dict[_Key, str | None], key: _Key, value: str | None) -> None:
    """Keep ambiguous identities unresolved even when a later row repeats one value."""
    if index.setdefault(key, value) != value:
        index[key] = None


class ReviewSites(NamedTuple):
    """The access sites and modules selected for review."""

    accesses: list[Row]
    subject_owners: Mapping[tuple[str | None, str], str | None]
    provider_modules: set[str] | None
    rust: frozenset[str] = frozenset()
    source_parts: Mapping[tuple[str, str], str | None] | None = None


def _collect_sites(
    db: sqlite3.Connection,
    comp_names: Mapping[str, str],
    comp_ids_by_name: Mapping[str, list[str]],
    consumer: str,
    provider: str,
    component: str,
    direction: Direction | None,
    scope_only: bool,
    *,
    components: Mapping[str, Row],
) -> ReviewSites:
    mod_rows = db.execute(
        "SELECT id,name,parent,path,part,language FROM element WHERE kind='module'"
    ).fetchall()
    module_paths = {str(mid): path for mid, _, _, path, _, _ in mod_rows}
    module_ids = set(module_paths)
    owners = element_owners(db, module_ids, comp_names)
    groups: dict[tuple[str, str], list[tuple[str, object, object]]] = {}
    for mid, name, parent, path, part, _ in mod_rows:
        if path:
            groups.setdefault((name, path), []).append((str(mid), parent, part))
    aliases: dict[str, str] = {}
    for mid, name, parent, path, part, _ in mod_rows:
        if parent != "system" or not path or not part:
            continue
        group = groups[(name, path)]
        matches = [
            owners[other]
            for other, _, other_part in group
            if other in owners and (other_part == part or other_part is None)
        ]
        twins = [row for row in group if row[2]]
        if len(matches) == 1 and (
            len(twins) == 1
            or any(other_part == part and other in owners for other, _, other_part in group)
        ):
            aliases[str(mid)] = matches[0]
    c_owned, p_owned, k_owned = (
        owned_elements(db, comp_ids_by_name.get(n, []) if n else [])
        for n in (consumer, provider, component)
    )
    for owned, name in ((c_owned, consumer), (p_owned, provider), (k_owned, component)):
        owned.update(owned_elements(db, [key for key, owner in aliases.items() if owner == name]))
    if (consumer and not c_owned) or (provider and not p_owned) or (component and not k_owned):
        return ReviewSites([], {}, None)
    rows = _site_rows(db, c_owned, p_owned, k_owned, direction, scope_only)
    elem_ids = module_ids | {ep for row in rows for ep in row[1:3] if isinstance(ep, str)}
    owners.update(element_owners(db, elem_ids - module_ids, comp_names))
    alias_rows = db.execute(
        "WITH RECURSIVE owned(id,owner) AS ("
        "SELECT key,value FROM json_each(?) UNION "
        "SELECT element.id,owned.owner FROM element JOIN owned ON element.parent=owned.id) "
        "SELECT id,owner FROM owned",
        (json.dumps(aliases),),
    ).fetchall()
    owners.update({str(key): str(owner) for key, owner in alias_rows if key in elem_ids})
    mod_comps: dict[str, str | None] = {}
    subject_owners: dict[tuple[str | None, str], str | None] = {}
    source_parts: dict[tuple[str, str], str | None] = {}
    languages: dict[str, set[str | None]] = {}
    for mid, name, _, path, part, language in mod_rows:
        if owner := owners.get(str(mid)):
            languages.setdefault(owner, set()).add(language)
            if path:
                _record_unique(source_parts, (owner, path), part)
        _record_unique(mod_comps, name, owner)
        for key in (mid, name):
            _record_unique(subject_owners, (part, key), owner)
    for cid, name in comp_names.items():
        component_part = components[cid].get("part")
        part = component_part if isinstance(component_part, str) else None
        for key in (cid, name):
            _record_unique(subject_owners, (part, key), name)
    mod_names = sorted(mod_comps, key=len, reverse=True)
    ev_by_rel = relation_evidence_items(db, [str(row[0]) for row in rows])
    bodies: list[tuple[str, str | None, str | None, str, Row]] = []
    for rid, src, dst, rkind, part, res, fact_id, source_name, target_name, raw in rows:
        body: Row = json.loads(str(raw)) if raw else {}
        body["part"] = part
        if res is not None:
            body.setdefault("resolution", res)
        if fact_id is not None:
            body.setdefault("fact_id", fact_id)
        if source_name is not None:
            body.setdefault("source_name", source_name)
        if target_name is not None:
            body.setdefault("target_name", target_name)
        if ev := ev_by_rel.get(str(rid)):
            body.setdefault("evidence", ev)
        bodies.append(
            (
                str(rid),
                src if isinstance(src, str) else None,
                dst if isinstance(dst, str) else None,
                str(rkind),
                body,
            )
        )
    def_mods = _definition_modules(
        db,
        {
            ep
            for _, _, dst, _, body in bodies
            for ep in (dst, body.get("target_owner"))
            if isinstance(ep, str) and ep.startswith(("definition:", "definition@"))
        },
    )
    sites: list[Row] = []
    for rid, src, dst, rkind, body in bodies:
        src_mod = body.get("source_module") or body.get("source_name")
        dst_mod = _resolve_target_mod(dst, body, def_mods, mod_names)
        src_comp = owners.get(src) if src else None
        dst_comp = (
            owners.get(dst)
            if dst
            else (mod_comps.get(dst_mod) if isinstance(dst_mod, str) else None)
        )
        if (consumer and src_comp != consumer) or (provider and dst_comp != provider):
            continue
        if (direction is Direction.INBOUND and component and dst_comp != component) or (
            direction is Direction.OUTBOUND and component and src_comp != component
        ):
            continue
        if scope_only and component and (src_comp != component or dst_comp != component):
            continue
        targets = str_list(body.get("targets"))
        tname = body.get("target_name") or (targets[0] if targets else None)
        symbol = body.get("symbol")
        if not symbol and isinstance(tname, str):
            if isinstance(dst_mod, str) and dst_mod and tname.startswith(dst_mod + "."):
                symbol = tname[len(dst_mod) + 1 :]
            elif "." in tname:
                symbol = tname.rsplit(".", 1)[-1]
        symbol = symbol or body.get("expression")
        binding = (
            f"{dst_mod}:{symbol}"
            if isinstance(dst_mod, str) and dst_mod and isinstance(symbol, str) and symbol
            else body.get("target_name") or dst_mod or body.get("expression") or ""
        )
        ev_ids = str_list(body.get("evidence_ids")) or [
            str(loc["evidence_id"])
            for loc in dict_list(body.get("evidence"))
            if isinstance(loc.get("evidence_id"), str)
        ]
        sites.append(
            dict(
                relation_id=str(rid),
                part=body["part"],
                fact_id=body.get("fact_id"),
                kind=str(rkind),
                source_component=src_comp,
                target_component=dst_comp,
                source_module=src_mod,
                target_module=dst_mod,
                target_path=module_paths.get(dst) if dst is not None else None,
                symbol=symbol,
                binding=binding,
                origin=body.get("provenance") or "observed",
                resolution=body.get("resolution") or "unknown",
                reason=body.get("reason"),
                evidence_id=ev_ids[0] if ev_ids else None,
                evidence_ids=ev_ids,
                locations=site_locations(body.get("evidence")),
            )
        )
    sites.sort(key=_site_sort_key)
    # Include files without an incoming edge. Only exact names in the provider scope count.
    observed = (
        {str(name) for mid, name, _, path, _, _ in mod_rows if path and mid in p_owned}
        if provider
        else None
    )
    rust = frozenset(owner for owner, kinds in languages.items() if kinds == {"rust"})
    return ReviewSites(sites, subject_owners, observed, rust, source_parts)


def _site_sort_key(site: Row) -> tuple[str, int, int, str, str]:
    locs = site["locations"]
    f = locs[0] if isinstance(locs, list) and locs and isinstance(locs[0], dict) else {}
    return (
        str(f.get("path") or ""),
        int(f.get("line") or 0),
        int(f.get("column") or 0),
        str(site["binding"]),
        str(site["relation_id"]),
    )


def _written_accesses(
    db: sqlite3.Connection,
    observed: ReviewSites,
    accesses: list[Row],
    findings: list[Row],
) -> tuple[list[Row], list[Row]]:
    """Keep Eval sites without a topology relation, including field references."""
    rules = {
        rule for (rule,) in db.execute("SELECT id FROM rule_verdict WHERE kind='complete_requires'")
    }
    imports: list[Row] = []
    remaining: list[Row] = []
    for site in observed.accesses:
        if site["source_component"] in observed.rust and site["kind"] in _IMPORT_KINDS:
            imports.append(site)
        else:
            remaining.append(site)
    represented = {
        (s["source_component"], s["target_component"], s.get("fact_id")) for s in remaining
    }
    compiler_findings = (f for f in findings if f.get("source_component") in observed.rust)
    sites: dict[tuple[str, str, str], Row] = {}
    for row in chain(accesses, compiler_findings):
        src, dst = row.get("source_component"), row.get("target_component")
        if not isinstance(src, str) or not src or not isinstance(dst, str) or not dst:
            continue
        if row.get("rule") not in rules:
            continue
        ids = str_list(row.get("fact_ids"))
        if isinstance(fid := row.get("fact_id"), str):
            ids = [fid]
        if len(ids) != 1 or not ids[0]:
            continue
        key = src, dst, ids[0]
        if src not in observed.rust and key in represented:
            continue
        if key in sites:
            if sites[key]["binding"] != (row.get("observed_binding") or ""):
                raise ValueError(f"conflicting bindings for written access {key}")
            continue
        locations = site_locations(row.get("locations"))
        evidence = str_list(row.get("evidence"))
        part = row.get("part")
        for place in locations:
            path, line = place["path"], place["line"]
            if isinstance(path, str) and isinstance(line, int):
                place["reference"] = indexed_location_reference(db, path, line)
                if part is None and observed.source_parts and len(evidence) == len(locations) == 1:
                    part = observed.source_parts.get((src, path))
        sites[key] = dict(
            relation_id=record_key(WRITTEN_ACCESS, json.dumps(key, separators=(",", ":"))),
            part=part,
            fact_id=ids[0],
            kind=WRITTEN_ACCESS,
            source_component=src,
            target_component=dst,
            source_module=row.get("source"),
            target_module=None,
            target_path=None,
            symbol=None,
            binding=row.get("observed_binding") or "",
            origin="observed",
            resolution="evaluated",
            evidence_id=evidence[0] if evidence else None,
            evidence_ids=evidence,
            locations=locations,
        )
    return sorted(chain(remaining, sites.values()), key=_site_sort_key), imports
