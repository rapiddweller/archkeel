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
from typing import Literal, NamedTuple, TypedDict

from .explorer_finding import dict_list, str_list
from .explorer_ownership import element_owners, owned_elements
from .explorer_records import (
    module_endpoint,
    record_key,
    site_locations,
)
from .explorer_source import Row, _Direction, indexed_location_reference


class _DefinitionEvidence(NamedTuple):
    observed: bool | None
    definition_id: str | None
    source_reference: str | None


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


def _definition_evidence(
    db: sqlite3.Connection, binding: str, component: str
) -> _DefinitionEvidence:
    module, separator, symbol = binding.partition(":")
    if not separator or not module or not symbol or ":" in symbol or "*" in binding:
        return _DefinitionEvidence(None, None, None)
    rows = db.execute(
        "SELECT id,kind,body FROM element WHERE name=? AND id GLOB 'definition[:@]*' LIMIT 2",
        (f"{module}.{symbol}",),
    ).fetchall()
    if len(rows) != 1:
        return _DefinitionEvidence(False if not rows else None, None, None)
    key, kind, raw = rows[0]
    body = json.loads(raw) if kind in ("function", "method", "binding") else {}
    fact, part, file = body.get("fact_id"), body.get("part"), body.get("module_file")
    if not isinstance(fact, str) or not fact or type(part) not in (str, type(None)) or part == "":
        return _DefinitionEvidence(None, None, None)
    if not isinstance(file, dict) or file.get("kind") != "observed":
        return _DefinitionEvidence(None, None, None)
    if not isinstance(file.get("id"), str) or not file["id"]:
        return _DefinitionEvidence(None, None, None)
    expected = key, module, record_key("definition", fact, part)
    if (body.get("id"), body.get("module"), key) != expected:
        return _DefinitionEvidence(None, None, None)
    owner = module_endpoint(db, module, part, file)
    if not owner or not element_owners(db, {owner}, {component: component}):
        return _DefinitionEvidence(None, None, None)
    reference = body.get("source")
    source = reference if isinstance(reference, str) and reference else None
    # A binding can locate a declaration without establishing a callable definition.
    if kind == "binding":
        return _DefinitionEvidence(None, None, source)
    return _DefinitionEvidence(True, key, source)


