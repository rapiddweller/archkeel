# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Project measured imports and located findings from one pinned Studio snapshot."""

import sqlite3
from collections import Counter, defaultdict
from typing import TypedDict

from .explorer_records import record_key
from .explorer_relation_publish import RelationKind


class _Component(TypedDict):
    id: str
    label: str
    part: str | None
    module_count: int
    physical_lines: int
    unmeasured_modules: int


def _currents(db: sqlite3.Connection) -> tuple[list[dict[str, object]], bool]:
    # Access decisions count sites. They need not sum to the number of imports.
    decisions = {
        (record_key("component", src), record_key("component", dst)): (covered, undecided)
        for src, dst, covered, undecided in db.execute(
            """SELECT source_component,target_component,
                      count(*) FILTER (WHERE json_extract(body,'$.verdict')='covered'),
                      count(*) FILTER (WHERE json_extract(body,'$.verdict')='undecided')
               FROM access_conformance GROUP BY source_component,target_component"""
        )
    }
    currents: list[dict[str, object]] = []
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
            covered, undecided = decisions.get((source, target), (0, 0))
            currents.append(
                dict(
                    source=source, target=target, count=count, covered=covered, undecided=undecided
                )
            )
    return currents, capped


def read_atlas(
    db: sqlite3.Connection, coverage: dict[str, object], verified: bool
) -> dict[str, object]:
    """Keep unknown sizes and missing verification distinct from measured zeroes."""
    components: dict[str, _Component] = {
        key: _Component(
            id=key, label=name, part=part, module_count=0, physical_lines=0, unmeasured_modules=0
        )
        for key, name, part in db.execute(
            "SELECT id,name,json_extract(body,'$.part') FROM element "
            "WHERE kind='component' ORDER BY id"
        )
    }
    files = db.execute(
        """SELECT id,parent,json_extract(body,'$.path'),json_extract(body,'$.part'),
                  json_extract(body,'$.physical_lines.count')
           FROM element WHERE kind='module' ORDER BY id"""
    ).fetchall()
    # A path shared by parts does not identify a module by itself.
    paths = Counter(row[2] for row in files)
    window_lines: dict[str, list[int]] = defaultdict(list)
    gaps: Counter[str] = Counter()
    windows = gap_count = 0
    for window, at in db.execute(
        """SELECT 1,json_extract(body,'$.at') FROM violation WHERE rule='WINDOWS-ACCEPTED'
           UNION ALL SELECT 0,json_extract(body,'$.at') FROM gap"""
    ):
        windows += window
        gap_count += 1 - window
        if not at:
            continue
        path, _, line = at.rpartition(":")
        if paths[path] != 1 or not line.isdecimal() or int(line) < 1:
            continue
        if window:
            window_lines[path].append(int(line))
        else:
            gaps[path] += 1
    modules = []
    for key, parent, path, part, lines in files:
        if owner := components.get(parent):
            owner["module_count"] += 1
            if lines is None:
                owner["unmeasured_modules"] += 1
            else:
                owner["physical_lines"] += lines
        sites = sorted(window_lines.get(path, []))
        modules.append(
            dict(
                id=key,
                path=path,
                part=part,
                parent=parent,
                physical_lines=lines,
                window_violations=len(sites),
                gap_count=gaps[path],
                window_lines=sites,
            )
        )
    currents, capped = _currents(db)
    return dict(
        components=list(components.values()),
        modules=modules,
        currents=currents,
        partial_scope=coverage.get("complete") is not True
        or coverage.get("truncated") is not False
        or bool(coverage.get("gaps") or coverage.get("collection_gaps_total"))
        or bool(coverage.get("call_coverage_partial")),
        capped_evidence=capped or bool(coverage.get("truncated")),
        total_violations=db.execute("SELECT count(*) FROM violation").fetchone()[0]
        if verified
        else None,
        total_gaps=gap_count if verified else None,
        total_window_violations=windows if verified else None,
    )
