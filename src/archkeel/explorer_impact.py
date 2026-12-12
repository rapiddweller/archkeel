# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Bind code queries to immutable, test-inclusive Explorer snapshots."""

from __future__ import annotations

import json
import sqlite3
from collections.abc import Iterator, Mapping
from contextlib import ExitStack, contextmanager
from dataclasses import replace
from pathlib import Path
from tempfile import TemporaryDirectory

from .cli.core_binding import ProjectRoot
from .cli.core_explorer_identity import CONNECTORS, current_identity, typescript_allowed
from .cli.impact_dependency import DependencyImpact, SourcePath, dependency_impact
from .cli.impact_git import FileChange, ImpactMode, ImpactSnapshot, prepare_impact
from .cli.impact_scope import prepare_code_index, stage_local_lock
from .explorer.snapshot.store import SnapshotIdentity, open_snapshot
from .explorer_call_paths import ChangedLines, continued_definitions, paths
from .explorer_records import _object, _records
from .explorer_source import _text

Row = dict[str, object]
_RENAMED = "renamed"
_BEFORE = "before"


def _changed(changes: tuple[FileChange, ...], before: bool) -> Iterator[ChangedLines]:
    for change in changes:
        name = change.before_path if before else change.after_path
        ranges = change.before_ranges if before else change.after_ranges
        if name is not None and (ranges or change.status == _RENAMED):
            yield ChangedLines(name, ranges or ((1, 2**31 - 1),))


def _bindings(db: sqlite3.Connection) -> dict[str, tuple[str, str]]:
    """Compare only Core-measured deployments. Do not bind a deployment in the shell."""
    return {
        key: (target, json.dumps(json.loads(binding), sort_keys=True))
        for key, target, binding in db.execute(
            "SELECT id,target,json_extract(body,'$.connector.binding') FROM relation "
            "WHERE kind='call' AND target IS NOT NULL "
            "AND json_type(body,'$.connector.binding')='object'"
        )
    }


def _binding_changes(
    before: sqlite3.Connection, after: sqlite3.Connection, changes: tuple[FileChange, ...]
) -> tuple[dict[str, set[str]], dict[str, set[str]]]:
    if not any(CONNECTORS in (c.before_path, c.after_path) for c in changes):
        return {}, {}
    left, right = _bindings(before), _bindings(after)
    removed: dict[str, set[str]] = {}
    added: dict[str, set[str]] = {}
    for key, (target, _) in left.items() - right.items():
        removed.setdefault(target, set()).add(key)
    for key, (target, _) in right.items() - left.items():
        added.setdefault(target, set()).add(key)
    return removed, added


def _origin(origins: Mapping[str, SourcePath], location: Row) -> Row:
    source = origins.get(_text(location, "path"))
    if source is None:
        raise ValueError("the combined scan has no source provenance")
    return location | {"repository": str(source.repository), "path": source.path}


def _qualified(origins: Mapping[str, SourcePath], item: Row) -> Row:
    for field in ("symbol", "changed_definition"):
        if field in item:
            symbol = _object(item[field])
            item[field] = symbol | {"location": _origin(origins, _object(symbol["location"]))}
    calls = list(_records(item["calls"]))
    for step in calls:
        step["locations"] = [_origin(origins, place) for place in _records(step["locations"])]
    return item | {"calls": calls}


def _snapshot(db: sqlite3.Connection) -> SnapshotIdentity:
    return SnapshotIdentity(*db.execute("SELECT revision,contract,source FROM snapshot").fetchone())


def open_code_index(
    project: ProjectRoot, binary: Path, system: bool, dependency: Path | None, lease: ExitStack
) -> _CodeAnalysis:
    """Bind the index and its temporary directory to the connection lifetime."""
    cache = Path(lease.enter_context(TemporaryDirectory(prefix="archkeel-code-")))
    index = _CodeAnalysis(project, binary, system, dependency, cache)
    lease.callback(index.close)
    return index


