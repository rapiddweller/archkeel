# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Bind code queries to immutable, test-inclusive Explorer snapshots."""

from __future__ import annotations

import json
import sqlite3
from collections.abc import Iterator, Mapping
from contextlib import ExitStack, contextmanager
from dataclasses import dataclass
from pathlib import Path
from tempfile import TemporaryDirectory
from typing import Literal, overload

from ...exchange.core_binding import ProjectRoot
from ..publish.current_store import check_store_identity, probe_identity
from ..records.filters import text_arg
from ..records.locations import Row
from ..records.rows import record_object, row_iter
from ..snapshot.core_explorer_identity import CONNECTORS
from ..snapshot.store import SnapshotIdentity, open_code_store
from ..source.call_evidence import ALL_RELATIONS_CTE
from ..source.call_paths import ChangedLines, continued_definitions, paths
from ..source.compare import compare
from ..source.impact_dependency import DependencyImpact, SourcePath, dependency_impact
from ..source.impact_git import FileChange, ImpactMode, ImpactSnapshot, prepare_impact
from .impact_scope import prepare_code_index, stage_local_lock

_RENAMED = "renamed"
_BEFORE = "before"
_REPOSITORY = "repository"
_SNAPSHOT = "snapshot"


def _changed(changes: tuple[FileChange, ...], before: bool) -> Iterator[ChangedLines]:
    for change in changes:
        name = change.before_path if before else change.after_path
        ranges = change.before_ranges if before else change.after_ranges
        if name is not None and (ranges or change.status == _RENAMED):
            yield ChangedLines(name, ranges or ((1, 2**31 - 1),))