def _interface_evidence(
    db: sqlite3.Connection,
    docs: Mapping[str, Row],
    components: Mapping[str, Row],
    *,
    targets: set[str] | None,
    has_scan: bool,
    operation: str,
    sites: list[Row],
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
                    _definition_evidence(db, binding, cid)
                    if has_scan and isinstance(binding, str) and binding
                    else (None, None, None)
                )
                # A reference without snapshot source bytes cannot be opened reliably.
                if (
                    source
                    and not db.execute(
                        "SELECT 1 FROM location WHERE id=? AND digest IS NOT NULL AND digest != ''",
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
_SITE_KINDS = ("import_site", "inferred_receiver", "call", "source_call")
_IMPORT_KINDS = {"import_site", "import", "inferred_receiver"}


def _endpoint_clauses(
    c_owned: set[str],
    p_owned: set[str],
    k_owned: set[str],
    direction: _Direction | None,
    scope_only: bool,
    allow_null_target: bool = False,
) -> tuple[list[str], list[object]]:
    in_json = "IN (SELECT value FROM json_each(?))"
    null_tgt = " OR (target IS NULL AND kind IN ('call','source_call','inferred_receiver'))"
    tgt = f"(target {in_json}{null_tgt})" if allow_null_target else f"target {in_json}"
    clauses, qp = list[str](), list[object]()
    if c_owned and p_owned:
        clauses.extend((f"source {in_json}", tgt))
        qp.extend((json.dumps(sorted(c_owned)), json.dumps(sorted(p_owned))))
    elif c_owned or p_owned or k_owned:
        seed = json.dumps(sorted(c_owned or p_owned or k_owned))
        if c_owned or (k_owned and direction is _Direction.OUTBOUND):
            clauses, qp = [f"source {in_json}"], [seed]
        elif p_owned or (k_owned and direction is _Direction.INBOUND):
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
    direction: _Direction | None,
    scope_only: bool,
) -> list[tuple[str, str | None, str | None, str, str]]:
    ep_clauses, ep_qp = _endpoint_clauses(c_owned, p_owned, k_owned, direction, scope_only, True)
    where = " AND ".join([f"kind IN ({','.join('?' * len(_SITE_KINDS))})", *ep_clauses])
    rows = db.execute(
        f"SELECT id,source,target,kind,body FROM relation WHERE {where} ORDER BY id",
        [*_SITE_KINDS, *ep_qp],
    ).fetchall()
    if rows:
        return rows
    imp_ep, imp_qp = _endpoint_clauses(c_owned, p_owned, k_owned, direction, scope_only, False)
    imp_where = " AND ".join(["kind='import'", "source LIKE 'module:%'", *imp_ep])
    return db.execute(
        f"SELECT id,source,target,kind,body FROM relation WHERE {imp_where} ORDER BY id", imp_qp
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
        if isinstance(ep, str) and ep.startswith("definition:") and ep in def_mods:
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


class ReviewSites(NamedTuple):
    """The access sites and modules selected for review."""

    accesses: list[Row]
    source_modules: set[str]
    provider_modules: set[str] | None
    rust: frozenset[str] = frozenset()


def _collect_sites(
    db: sqlite3.Connection,
    comp_names: Mapping[str, str],
    comp_ids_by_name: Mapping[str, list[str]],
    consumer: str,
    provider: str,
    component: str,
    direction: _Direction | None,
    scope_only: bool,
) -> ReviewSites:
    mod_rows = db.execute(
        "SELECT id,name,parent,json_extract(body,'$.path'),json_extract(body,'$.part'),"
        "json_extract(body,'$.language') "
        "FROM element WHERE kind='module'"
    ).fetchall()
    module_paths = {str(mid): path for mid, _, _, path, _, _ in mod_rows}
    module_ids = set(module_paths)
    module_owners = element_owners(db, module_ids, comp_names)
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
            module_owners[other]
            for other, _, other_part in group
            if other in module_owners and (other_part == part or other_part is None)
        ]
        twins = [row for row in group if row[2]]
        if len(matches) == 1 and (
            len(twins) == 1
            or any(other_part == part and other in module_owners for other, _, other_part in group)
        ):
            aliases[str(mid)] = matches[0]
    c_owned, p_owned, k_owned = (
        owned_elements(db, comp_ids_by_name.get(n, []) if n else [])
        for n in (consumer, provider, component)
    )
    for owned, name in ((c_owned, consumer), (p_owned, provider), (k_owned, component)):
        owned.update(owned_elements(db, [key for key, owner in aliases.items() if owner == name]))
    if (consumer and not c_owned) or (provider and not p_owned) or (component and not k_owned):
        return ReviewSites([], set(), None)
    rows = _site_rows(db, c_owned, p_owned, k_owned, direction, scope_only)
    elem_ids = {ep for _, s, t, _, _ in rows for ep in (s, t) if isinstance(ep, str)} | {
        str(row[0]) for row in mod_rows
    }
    owners = module_owners
    owners.update(element_owners(db, elem_ids - module_ids, comp_names))
    alias_rows = db.execute(
        "WITH RECURSIVE owned(id,owner) AS ("
        "SELECT key,value FROM json_each(?) UNION "
        "SELECT element.id,owned.owner FROM element JOIN owned ON element.parent=owned.id) "
        "SELECT id,owner FROM owned",
        (json.dumps(aliases),),
    ).fetchall()
    owners.update({str(key): str(owner) for key, owner in alias_rows if key in elem_ids})
    name_owners: dict[str, set[str | None]] = {}
    languages: dict[str, set[str | None]] = {}
    for mid, name, _, _, _, language in mod_rows:
        if owner := owners.get(str(mid)):
            languages.setdefault(owner, set()).add(language)
        name_owners.setdefault(str(name), set()).add(owners.get(str(mid)))
    mod_comps = {
        name: owner
        for name, found in name_owners.items()
        if len(found) == 1 and (owner := next(iter(found))) is not None
    }
    mod_names = sorted(name_owners, key=len, reverse=True)
    bodies = [(rid, src, dst, rkind, json.loads(raw)) for rid, src, dst, rkind, raw in rows]
    def_mods = _definition_modules(
        db,
        {
            ep
            for _, _, dst, _, body in bodies
            for ep in (dst, body.get("target_owner"))
            if isinstance(ep, str) and ep.startswith("definition:")
        },
    )
    sites, owned_modules = list[Row](), set[str]()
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
        if (direction is _Direction.INBOUND and component and dst_comp != component) or (
            direction is _Direction.OUTBOUND and component and src_comp != component
        ):
            continue
        if scope_only and component and (src_comp != component or dst_comp != component):
            continue
        if isinstance(src_mod, str):
            owned_modules.add(src_mod)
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
    return ReviewSites(sites, owned_modules, observed, rust)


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
    """Use Eval's scoped identities. A compiler site and a topology import can share evidence."""
    rules = {
        rule
        for (rule,) in db.execute(
            "SELECT id FROM rule_verdict WHERE json_extract(body,'$.kind')='complete_requires'"
        )
    }
    sites: dict[tuple[str, str, str], Row] = {}
    for row in chain(accesses, findings):
        src, dst = row.get("source_component"), row.get("target_component")
        if (
            not isinstance(src, str)
            or src not in observed.rust
            or not isinstance(dst, str)
            or not dst
        ):
            continue
        if row.get("rule") not in rules:
            continue
        ids = str_list(row.get("fact_ids"))
        if isinstance(fid := row.get("fact_id"), str):
            ids = [fid]
        if len(ids) != 1 or not ids[0]:
            continue
        key = src, dst, ids[0]
        if key in sites:
            if sites[key]["binding"] != (row.get("observed_binding") or ""):
                raise ValueError(f"conflicting bindings for written access {key}")
            continue
        locations = site_locations(row.get("locations"))
        for place in locations:
            path, line = place["path"], place["line"]
            if isinstance(path, str) and isinstance(line, int):
                place["reference"] = indexed_location_reference(db, path, line)
        evidence = str_list(row.get("evidence"))
        sites[key] = dict(
            relation_id=record_key(WRITTEN_ACCESS, json.dumps(key, separators=(",", ":"))),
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
    imports, remaining = list[Row](), list[Row]()
    for site in observed.accesses:
        if site["source_component"] in observed.rust and site["kind"] in _IMPORT_KINDS:
            imports.append(site)
        else:
            remaining.append(site)
    remaining.extend(sites.values())
    remaining.sort(key=_site_sort_key)
    return remaining, imports
