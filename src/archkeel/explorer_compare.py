# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Compare published code facts independently of checkout paths and local fact IDs."""

from __future__ import annotations

import hashlib
import json
import sqlite3
from collections import defaultdict
from collections.abc import Mapping
from dataclasses import dataclass
from enum import StrEnum
from pathlib import Path

from .explorer_call_paths import _declarations, inventory
from .explorer_files import read_snapshot_bytes
from .explorer_source import Row

_MODULE = "module"


class _ChangeKind(StrEnum):
    NODE = "node"
    EDGE = "edge"
    GAP = "gap"


def store_definition_digests(
    db: sqlite3.Connection, root: Path, digests: Mapping[str, str]
) -> None:
    """Preserve body identity after a staged Git tree is released, without storing text."""
    db.execute("CREATE TABLE code_body(id TEXT PRIMARY KEY, digest TEXT)")
    ranges: dict[str, list[tuple[str, int, int]]] = defaultdict(list)
    for symbol in _declarations(db, set(digests)):
        ranges[symbol.path].append((symbol.key, symbol.start, symbol.end))
    # A multi-location declaration cannot be identified by one of its spans.
    multiple = {
        key
        for (key,) in db.execute(
            "SELECT id FROM element WHERE json_array_length(body,'$.declaration_evidence')>1"
        )
    }
    for path, spans in ranges.items():
        spans = [span for span in spans if span[0] not in multiple]
        if not spans:
            continue
        data = read_snapshot_bytes(root, path, digests[path])
        if data is None:
            continue
        lines = data.split(b"\n")
        for key, start, end in spans:
            if not 1 <= start <= end <= len(lines):
                raise ValueError("definition outside measured source")
            value = hashlib.sha256(b"\n".join(lines[start - 1 : end])).hexdigest()
            db.execute("INSERT INTO code_body VALUES(?,?)", (key, value))


@dataclass(frozen=True, order=True)
class _Identity:
    kind: str
    part: str
    path: str
    name: str
    language: str

    def fields(self) -> Row:
        return {
            "kind": self.kind,
            "part": self.part or None,
            "path": self.path,
            "name": self.name,
            "language": self.language,
        }


@dataclass
class _Graph:
    nodes: dict[_Identity, list[Row]]
    edges: dict[tuple[_Identity, str, _Identity], list[Row]]
    gaps: dict[tuple[str, str, str, str], int]
    unbound: int
    open_sources: set[_Identity]
    incomplete: set[tuple[str, str]]
    unlocated: int

    def uncertain(self, node: _Identity) -> bool:
        return bool(
            self.unlocated
            or (node.part, node.path) in self.incomplete
            or (node.part, "") in self.incomplete
        )


def _graph(db: sqlite3.Connection) -> _Graph:
    ids: dict[str, _Identity] = {}
    nodes: dict[_Identity, list[Row]] = defaultdict(list)
    edges: dict[tuple[_Identity, str, _Identity], list[Row]] = defaultdict(list)
    unlocated = 0
    for key, kind, name, raw, digest in db.execute(
        "SELECT e.id,e.kind,e.name,e.body,b.digest FROM element e LEFT JOIN code_body b "
        "ON b.id=e.id WHERE e.id GLOB 'definition[:@]*' OR e.kind='module' ORDER BY e.id"
    ):
        body = json.loads(raw)
        places = body.get("declaration_evidence") if kind != _MODULE else [body]
        if not places or len(places) != 1 or not places[0].get("path"):
            unlocated += 1
            continue
        place = places[0]
        identity = _Identity(
            kind, body.get("part") or "", place["path"], name, body.get("language") or ""
        )
        ids[key] = identity
        nodes[identity].append(
            {"id": key, "line": place.get("line"), "digest": digest, "is_test": body.get("is_test")}
        )
    open_sources: set[_Identity] = set()
    unbound = 0
    for source, target, kind, raw in db.execute(
        "SELECT source,target,kind,body FROM relation WHERE kind IN ('call','import_site')"
    ):
        if source not in ids or target not in ids:
            unbound += 1
            if source in ids:
                open_sources.add(ids[source])
            continue
        data = json.loads(raw)
        connector = data.get("connector", {})
        relation = connector.get("kind", kind)
        site = (data.get("evidence") or [{}])[0]
        edges[ids[source], relation, ids[target]].append(
            {
                "resolution": data.get("resolution"),
                "binding": data.get("binding", connector.get("binding")),
                "symbol": data.get("symbol"),
                "reference": site.get("reference"),
                "line": site.get("line"),
            }
        )
    gaps = {
        (part or "", path or "", kind or "", reason or ""): count
        for part, path, kind, reason, count in db.execute(
            "SELECT part,path,json_extract(body,'$.kind'),json_extract(body,'$.reason'),count(*) "
            "FROM code_file_gap GROUP BY 1,2,3,4"
        )
    }
    incomplete = {(part, path) for part, path, _, _ in gaps}
    incomplete.update(
        (part or "", path)
        for part, path in db.execute(
            "SELECT part,path FROM code_file WHERE status IN ('unknown','missing','unsupported')"
        )
    )
    return _Graph(nodes, edges, gaps, unbound, open_sources, incomplete, unlocated)