def _bindings(db: sqlite3.Connection) -> dict[str, tuple[str, str]]:
    """Compare only Core-measured deployments. Do not bind a deployment in the shell."""
    return {
        str(key): (str(target), json.dumps(json.loads(binding), sort_keys=True))
        for key, target, binding in db.execute(
            f"WITH {ALL_RELATIONS_CTE} "
            "SELECT id, target, json_extract(body,'$.connector.binding') FROM all_rel "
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
    source = origins.get(text_arg(location, "path"))
    if source is None:
        raise ValueError("the combined scan has no source provenance")
    return location | {"repository": str(source.repository), "path": source.path}


def _qualified(origins: Mapping[str, SourcePath], item: Row) -> Row:
    for key in ("symbol", "changed_definition"):
        if key in item:
            symbol = record_object(item[key])
            item[key] = symbol | {"location": _origin(origins, record_object(symbol["location"]))}
    calls = list(row_iter(item["calls"]))
    for step in calls:
        step["locations"] = [_origin(origins, place) for place in row_iter(step["locations"])]
    return item | {"calls": calls}


def _snapshot(db: sqlite3.Connection) -> SnapshotIdentity:
    row = db.execute(
        "SELECT built_at_head, decision_key, evidence_key FROM snapshot_meta WHERE complete=1"
    ).fetchone()
    return SnapshotIdentity(str(row[0] or ""), str(row[1]), str(row[2]))


def open_code_index(
    project: ProjectRoot, binary: Path, system: bool, dependency: Path | None, lease: ExitStack
) -> _CodeAnalysis:
    """Bind the index and its temporary directory to the connection lifetime."""
    cache = Path(lease.enter_context(TemporaryDirectory(prefix="archkeel-code-")))
    index = _CodeAnalysis(project, binary, system, dependency, cache)
    lease.callback(index.close)
    return index


@dataclass(frozen=True)
class _Side:
    revision: str
    path: Path
    code_path: Path
    db: sqlite3.Connection


@dataclass(frozen=True)
class _Pair:
    before: _Side
    after: _Side
    diff: ImpactSnapshot
    metadata: Row
    checked_at: str | None = None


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
        self._comparison: dict[str, tuple[str, str, Path, Path]] = {}
        self._active: tuple[SnapshotIdentity, Path, Path] | None = None
        self._issued: dict[str, tuple[Path, Path] | None] = {}
        self._lease = ExitStack()

    def close(self) -> None:
        """Release the active code index with the MCP connection."""
        self._lease.close()
        self._issued.clear()

    def _identity(self, *, cached: bool = False) -> tuple[SnapshotIdentity, str | None]:
        identity, checked = probe_identity(
            self.project, self.binary, system=self.system, cached=cached
        )
        return identity, checked.isoformat().replace("+00:00", "Z")

    def _staged_index(
        self,
        project: ProjectRoot,
        lease: ExitStack,
        system: bool,
        side: str,
        mode: str,
        revision: str,
    ) -> tuple[Path, Path]:
        previous = self._comparison.get(side)
        if previous is not None:
            old_mode, old_revision, base_path, code_path = previous
            if (
                (old_mode, old_revision) == (mode, revision)
                and base_path.is_file()
                and code_path.is_file()
            ):
                with open_code_store(base_path, code_path) as db:
                    saved = _snapshot(db)
                now = check_store_identity(base_path, project.path, self.binary)
                if now and (saved.contract, saved.source) == (now.decision_key, now.evidence_key):
                    return base_path, code_path
        base_path, code_path, _ = prepare_code_index(
            project, self.binary, lease, cache=self._cache, system=system
        )
        self._comparison[side] = mode, revision, base_path, code_path
        return base_path, code_path

    @overload
    def current(self, identity: SnapshotIdentity | None = None) -> tuple[Path, Path]: ...

    @overload
    def current(
        self, identity: SnapshotIdentity | None = None, *, include_checked_at: Literal[True]
    ) -> tuple[Path, Path, str | None]: ...

    def current(
        self, identity: SnapshotIdentity | None = None, *, include_checked_at: bool = False
    ) -> tuple[Path, Path] | tuple[Path, Path, str | None]:
        """Reuse only an index whose inputs still match the selected worktree."""
        if self._active is not None:
            if identity is None:
                current_id, checked_at = self._identity(cached=True)
            else:
                current_id, checked_at = identity, None
            if self._active[0] == current_id:
                pair = (self._active[1], self._active[2])
                return (*pair, checked_at) if include_checked_at else pair
        else:
            current_id = identity if identity is not None else self._identity()[0]
        before = current_id
        with ExitStack() as lease:
            base_path, code_path, built = prepare_code_index(
                self.project, self.binary, lease, cache=None, system=self.system, cached=True
            )
            current_id, checked_at = self._identity()
            if before != current_id or (built.contract, built.source) != (
                current_id.contract,
                current_id.source,
            ):
                raise ValueError("sources changed while publishing the code index")
            previous = self._lease
            self._lease = lease.pop_all()
            self._active = current_id, base_path, code_path
            self._issue(base_path, code_path)
            previous.close()
            if include_checked_at:
                return base_path, code_path, checked_at
            return base_path, code_path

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

    @contextmanager
    def _pair(
        self, mode: str, target: str | None, head: str | None, commit: str | None
    ) -> Iterator[_Pair]:
        start, checked_at = self._identity() if mode != ImpactMode.MR else (None, None)
        with self._diff(mode, target, head, commit) as diff, ExitStack() as lease:
            sides: Row = {}
            if mode == ImpactMode.LOCAL and stage_local_lock(diff):
                sides["cargo_lock"] = "working_tree_for_both_sides"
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
                    base_path, code_path = self.current(start)
                else:
                    combined = isinstance(diff, DependencyImpact)
                    config = (
                        diff.config if isinstance(diff, DependencyImpact) else self.project.config
                    )
                    base_path, code_path = self._staged_index(
                        ProjectRoot.of(root, config),
                        lease,
                        self.system and not combined,
                        side,
                        mode,
                        revision,
                    )
                comparisons.append((side, revision, base_path, code_path))
            before_db, after_db = (
                lease.enter_context(open_code_store(bp, cp)) for _, _, bp, cp in comparisons
            )
            yield _Pair(
                _Side(diff.before_id, comparisons[0][2], comparisons[0][3], before_db),
                _Side(diff.after_id, comparisons[1][2], comparisons[1][3], after_db),
                diff,
                sides,
                checked_at,
            )
            if start is not None and start != self._identity()[0]:
                raise ValueError("worktree changed during the comparison")
            for _, _, base_path, code_path in comparisons:
                self._issue(base_path, code_path, self._handle(base_path, code_path))

    def _handle(self, base_path: Path, code_path: Path) -> str:
        if self._active is not None and (base_path, code_path) == self._active[1:]:
            return base_path.stem
        return f"{base_path.parent.name}:{base_path.stem}"

    def _issue(self, base_path: Path, code_path: Path, handle: str | None = None) -> None:
        handle = handle or base_path.stem
        pair = base_path, code_path
        if handle not in self._issued:
            self._issued[handle] = pair
        elif self._issued[handle] != pair:
            self._issued[handle] = None

    def _bound(self, handle: str) -> tuple[Path, Path]:
        pair = self._issued.get(handle)
        if pair is None or not all(path.is_file() for path in pair):
            raise ValueError("unknown or expired code snapshot")
        return pair

    def compare_graphs(
        self,
        mode: str,
        base: str,
        target: str,
        kinds: list[str],
        paths: list[str],
        peer: Path | None,
    ) -> Row:
        """Share Git materialisation, publication, and source checks with impact."""
        with ExitStack() as lease:
            metadata: Row = {}
            checked_at: str | None = None
            if mode == _SNAPSHOT:
                left_pair, right_pair = self._bound(base), self._bound(target)
            elif mode == _REPOSITORY:
                if peer is None or base or target:
                    raise ValueError(
                        "repository comparison requires --compare-root and no revisions"
                    )
                project = ProjectRoot.of(peer, None)
                peer_before, _ = probe_identity(
                    project, self.binary, system=self.system, cached=False
                )
                l_base, l_code, peer_id = prepare_code_index(
                    project, self.binary, lease, cache=self._cache, system=self.system
                )
                left_pair = (l_base, l_code)
                worktree_before, _ = self._identity()
                right_pair = self.current(worktree_before)
            else:
                args: tuple[str | None, str | None, str | None]
                if mode == ImpactMode.MR:
                    args = (base, target, None)
                elif mode == ImpactMode.BRANCH and not target:
                    args = (base, None, None)
                elif mode == ImpactMode.VERSION and not target:
                    args = (None, None, base)
                elif mode in (ImpactMode.LOCAL, ImpactMode.DEPENDENCY) and not base and not target:
                    args = (None, None, None)
                else:
                    raise ValueError("invalid graph comparison mode or revisions")
                pair = lease.enter_context(self._pair(mode, *args))
                metadata = pair.metadata
                metadata.update(
                    base_revision=pair.before.revision, target_revision=pair.after.revision
                )
                checked_at = pair.checked_at
            if mode in (_SNAPSHOT, _REPOSITORY):
                a, b = (
                    lease.enter_context(open_code_store(bp, cp))
                    for bp, cp in (left_pair, right_pair)
                )
            else:
                a, b = pair.before.db, pair.after.db
            result = compare(a, b, kinds, paths)
            if mode == _REPOSITORY:
                peer_now, _ = probe_identity(project, self.binary, system=self.system, cached=False)
                worktree_now, checked_at = self._identity()
                if (
                    peer_before != peer_now
                    or worktree_before != worktree_now
                    or (peer_id.contract, peer_id.source) != (peer_now.contract, peer_now.source)
                ):
                    raise ValueError("worktree changed during the comparison")
                self._issue(*left_pair, self._handle(*left_pair))
            checked = {"freshness_checked_at": checked_at} if checked_at is not None else {}
            return (
                result
                | metadata
                | checked
                | {
                    "mode": mode,
                    "base": base
                    if mode == _SNAPSHOT
                    else (
                        self._handle(*left_pair)
                        if mode == _REPOSITORY
                        else self._handle(pair.before.path, pair.before.code_path)
                    ),
                    "target": target
                    if mode == _SNAPSHOT
                    else (
                        self._handle(*right_pair)
                        if mode == _REPOSITORY
                        else self._handle(pair.after.path, pair.after.code_path)
                    ),
                }
            )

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
        with self._pair(mode, target, head, commit) as pair:
            diff, sides = pair.diff, pair.metadata
            before_db, after_db = pair.before.db, pair.after.db
            changes = tuple(
                change
                for change in diff.changes
                if not changed_file or changed_file in (change.before_path, change.after_path)
            )
            if changed_file and not changes:
                raise ValueError("the file is not in this comparison")
            rows: list[Row] = []
            continued = continued_definitions(before_db, after_db, changes)
            bindings = _binding_changes(before_db, after_db, changes)
            for side, entry, extra, edges in zip(
                (_BEFORE, "after"), (pair.before, pair.after), continued, bindings, strict=True
            ):
                revision, path, db = entry.revision, entry.path, entry.db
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
                for item in row_iter(result["items"]):
                    if isinstance(diff, DependencyImpact):
                        origins = (
                            diff.before_provenance if side == _BEFORE else diff.after_provenance
                        )
                        item = _qualified(origins, item)
                    symbol = record_object(item["symbol"])
                    if symbol.get("is_test") is True:
                        tests.add(text_arg(symbol, "id"))
                    rows.append({"side": side, **item})
                sides[side] = {
                    "revision": revision,
                    "source_digest": identity.source,
                    "snapshot": self._handle(path, entry.code_path),
                    "code_source_available": self._active is not None and path == self._active[1],
                    "coverage": result["coverage"],
                    "gaps": result["gaps"],
                    "affected_tests": len(tests),
                }
            if not tests_only:
                rows.sort(key=lambda item: record_object(item["symbol"]).get("is_test") is not True)
                rows.extend(
                    {
                        "role": "file",
                        "status": change.status,
                        "before": change.before_path,
                        "after": change.after_path,
                    }
                    for change in changes
                )
            checked = (
                {"freshness_checked_at": pair.checked_at} if pair.checked_at is not None else {}
            )
            return {"mode": mode, "files": len(changes), "items": rows, **sides, **checked}
