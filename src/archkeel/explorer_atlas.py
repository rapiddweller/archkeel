# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Project measured imports and located findings from one pinned Studio snapshot."""

import json
import sqlite3
from collections import Counter, defaultdict
from copy import deepcopy
from dataclasses import dataclass
from pathlib import PurePosixPath
from typing import NotRequired, TypedDict

from .explorer_elements import LINE_LIMIT
from .explorer_finding import COVERED, UNDECIDED, WINDOWS_ACCEPTED
from .explorer_hierarchy import module_hierarchy
from .explorer_map_nodes import Metric, StructuralKind
from .explorer_records import ImportResolution, partial_scope, record_key
from .explorer_relation_publish import RelationKind
from .explorer_source import Row
from .source_paths import discovery_test_path


class _Component(TypedDict):
    id: str
    label: str
    layer: str | None
    part: str | None
    module_count: int
    physical_lines: int
    unmeasured_modules: int
    declared_interfaces: NotRequired[Metric]


class _OverviewCard(TypedDict):
    id: str
    label: str


class _Module(TypedDict):
    overview: NotRequired[_OverviewCard]
    id: str
    path: str
    parent: str
    part: str | None
    physical_lines: int | None
    calls_total: NotRequired[int]
    typing_positions: NotRequired[int]
    untyped_private_accesses: NotRequired[int]
    window_violations: int
    gap_count: int
    window_lines: list[int]
    import_targets: NotRequired[Metric]


class _ModuleImport(TypedDict):
    source: str
    target: str
    count: int


class _AccessPair(TypedDict):
    source: str
    target: str
    covered: int
    undecided: int


class _Current(_AccessPair):
    count: int


class _AtlasData(TypedDict):
    components: list[_Component]
    modules: list[_Module]
    currents: list[_Current]
    access_without_import_count: list[_AccessPair]
    partial_scope: bool
    capped_evidence: bool


class AtlasReply(_AtlasData):
    """Measured Atlas data. Only verified snapshots have finding totals."""

    line_limit: int
    hidden_test_paths: int
    total_violations: int | None
    total_gaps: int | None
    total_window_violations: int | None
    module_imports: list[_ModuleImport] | None
    overview_imports: list[_ModuleImport] | None
    grants: list[tuple[str, str]]


def _overview_imports(
    db: sqlite3.Connection, modules: list[_Module], imports: list[_ModuleImport]
) -> list[_ModuleImport]:
    layout, aliases = module_hierarchy(db, StructuralKind.SYSTEM)
    cards = {
        node["id"]: _OverviewCard(id=node["id"], label=node.get("path") or node["name"])
        for node in layout["items"]
    }
    by_module = {member: group for group, member in aliases}
    for module in modules:
        key = module["id"]
        module["overview"] = cards[by_module.get(key, key)]
    counts: Counter[tuple[str, str]] = Counter()
    for route in imports:
        source, target = route["source"], route["target"]
        counts[by_module.get(source, source), by_module.get(target, target)] += route["count"]
    return [
        _ModuleImport(source=source, target=target, count=count)
        for (source, target), count in sorted(counts.items())
    ]


def _module_imports(db: sqlite3.Connection) -> list[_ModuleImport]:
    """Count import records with two observed module endpoints."""
    return [
        _ModuleImport(source=source, target=target, count=count)
        for source, target, count in db.execute(
            """SELECT r.source,r.target,count(*) FROM relation r
               JOIN element s ON s.id=r.source AND s.kind='module'
               JOIN element t ON t.id=r.target AND t.kind='module'
               WHERE r.kind=? AND json_extract(r.body,'$.resolution')=?
               GROUP BY r.source,r.target ORDER BY r.source,r.target""",
            (RelationKind.IMPORT_SITE, ImportResolution.LOCAL.value),
        )
    ]


def _currents(db: sqlite3.Connection) -> tuple[list[_Current], list[_AccessPair], bool]:
    # Access decisions count sites. They need not sum to the number of imports.
    decisions = {
        (record_key("component", src), record_key("component", dst)): (covered, undecided)
        for src, dst, covered, undecided in db.execute(
            """SELECT source_component,target_component,
                      count(*) FILTER (WHERE json_extract(body,'$.verdict')=?),
                      count(*) FILTER (WHERE json_extract(body,'$.verdict')=?)
               FROM access_conformance WHERE source_component!='' AND target_component!=''
               GROUP BY source_component,target_component ORDER BY 1,2""",
            (COVERED, UNDECIDED),
        )
    }
    currents: list[_Current] = []
    capped = False
    for source, target, count, cut in db.execute(
        """SELECT r.source,r.target,sum(json_extract(r.body,'$.count')),
                  max(json_extract(r.body,'$.count') IS NULL
                   OR json_extract(r.body,'$.facts_truncated') IS 1
                   OR json_extract(r.body,'$.evidence_truncated') IS 1
                   OR json_extract(r.body,'$.origin_facts_complete') IS 0
                   OR json_extract(r.body,'$.origin_evidence_incomplete') IS 1
                   OR json_extract(r.body,'$.evidence_total')
                      > json_array_length(r.body,'$.evidence'))
           FROM relation r JOIN element s ON r.source=s.id JOIN element t ON r.target=t.id
           WHERE r.kind=? AND s.kind='component' AND t.kind='component'
           GROUP BY r.source,r.target ORDER BY r.source,r.target""",
        (RelationKind.IMPORT,),
    ):
        capped |= bool(cut)
        if count:
            covered, undecided = decisions.pop((source, target), (0, 0))
            currents.append(
                _Current(
                    source=source, target=target, count=count, covered=covered, undecided=undecided
                )
            )
    independent = [
        _AccessPair(source=src, target=dst, covered=covered, undecided=undecided)
        for (src, dst), (covered, undecided) in decisions.items()
        if covered or undecided
    ]
    return currents, independent, capped


