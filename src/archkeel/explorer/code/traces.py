# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Bind imported observations to exact code identities outside immutable snapshots."""

from __future__ import annotations

import hashlib
import json
import os
import sqlite3
from contextlib import closing
from dataclasses import asdict, dataclass
from itertools import pairwise
from pathlib import Path

from ..records.locations import Row


@dataclass(frozen=True)
class Trace:
    """One path in execution order, or one explicit pair, with its multiplicity."""

    path: list[str] | None = None
    caller: str | None = None
    callee: str | None = None
    count: int = 1


def trace_store(root: Path) -> Path:
    """Namespace the observation store by the operator's canonical repository root."""
    cache = Path(os.environ.get("XDG_CACHE_HOME") or Path.home() / ".cache")
    directory = (cache / "archkeel" / "traces").resolve()
    if directory.is_relative_to(root):
        raise ValueError("the trace store must be outside the project")
    return directory / (hashlib.sha256(os.fsencode(root)).hexdigest() + ".sqlite3")


def _paths(traces: list[Trace]) -> list[list[str]]:
    paths = []
    sites = 0
    for trace in traces:
        if trace.path is not None and trace.caller is None and trace.callee is None:
            names = trace.path
        elif trace.path is None and trace.caller is not None and trace.callee is not None:
            names = [trace.caller, trace.callee]
        else:
            raise ValueError("supply one path or a caller and callee")
        count = trace.count
        if type(count) is not int or not 1 <= count <= 2**31 - 1:
            raise ValueError("trace count must be a positive 32-bit integer")
        if not isinstance(names, list) or not 2 <= len(names) <= 256:
            raise ValueError("a trace path requires 2 to 256 names")
        sites += len(names) - 1
        if sites > 10000:
            raise ValueError("a run may contain at most 10000 steps")
        if any(not isinstance(n, str) or not n.strip() or len(n) > 1024 for n in names):
            raise ValueError("invalid trace symbol")
        paths.append(names)
    if not paths:
        raise ValueError("empty trace run")
    return paths


def ingest(
    db: sqlite3.Connection, store: Path, snapshot: str, run_id: str, label: str, traces: list[Trace]
) -> Row:
    """Keep immutable runs. Unresolved pairs never create observed graph edges."""
    if any(not value.strip() or len(value) > 256 for value in (run_id, label)):
        raise ValueError("run_id and label require 1 to 256 characters")
    paths = _paths(traces)
    pairs = {edge for path in paths for edge in pairwise(path)}
    symbols: dict[str, str | None] = {}
    wanted = {name for pair in pairs for name in pair}
    for key, name in db.execute(
        "SELECT id,name FROM element WHERE id GLOB 'definition[:@]*' "
        "AND kind IN ('function','method','constructor','class')"
    ):
        for ref in (key, name):
            if ref in wanted:
                symbols[ref] = key if ref not in symbols else None
    issues: list[Row] = [
        {"symbol": ref, "reason": "ambiguous" if ref in symbols else "unknown"}
        for ref in sorted(wanted)
        if not symbols.get(ref)
    ]
    digest = hashlib.sha256(
        json.dumps([snapshot, label, [asdict(t) for t in traces]], sort_keys=True).encode()
    ).hexdigest()
    store.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    if store.is_symlink():
        raise ValueError("invalid trace store")
    with closing(sqlite3.connect(store)) as writer, writer:
        writer.execute("BEGIN IMMEDIATE")
        writer.execute(
            "CREATE TABLE IF NOT EXISTS run(id TEXT PRIMARY KEY, label TEXT,"
            "snapshot TEXT, digest TEXT)"
        )
        writer.execute(
            "CREATE TABLE IF NOT EXISTS observation(run TEXT,trace_index INTEGER,step INTEGER,"
            "steps INTEGER,caller TEXT,callee TEXT,source TEXT,target TEXT,n INTEGER,"
            "PRIMARY KEY(run,trace_index,step))"
        )
        previous = writer.execute("SELECT digest FROM run WHERE id=?", (run_id,)).fetchone()
        if previous is None:
            writer.execute("INSERT INTO run VALUES (?,?,?,?)", (run_id, label, snapshot, digest))
            writer.executemany(
                "INSERT INTO observation VALUES (?,?,?,?,?,?,?,?,?)",
                (
                    (
                        run_id,
                        index,
                        step,
                        len(path) - 1,
                        a,
                        b,
                        symbols.get(a),
                        symbols.get(b),
                        traces[index].count,
                    )
                    for index, path in enumerate(paths)
                    for step, (a, b) in enumerate(pairwise(path))
                ),
            )
        elif previous[0] != digest:
            raise ValueError("run_id already belongs to a different trace or snapshot")
    return {
        "run_id": run_id,
        "label": label,
        "items": issues,
        "replayed": previous is not None,
        "bound_pairs": sum(1 for a, b in pairs if symbols.get(a) and symbols.get(b)),
        "pairs": len(pairs),
    }


def attach_observations(db: sqlite3.Connection, trace_path: Path, snapshot: str) -> None:
    """Expose only explicit observations from the same immutable code revision."""
    if not trace_path.exists():
        db.execute("CREATE TEMP TABLE observed_call(id,source,target,kind,body)")
        return
    if trace_path.is_symlink():
        raise ValueError("invalid trace store")
    db.execute("ATTACH DATABASE ? AS observations", (trace_path.as_uri() + "?mode=ro",))
    db.execute(
        "CREATE TEMP VIEW observed_call AS SELECT "
        "json_array(r.id,o.trace_index,o.step) AS id,o.source,o.target,'observed_call' AS kind,"
        "json_object('run_id',r.id,'label',r.label,'count',o.n,"
        "'trace_index',o.trace_index,'step',o.step,'steps',o.steps,"
        "'caller',o.caller,'callee',o.callee,'resolution','observed') AS body "
        "FROM observations.observation o JOIN observations.run r ON o.run=r.id "
        "WHERE o.source IS NOT NULL AND o.target IS NOT NULL AND r.snapshot="
        + str(db.execute("SELECT quote(?)", (snapshot,)).fetchone()[0])
    )