class _CodeAnalysis:
    """Keep code snapshots separate from contract verification history."""

    def __init__(
        self,
        project: ProjectRoot,
        binary: Path,
        system: bool,
        dependency: Path | None,
        cache: Path,
    ) -> None:
        self.project = project
        self.binary = binary
        self.system = system
        self.dependency = dependency
        # Ephemeral worktree copies must not compete with pinned Studio history.
        self._cache = cache
        self._comparison: dict[str, tuple[str, str, Path]] = {}
        self._active: tuple[SnapshotIdentity, Path] | None = None
        self._lease = ExitStack()

    def close(self) -> None:
        """Release the active code index with the MCP connection."""
        self._lease.close()

    def _identity(self) -> SnapshotIdentity:
        identity = current_identity(self.project, self.binary, discovery=True, system=self.system)
        if identity is None:
            raise ValueError("cannot establish the current source identity")
        return identity

    def _build(self, project: ProjectRoot, lease: ExitStack, system: bool) -> Path:
        path, _ = prepare_code_index(project, self.binary, lease, cache=self._cache, system=system)
        return path

    def _staged_index(
        self,
        project: ProjectRoot,
        lease: ExitStack,
        system: bool,
        side: str,
        mode: str,
        revision: str,
    ) -> Path:
        if typescript_allowed():
            project = replace(project, compiler=self.project.typescript_compiler())
        previous = self._comparison.get(side)
        if previous is not None:
            old_mode, old_revision, path = previous
            if (old_mode, old_revision) == (mode, revision) and path.is_file():
                # Disposable Git copies have a new commit date. The selected revision,
                # staged file digests and collector policy identify their actual inputs.
                with open_snapshot(path) as db:
                    saved = _snapshot(db)
                now = current_identity(project, self.binary, discovery=True, system=system)
                if now and (saved.contract, saved.source) == (now.contract, now.source):
                    return path
        path = self._build(project, lease, system)
        self._comparison[side] = mode, revision, path
        return path

    def current(self, identity: SnapshotIdentity | None = None) -> Path:
        """Reuse only an index whose inputs still match the selected worktree."""
        identity = identity or self._identity()
        if self._active and self._active[0] == identity:
            return self._active[1]
        with ExitStack() as lease:
            path = self._build(self.project, lease, self.system)
            if identity != self._identity():
                raise ValueError("sources changed while preparing the code index")
            previous = self._lease
            self._lease = lease.pop_all()
            self._active = identity, path
            previous.close()
            return path

    @contextmanager
    def _diff(
        self, mode: str, target: str | None, head: str | None, commit: str | None
    ) -> Iterator[ImpactSnapshot]:
        if mode == ImpactMode.DEPENDENCY:
            if self.dependency is None or any(v is not None for v in (target, head, commit)):
                raise ValueError("dependency mode requires --dependency-root and no Git overrides")
            with dependency_impact(self.project.path, self.dependency) as delta:
                yield delta
        else:
            with prepare_impact(
                self.project.path, mode=mode, target=target, head=head, commit=commit
            ) as changes:
                yield changes

    def impact(
        self,
        mode: str,
        target: str | None,
        head: str | None,
        commit: str | None,
        depth: int,
        changed_file: str = "",
        tests_only: bool = False,
    ) -> Row:
        """Compare both scopes. A removed declaration can have callers only on the old side."""
        start = self._identity() if mode != ImpactMode.MR else None
        with self._diff(mode, target, head, commit) as diff, ExitStack() as lease:
            sides: Row = {}
            if mode == ImpactMode.LOCAL and stage_local_lock(diff):
                sides["cargo_lock"] = "working_tree_for_both_sides"
            changes = tuple(
                change
                for change in diff.changes
                if not changed_file or changed_file in (change.before_path, change.after_path)
            )
            if changed_file and not changes:
                raise ValueError("the file is not in this comparison")
            rows: list[Row] = []
            if isinstance(diff, DependencyImpact):
                sides.update(
                    consumer=diff.consumer_id,
                    distribution=diff.distribution,
                    pinned_version=diff.version,
                )
            comparisons = []
            for side, root, revision in (
                (_BEFORE, diff.before_root, diff.before_id),
                ("after", diff.after_root, diff.after_id),
            ):
                if root == self.project.path:
                    path = self.current(start)
                else:
                    combined = isinstance(diff, DependencyImpact)
                    config = (
                        diff.config if isinstance(diff, DependencyImpact) else self.project.config
                    )
                    path = self._staged_index(
                        ProjectRoot.of(root, config),
                        lease,
                        self.system and not combined,
                        side,
                        mode,
                        revision,
                    )
                comparisons.append((side, revision, path))
            before_db, after_db = (
                lease.enter_context(open_snapshot(path)) for _, _, path in comparisons
            )
            continued = continued_definitions(before_db, after_db, changes)
            bindings = _binding_changes(before_db, after_db, changes)
            for (side, revision, path), db, extra, edges in zip(
                comparisons, (before_db, after_db), continued, bindings, strict=True
            ):
                identity = _snapshot(db)
                result = paths(
                    db,
                    changes=_changed(changes, side == _BEFORE),
                    depth=depth,
                    tests_only=tests_only,
                    continued=extra,
                    bindings=edges,
                )
                tests: set[str] = set()
                for item in _records(result["items"]):
                    if isinstance(diff, DependencyImpact):
                        origins = (
                            diff.before_provenance if side == _BEFORE else diff.after_provenance
                        )
                        item = _qualified(origins, item)
                    symbol = _object(item["symbol"])
                    if symbol.get("is_test") is True:
                        tests.add(_text(symbol, "id"))
                    rows.append({"side": side, **item})
                sides[side] = {
                    "revision": revision,
                    "source_digest": identity.source,
                    "snapshot": path.stem,
                    "code_source_available": self._active is not None and path == self._active[1],
                    "coverage": result["coverage"],
                    "gaps": result["gaps"],
                    "affected_tests": len(tests),
                }
            if start is not None and start != self._identity():
                raise ValueError("worktree changed during the comparison")
            if not tests_only:
                rows.sort(key=lambda item: _object(item["symbol"]).get("is_test") is not True)
                rows.extend(
                    {
                        "role": "file",
                        "status": change.status,
                        "before": change.before_path,
                        "after": change.after_path,
                    }
                    for change in changes
                )
            return {"mode": mode, "files": len(changes), "items": rows, **sides}