@dataclass(frozen=True, slots=True)
class AtlasProjection:
    """Snapshot facts shared by the Atlas and engineering review."""

    data: _AtlasData
    unique_modules: dict[str, str]
    windows: int

    def reply(
        self, db: sqlite3.Connection, published: Row | None, *, hide_tests: bool = False
    ) -> AtlasReply:
        """Return detached data with totals from the frame, including a verified zero."""
        # The gap table also contains undecided rule rows.
        findings = published.get("findings_count") if published else None
        gaps = published.get("gaps_count") if published else None
        totals = (findings, gaps) if isinstance(findings, int) and isinstance(gaps, int) else None
        reply = AtlasReply(
            **deepcopy(self.data),
            line_limit=LINE_LIMIT,
            hidden_test_paths=0,
            module_imports=None if self.data["components"] else _module_imports(db),
            overview_imports=None,
            grants=[
                (src, dst)
                for src, dst in db.execute(
                    """SELECT DISTINCT r.source,r.target FROM relation r
                   JOIN element s ON s.id=r.source JOIN element t ON t.id=r.target
                   WHERE r.kind=? AND s.kind='component' AND t.kind='component'
                   ORDER BY r.source,r.target""",
                    (RelationKind.REQUIRES,),
                )
            ],
            total_violations=totals[0] if totals else None,
            total_gaps=totals[1] if totals else None,
            total_window_violations=self.windows if totals else None,
        )
        imports = reply["module_imports"]
        if hide_tests:
            if imports is None or published is not None:
                raise ValueError("Test path filtering requires a Discovery module graph")
            hidden = {
                m["id"] for m in reply["modules"] if discovery_test_path(PurePosixPath(m["path"]))
            }
            reply["hidden_test_paths"] = len(hidden)
            reply["modules"] = [m for m in reply["modules"] if m["id"] not in hidden]
            imports = [
                r for r in imports if r["source"] not in hidden and r["target"] not in hidden
            ]
            reply["module_imports"] = imports
        if imports is not None and all(
            m["parent"] == StructuralKind.SYSTEM for m in reply["modules"]
        ):
            reply["overview_imports"] = _overview_imports(db, reply["modules"], imports)
        return reply


def read_atlas(db: sqlite3.Connection, coverage: Row) -> AtlasProjection:
    """Read the measured topology without loading a verification frame."""
    components: dict[str, _Component] = {}
    for key, name, part, layer, interfaces in db.execute(
        "SELECT id,name,json_extract(body,'$.part'),json_extract(body,'$.layer'),"
        "json_extract(body,'$.declared_interfaces') FROM element WHERE kind='component' ORDER BY id"
    ):
        components[key] = _Component(
            id=key,
            label=name,
            part=part,
            layer=layer,
            module_count=0,
            physical_lines=0,
            unmeasured_modules=0,
        )
        if interfaces is not None:
            components[key]["declared_interfaces"] = json.loads(interfaces)
    files = db.execute(
        """SELECT id,parent,json_extract(body,'$.path'),json_extract(body,'$.part'),
                  json_extract(body,'$.physical_lines.count'),json_extract(body,'$.import_targets'),
                  json_extract(body,'$.calls_total'),json_extract(body,'$.typing_positions'),
                  json_extract(body,'$.untyped_private_accesses')
           FROM element WHERE kind='module' ORDER BY id"""
    ).fetchall()
    # A path shared by parts does not identify a module by itself.
    paths = Counter(row[2] for row in files)
    window_lines: dict[str, list[int]] = defaultdict(list)
    gaps: Counter[str] = Counter()
    windows = 0
    for window, at in db.execute(
        """SELECT 1,json_extract(body,'$.at') FROM violation WHERE rule=?
           UNION ALL SELECT 0,json_extract(body,'$.at') FROM gap""",
        (WINDOWS_ACCEPTED,),
    ):
        windows += window
        if not at:
            continue
        path, _, line = at.rpartition(":")
        if paths[path] != 1 or not line.isdecimal() or int(line) < 1:
            continue
        if window:
            window_lines[path].append(int(line))
        else:
            gaps[path] += 1
    modules: list[_Module] = []
    unique: dict[str, str] = {}
    for key, parent, path, part, lines, targets, calls, positions, private in files:
        if paths[path] == 1:
            unique[path] = key
        if owner := components.get(parent):
            owner["module_count"] += 1
            if lines is None:
                owner["unmeasured_modules"] += 1
            else:
                owner["physical_lines"] += lines
        sites = sorted(window_lines.get(path, []))
        module = _Module(
            id=key,
            path=path,
            part=part,
            parent=parent,
            physical_lines=lines,
            window_violations=len(sites),
            gap_count=gaps[path],
            window_lines=sites,
        )
        if targets is not None:
            module["import_targets"] = json.loads(targets)
        if calls is not None:
            module["calls_total"] = calls
            module["typing_positions"] = positions
            module["untyped_private_accesses"] = private
        modules.append(module)
    currents, independent, capped = _currents(db)
    data = _AtlasData(
        components=list(components.values()),
        modules=modules,
        currents=currents,
        access_without_import_count=independent,
        partial_scope=partial_scope(coverage)
        or bool(coverage.get("gaps") or coverage.get("collection_gaps_total"))
        or bool(coverage.get("call_coverage_partial")),
        capped_evidence=capped or bool(coverage.get("truncated")),
    )
    return AtlasProjection(data, unique, windows)
