# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Draft a marker-6 contract from admitted facts (AD-3422, work package F1), in two steps.

Step 1, `archkeel init --out FOLDER [--area FOLDER]`: the skeleton. It reads the folder layout (the
one detector of `init_areas`) and writes the intent skeleton: one node for the repository and one
for each component folder, with `TODO` responsibilities and no `decided_by`. The documents hold no
`requires`, no `provides` and no operation, so the Core reads no grant from them. A person adopts
the skeleton as the contract and runs `archkeel explore`.

Step 2, `archkeel init --from-snapshot SNAPSHOT --out FOLDER`: the proposals. The snapshot is the
published result of that run. It collects nothing. The Core attributed each module to its
component in that run, and this module reads that owner from the rows: it keeps no ownership rule
of its own. It writes the sidecar `.archkeel.draft.json`, a file that the Core never reads:
* a proposed grant for each resolved import across two components, with its source lines;
* a proposed operation only when the snapshot proves it: the import states a complete route
  (`route_complete`) that ends in one public function that the snapshot defines. A name match is
  no proof;
* each gap by component and cause: an import with no owner, an unresolved import, a name whose
  route the collector does not prove, a component with no module in the snapshot.

Observed use is never authorization: a proposal becomes a grant only when a person writes it.

`create_contract` writes `archkeel.toml` and delegates all contract node writes to the Core's
typed Contract Writer (`run_edit`), rolling back partial files on any failure. `derive` and
`write_sidecar` read a completed Verification snapshot and write `.archkeel.draft.json`.
"""

from __future__ import annotations

import hashlib
import json
import re
import sqlite3
from collections import Counter, defaultdict
from dataclasses import dataclass, field, replace
from pathlib import Path

from archkeel.explorer.query.dispatch import query
from archkeel.explorer.records.rows import (
    ArtifactKind,
    ImportResolution,
    import_resolution,
    read_artifact,
)
from archkeel.explorer.snapshot.store import SnapshotIdentity, open_snapshot

from ..exchange.core_binary import locate_core
from ..exchange.core_binding import CONTRACT_FILE
from ..exchange.core_contract import run_edit
from ..exchange.core_json import CoreError
from ..git.repository import tracked_and_unignored, tracked_at
from .init_areas import Layout, NothingToDraft
from .init_draft import CONFIG, DOCUMENT, File, _detect, write_missing

NODE = CONTRACT_FILE
SIDECAR = ".archkeel.draft.json"
_OPEN = "TODO"
_SLUG = re.compile(r"[a-z0-9][a-z0-9_-]*")


class SnapshotRefused(ValueError):
    """The snapshot cannot give proposals: incomplete, no Core owner, or stale."""


@dataclass(frozen=True)
class Gap:
    """What the facts leave open. The draft states no intent for it."""

    component: str
    cause: str
    subject: str


@dataclass(frozen=True)
class Edge:
    """A resolved import of one component into another: one proposed grant."""

    consumer: str
    provider: str
    evidence: tuple[str, ...]


@dataclass(frozen=True)
class Operation:
    """An operation of the provider that the snapshot proves, with the consumers that import it."""

    provider: str
    binding: str
    consumers: tuple[str, ...]


@dataclass(frozen=True)
class Derived:
    """The proposals of the sidecar and what the facts left open."""

    edges: list[Edge] = field(default_factory=list)
    operations: list[Operation] = field(default_factory=list)
    gaps: list[Gap] = field(default_factory=list)
    components: list[str] = field(default_factory=list)
    snapshot: dict[str, object] = field(default_factory=dict)

    def gap_counts(self) -> dict[str, dict[str, int]]:
        """The number of gaps for each component and cause."""
        counts: dict[str, dict[str, int]] = defaultdict(lambda: defaultdict(int))
        for gap in self.gaps:
            counts[gap.component][gap.cause] += 1
        return {name: dict(sorted(causes.items())) for name, causes in sorted(counts.items())}


@dataclass
class Skeleton:
    """What `init` creates: the scan configuration, the root, and one node per component folder."""

    config: str
    root_id: str
    components: list[tuple[str, str]]
    language: str
    namespace: str


def _area(repo: Path, area: str | None) -> Layout:
    """The one Rust or Python area layout: the named folder, or the only area of the repository."""
    areas = _detect(repo)
    found = [item for item in areas if area is None or item.folder == area]
    if len(found) != 1:
        folders = ", ".join(item.folder for item in areas)
        raise NothingToDraft(
            f"the repository has {len(areas)} language areas ({folders}); name one with --area"
        )
    return found[0].layout


def _slug_id(label: str) -> str:
    return label.strip("_").replace("_", "-").lower()


def _unique_ids(root_id: str, components: list[tuple[str, str]]) -> list[tuple[str, str]]:
    """A component whose id the root or another component also has takes its path as id.

    The directory is unique, so `pkg/a/core` and `pkg/b/core` become `pkg-a-core` and `pkg-b-core`.
    A component with a free id keeps it, so the ids stay stable when a folder is added elsewhere.
    """
    taken = Counter([root_id, *(identifier for _, identifier in components)])
    result = []
    for directory, identifier in components:
        if taken[identifier] > 1:
            identifier = _slug_id(directory.replace("/", "-"))
            if not _SLUG.fullmatch(identifier):
                raise NothingToDraft(
                    f"the folder {directory!r} shares its id with another node and its path "
                    "is no component id; rename one of the folders"
                )
        result.append((directory, identifier))
    ids = [root_id, *(identifier for _, identifier in result)]
    clash = sorted(name for name, count in Counter(ids).items() if count > 1)
    if clash:
        raise NothingToDraft(f"two nodes share the id {clash[0]!r}; rename one of the folders")
    return result


def skeleton(repo: Path, area: str | None) -> Skeleton:
    """The intent skeleton of the layout of `repo`: no snapshot, no observed use."""
    layout = _area(repo, area)
    if layout.language not in {"rust", "python"}:
        raise NothingToDraft(
            f"init cannot draft this {layout.language} layout. "
            "For TypeScript or Dart, run `archkeel studio --discovery` without drafting. "
            f"Guide: {DOCUMENT}"
        )
    if layout.language == "rust" and (
        len(layout.crates) != len(layout.parts) or not all(part.directory for part in layout.parts)
    ):
        raise NothingToDraft(
            "a Rust draft supports a Cargo workspace with two or more crates; "
            "single-crate layouts are not supported yet"
        )
    roots = ", ".join(json.dumps(root, ensure_ascii=False) for root in layout.roots)
    config = (
        f'[scan]\nlanguage = "{layout.language}"\nnamespace = "{layout.namespace}"\n'
        f"roots = [{roots}]\n{layout.extra}"
    )
    components: list[tuple[str, str]] = []
    for part in layout.parts:
        if not part.directory:
            continue
        identifier = _slug_id(part.label)
        if not _SLUG.fullmatch(identifier):
            raise NothingToDraft(f"the component label {part.label!r} is no component id")
        components.append((part.directory, identifier))
    raw_root = layout.namespace or layout.root_name or repo.name
    root_id = _slug_id(raw_root)
    if not _SLUG.fullmatch(root_id):
        raise NothingToDraft(f"the root label {raw_root!r} is no component id")
    dirs = [directory for directory, _ in components]
    if len(set(dirs)) != len(dirs):
        raise NothingToDraft("two components share one directory")
    components = _unique_ids(root_id, components)
    return Skeleton(config, root_id, components, layout.language, layout.namespace)


def _object(value: object) -> dict[str, object]:
    return value if isinstance(value, dict) else {}


def _body(text: str) -> dict[str, object]:
    return _object(json.loads(text))


def _stale(db: sqlite3.Connection, repo: Path, paths: set[str], head: object) -> None:
    """Refuse a snapshot that no longer matches the tree: a source file changed or was added."""
    rows = [
        (row["path"], row["digest"])
        for row in db.execute("SELECT path, digest FROM source_file WHERE digest IS NOT NULL")
    ]
    missing = paths - {name for name, _ in rows}
    if missing:
        raise SnapshotRefused(
            f"the snapshot has no source digest for {min(missing)}; run `archkeel explore` again"
        )
    changed = []
    for name, digest in rows:
        try:
            with (repo / name).open("rb") as stream:
                now = hashlib.file_digest(stream, "sha256").hexdigest()
        except OSError:
            now = "missing"
        if now != digest:
            changed.append(name)
    if changed:
        raise SnapshotRefused(
            f"the snapshot does not match the tree of {repo}: {len(changed)} of {len(rows)} "
            f"source files differ (first: {changed[0]}); run `archkeel explore` again"
        )
    # A file that the snapshot does not hold is added when it is new since the commit of the
    # measurement. An older file may be a test source that the scan left out.
    known = tracked_at(repo, head) if isinstance(head, str) else set()
    # A new file of a scanned language below a scanned top folder counts, also in a new folder:
    # a new crate adds a component that the snapshot does not know.
    tops = {Path(path).parts[0] for path in paths}
    suffixes = {Path(path).suffix for path in paths}
    added = sorted(
        file.as_posix()
        for file in tracked_and_unignored(repo, pathspec=("--", ".")) - known
        if file.as_posix() not in paths and file.parts[0] in tops and file.suffix in suffixes
    )
    if added:
        raise SnapshotRefused(
            f"the snapshot does not match the tree of {repo}: {len(added)} source files are "
            f"not in it (first: {added[0]}); run `archkeel explore` again"
        )


def derive(snapshot: Path, repo: Path) -> Derived:
    """Derive the proposals from the published verification snapshot of `repo`; read only."""
    try:
        with open_snapshot(snapshot) as db:
            # The artifact kind is the Core's metadata: a Target with the old `declared_node`
            # table is still a Target.
            if read_artifact(db)["kind"] is ArtifactKind.TARGET:
                raise SnapshotRefused("a target snapshot holds no source facts")
            row = db.execute(
                "SELECT built_at_head, decision_key, evidence_key "
                "FROM snapshot_meta WHERE complete=1"
            ).fetchone()
            if row is None:
                raise SnapshotRefused("the snapshot is not complete")
            identity = SnapshotIdentity(str(row[0] or ""), str(row[1]), str(row[2]))
            measured = query(snapshot, repo, "overview", {}).get("identity")
            result = _derive(db, repo, _object(measured).get("git_head"))
    except (ValueError, sqlite3.Error) as error:
        if isinstance(error, SnapshotRefused):
            raise
        raise SnapshotRefused(f"{snapshot}: {error}") from error
    return replace(
        result,
        snapshot={
            "id": snapshot.stem,
            "revision": identity.revision,
            "contract": identity.contract,
            "source": identity.source,
            "measured": measured,
        },
    )


def _derive(db: sqlite3.Connection, repo: Path, head: object) -> Derived:
    # The Core attributed each module to a component in the run that made the snapshot: the
    # parent of the module row is its owner. A module under `system` has none.
    names = {
        str(row["id"]): str(row["name"])
        for row in db.execute("SELECT id,name FROM element WHERE kind='component'")
    }
    if not names:
        raise SnapshotRefused(
            "the snapshot has no Core-attributed owner (a Discovery snapshot has none): adopt the "
            "skeleton as the contract, run `archkeel explore`, and use that snapshot"
        )
    modules = {
        str(row["name"]): (names.get(str(row["parent"])), str(row["path"]))
        for row in db.execute("SELECT name,parent,path FROM element WHERE kind='module'")
    }
    _stale(db, repo, {path for _, path in modules.values()}, head)
    components = sorted(names.values())
    gaps: list[Gap] = []
    owned = {owner for owner, _ in modules.values()}
    for name in components:
        if name not in owned:
            gaps.append(Gap(name, "no_source_evidence", name))
    functions: dict[str, tuple[str | None, str]] = {}
    for row in db.execute("SELECT name,body FROM element WHERE kind='function'"):
        body = _body(row["body"])
        public = _object(body.get("visibility_detail")).get("kind") == "public"
        if public and not body.get("lexical_parent_id"):
            module = str(body.get("module"))
            owner = modules.get(module, (None, ""))[0]
            functions[str(row["name"])] = (owner, f"{module}:{body.get('display_name')}")
    edges: dict[tuple[str, str], set[str]] = defaultdict(set)
    consumers: dict[tuple[str, str], set[str]] = defaultdict(set)
    places_by_rel: dict[str, list[str]] = defaultdict(list)
    for rel_id, path, line in db.execute(
        "SELECT re.relation_id, sf.path, l.line FROM relation_evidence re "
        "JOIN relation r ON r.id=re.relation_id "
        "JOIN location l ON l.loc_id=re.loc_id "
        "JOIN source_file sf ON sf.file_id=l.file_id "
        "WHERE r.kind='import_site' ORDER BY re.relation_id, re.seq"
    ):
        places_by_rel[str(rel_id)].append(f"{path}:{line}")
    for row in db.execute("SELECT id, resolution, body FROM relation WHERE kind='import_site'"):
        body = _body(row["body"])
        resolution = import_resolution(row["resolution"])
        if resolution in {ImportResolution.EXTERNAL, ImportResolution.BUILTIN}:
            continue
        source, target = str(body.get("source_module")), str(body.get("target_module"))
        consumer, provider = modules.get(source, (None, ""))[0], modules.get(target, (None, ""))[0]
        if consumer is None:
            gaps.append(Gap("(no owner)", "unowned_module", source))
            continue
        if resolution is not ImportResolution.LOCAL:
            gaps.append(Gap(consumer, "unresolved_import", str(body.get("specifier"))))
            continue
        if provider is None:
            gaps.append(Gap(consumer, "unowned_module", target))
            continue
        if provider == consumer:
            continue
        edges[(consumer, provider)].update(places_by_rel.get(str(row["id"]), ()))
        symbol, chain = body.get("symbol"), body.get("reexport_chain")
        if not isinstance(symbol, str):
            continue
        # The route is proven only when the collector says so and the last hop is a public
        # function of the provider that the snapshot defines. A name match proves nothing.
        last = chain[-1] if isinstance(chain, list) and chain else None
        found = functions.get(str(last))
        if body.get("route_complete") is True and found is not None and found[0] == provider:
            consumers[(provider, found[1])].add(consumer)
        else:
            gaps.append(Gap(consumer, "route_not_proven", f"{provider}:{symbol}"))
    return Derived(
        edges=[
            Edge(consumer, provider, tuple(sorted(places)))
            for (consumer, provider), places in sorted(edges.items())
        ],
        operations=[
            Operation(provider, binding, tuple(sorted(users)))
            for (provider, binding), users in sorted(consumers.items())
        ],
        gaps=sorted(set(gaps), key=lambda gap: (gap.component, gap.cause, gap.subject)),
        components=components,
    )


def sidecar(derived: Derived) -> dict[str, object]:
    """The facts behind the draft. The Core never reads this file; no entry is a decision."""
    return {
        "schema": "archkeel-draft-1",
        "snapshot": derived.snapshot,
        "components": derived.components,
        "proposed_grants": [
            {
                "status": "proposed",
                "consumer": edge.consumer,
                "provider": edge.provider,
                "evidence": list(edge.evidence),
            }
            for edge in derived.edges
        ],
        "proposed_operations": [
            {
                "status": "proposed",
                "provider": operation.provider,
                "binding": operation.binding,
                "consumers": list(operation.consumers),
            }
            for operation in derived.operations
        ],
        "needs_human_decision": ["decided_by", "rationale", "responsibilities", "grants"],
        "gaps": {
            name: {
                cause: sorted(
                    g.subject for g in derived.gaps if (g.component, g.cause) == (name, cause)
                )
                for cause in causes
            }
            for name, causes in derived.gap_counts().items()
        },
    }


def _rollback_created(out: Path, created: list[str], preexisting_dirs: set[Path]) -> list[str]:
    """Remove files and newly created empty directories written before a failed init step."""
    root = out.resolve()
    remaining: list[str] = []
    for rel in reversed(created):
        target = (out / rel).resolve()
        if not target.is_relative_to(root):
            remaining.append(rel)
            continue
        try:
            target.unlink(missing_ok=True)
        except OSError:
            remaining.append(rel)
            continue
        parent = target.parent
        while parent != root and parent.is_relative_to(root) and parent not in preexisting_dirs:
            try:
                parent.rmdir()
            except OSError:
                break
            parent = parent.parent
    return list(reversed(remaining))


def create_contract(out: Path, plan: Skeleton) -> list[str]:
    """Create `archkeel.toml` and the contract through the Core's one writer; replace nothing.

    Preflights all target paths (config, root node, and every child node) before writing anything,
    and rolls back created files if a mid-sequence writer edit fails.
    The writer writes draft intent and authorizes nothing: the review of the revision does.
    """
    targets = [CONFIG, NODE, *(f"{directory}/{NODE}" for directory, _ in plan.components)]
    taken = sorted(name for name in targets if (out / name).exists() or (out / name).is_symlink())
    if taken:
        raise FileExistsError(f"{out} holds {', '.join(taken)} already; init replaces none")
    root = out.resolve()
    preexisting_dirs: set[Path] = {root}
    for rel in targets:
        parent = (out / rel).parent.resolve()
        while parent != root and parent.is_relative_to(root):
            if parent.exists():
                preexisting_dirs.add(parent)
            parent = parent.parent
    binary = locate_core()
    files: list[str] = []
    edits: list[dict[str, object]] = [
        {"op": "init_contract", "id": plan.root_id, "responsibilities": [_OPEN]},
    ]
    edits += [
        {
            "op": "add_component",
            "directory": directory,
            "id": identifier,
            "responsibilities": [_OPEN],
        }
        for directory, identifier in plan.components
    ]
    try:
        files.extend(write_missing(out, (File(CONFIG, plan.config),)))
        revision = "none"
        for edit in edits:
            result = run_edit(out, binary, revision, edit)
            for written in result.files:
                if written not in files:
                    files.append(written)
            if not result.applied or result.revision is None:
                pending, files = files, []
                leftover = _rollback_created(out, pending, preexisting_dirs)
                hint = (
                    "; could not remove partial files: " + ", ".join(leftover)
                    if leftover
                    else "; rolled back partial files"
                )
                raise CoreError(f"the writer refused {edit['op']}: {result.message}{hint}")
            revision = result.revision
    except BaseException:
        if files:
            _rollback_created(out, files, preexisting_dirs)
        raise
    return files


def write_sidecar(out: Path, derived: Derived) -> list[str]:
    """Write the sidecar into `out`; the skeleton that may be there stays."""
    if (out / SIDECAR).exists():
        raise FileExistsError(f"{out} holds {SIDECAR} already; init replaces none")
    return write_missing(out, (File(SIDECAR, json.dumps(sidecar(derived), indent=2) + "\n"),))