def _bindings(rows: list[Row]) -> list[str]:
    return sorted(
        json.dumps([r["resolution"], r["binding"], r["symbol"]], sort_keys=True) for r in rows
    )


def compare(
    before: sqlite3.Connection, after: sqlite3.Connection, kinds: list[str], paths: list[str]
) -> Row:
    """Keep ambiguous identities and changed evidence explicit on both sides."""
    items: list[Row] = []
    selected = set(kinds)
    wanted = set(paths)
    if selected - set(_ChangeKind):
        raise ValueError("kinds must be node, edge or gap")
    left, right = _graph(before), _graph(after)
    status: Row = {}
    for side, db, graph in (("before", before, left), ("after", after, right)):
        gaps: set[str] = set()
        status[side] = {
            "coverage": inventory(db, gaps),
            "gaps": sorted(gaps),
            "unbound_relations": graph.unbound,
            "nodes_without_unique_location": graph.unlocated,
        }
    if not selected or _ChangeKind.NODE in selected:
        for node in sorted(left.nodes.keys() | right.nodes.keys()):
            if wanted and node.path not in wanted:
                continue
            old, new = left.nodes.get(node, []), right.nodes.get(node, [])
            if max(len(old), len(new)) > 1:
                if old == new:
                    continue
                change = "ambiguous"
            elif not old or not new:
                change = "added" if new else "removed"
                if (left if new else right).uncertain(node):
                    change = "observed_after_only" if new else "observed_before_only"
            elif node.kind != _MODULE and (not old[0]["digest"] or not new[0]["digest"]):
                change = "uncompared"
            elif (old[0]["digest"], old[0]["is_test"]) != (new[0]["digest"], new[0]["is_test"]):
                change = "changed"
            else:
                continue
            items.append(
                {
                    "role": _ChangeKind.NODE,
                    "change": change,
                    "node": node.fields(),
                    "before": old[:2],
                    "after": new[:2],
                    "counts": [len(old), len(new)],
                }
            )
    if not selected or _ChangeKind.EDGE in selected:
        for edge in sorted(left.edges.keys() | right.edges.keys()):
            source, relation, target = edge
            if wanted and source.path not in wanted and target.path not in wanted:
                continue
            old, new = left.edges.get(edge, []), right.edges.get(edge, [])
            if _bindings(old) == _bindings(new):
                continue
            change = "changed" if old and new else "added" if new else "removed"
            missing = left if new else right
            if any(
                len(g.nodes.get(node, [])) > 1 for node in (source, target) for g in (left, right)
            ):
                change = "ambiguous"
            elif (not new or not old) and (
                source in missing.open_sources
                or missing.uncertain(source)
                or missing.uncertain(target)
            ):
                change = "observed_after_only" if new else "observed_before_only"
            items.append(
                {
                    "role": _ChangeKind.EDGE,
                    "change": change,
                    "source": source.fields(),
                    "target": target.fields(),
                    "relation": relation,
                    "before": old[:2],
                    "after": new[:2],
                    "counts": [len(old), len(new)],
                }
            )
    if not selected or _ChangeKind.GAP in selected:
        for gap in sorted(left.gaps.keys() | right.gaps.keys()):
            part, path, kind, reason = gap
            if wanted and path not in wanted:
                continue
            a, b = left.gaps.get(gap, 0), right.gaps.get(gap, 0)
            if a != b:
                items.append(
                    {
                        "role": _ChangeKind.GAP,
                        "part": part or None,
                        "path": path,
                        "kind": kind,
                        "reason": reason,
                        "before": a,
                        "after": b,
                    }
                )
    return {"items": items, **status}
