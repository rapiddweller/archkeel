# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Derive a draft marker-6 contract from an admitted Discovery snapshot (AD-3422, work package F1).

The input is the snapshot that `archkeel explore --discovery` already published: this module reads
it through the Shared Query store and collects nothing.

Observed use is never authorization. The draft DOCUMENTS hold the intent skeleton only: one node for
the repository and one for each component directory, with `TODO` responsibilities and no
`decided_by`. They hold no `requires`, no `provides` and no operation, so the Core reads no grant
from them: an import across components is a violation until a person writes the grant. The
proposals live in the sidecar `.archkeel.draft.json`, a file that the Core never reads.

The sidecar lists:
* a proposed grant for each resolved import across two components, with its source lines;
* a proposed operation only when the snapshot proves it: the import states a complete route
  (`route_complete`) that ends in one public function that the snapshot defines. A name match is
  no proof;
* each gap by component and cause: an import with no owner, an unresolved import, a name whose
  route the collector does not prove, a component with no module in the snapshot.

The writer part of this module is `_nodes`, `sidecar` and `write_draft`. It writes the grammar of
the node as JSON, checks it against the frozen schema and refuses to write an invalid draft. The
typed writer of S4 replaces that part; the reader of the snapshot stays.
"""

from __future__ import annotations

import hashlib
import json
import re
import sqlite3
from collections import defaultdict
from dataclasses import dataclass, field
from pathlib import Path

from archkeel.explorer_queries import query
from archkeel.explorer_store import SnapshotIdentity, open_snapshot

from .core_schema import check_node6
from .init_areas import Layout, NothingToDraft
from .init_draft import Draft, File, _detect, write_missing

NODE = ".archkeel.json"
SIDECAR = ".archkeel.draft.json"
_MARKER = "archkeel-contract-6"
_OPEN = "TODO"
_SLUG = re.compile(r"[a-z0-9][a-z0-9_-]*")
Row = dict[str, object]


class SnapshotRefused(ValueError):
    """The snapshot cannot give a draft: it is incomplete, not a Discovery snapshot, or stale."""


@dataclass(frozen=True)
class Component:
    """One proposed component: its id and its directory below the repository."""

    id: str
    directory: str

    def owns(self, path: str) -> bool:
        """The v6 grammar owns by directory: a file belongs to the folder that holds it."""
        return path.startswith(self.directory + "/")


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


@dataclass
class Derived:
    """The documents by path, the proposals of the sidecar, and what the facts left open."""

    nodes: dict[str, Row] = field(default_factory=dict)
    edges: list[Edge] = field(default_factory=list)
    operations: list[Operation] = field(default_factory=list)
    gaps: list[Gap] = field(default_factory=list)
    snapshot: Row = field(default_factory=dict)
    namespace: str = ""
    language: str = ""

    def gap_counts(self) -> dict[str, dict[str, int]]:
        """The number of gaps for each component and cause."""
        counts: dict[str, dict[str, int]] = defaultdict(lambda: defaultdict(int))
        for gap in self.gaps:
            counts[gap.component][gap.cause] += 1
        return {name: dict(sorted(causes.items())) for name, causes in sorted(counts.items())}


def components_of(layout: Layout) -> tuple[Component, ...]:
    """The components of a Cargo workspace layout, each with the folder of its crate."""
    if layout.language != "rust" or len(layout.crates) != len(layout.parts):
        raise NothingToDraft(
            "a draft from Discovery supports a Cargo workspace now; "
            f"the layout is {layout.language}. TypeScript waits for its published facts (#2491)"
        )
    found = []
    for part, crate in zip(layout.parts, layout.crates, strict=True):
        identifier = part.label.replace("_", "-").lower()
        if not _SLUG.fullmatch(identifier):
            raise NothingToDraft(f"the crate label {part.label!r} is no component id")
        found.append(Component(identifier, crate))
    ids = [item.id for item in found]
    if layout.namespace.replace("_", "-").lower() in ids:
        raise NothingToDraft("the repository id equals a component id; rename a crate")
    return tuple(found)


def _owner(components: tuple[Component, ...], path: str) -> str | None:
    """The component whose folder holds the file; the deepest folder wins."""
    holders = [item for item in components if item.owns(path)]
    return max(holders, key=lambda item: len(item.directory)).id if holders else None


def _object(value: object) -> Row:
    return value if isinstance(value, dict) else {}


def _body(text: str) -> Row:
    return _object(json.loads(text))


def _places(body: Row) -> tuple[str, ...]:
    evidence = body.get("evidence")
    found = []
    for item in evidence if isinstance(evidence, list) else []:
        place = _object(item)
        if isinstance(place.get("path"), str) and isinstance(place.get("line"), int):
            found.append(f"{place['path']}:{place['line']}")
    return tuple(found)


def _stale(rows: list[tuple[str, str]], repo: Path) -> None:
    """Refuse a snapshot whose source files differ from the tree: the draft would name old facts."""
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
            f"source files differ (first: {changed[0]}); run `archkeel explore --discovery` again"
        )


def _layout_of(repo: Path, paths: set[str]) -> Layout:
    """The one language area whose crate folders hold the modules of the snapshot."""
    found = [
        area.layout
        for area in _detect(repo, observed=True)
        if any(path.startswith(crate + "/") for path in paths for crate in area.layout.crates)
    ]
    if len(found) != 1:
        raise NothingToDraft(
            f"the snapshot matches {len(found)} Cargo workspaces of {repo}; it must match one"
        )
    return found[0]


def derive(snapshot: Path, repo: Path) -> Derived:
    """Derive the draft from a published Discovery snapshot of `repo`; the snapshot is read only."""
    try:
        with open_snapshot(snapshot) as db:
            tables = {row[0] for row in db.execute("SELECT name FROM sqlite_schema")}
            if "declared_node" in tables:
                raise SnapshotRefused("a target snapshot holds no source facts")
            identity = _identity(db)
            overview = query(snapshot, repo, "overview", {}).get("identity")
            _stale(
                [
                    (row["path"], row["digest"])
                    for row in db.execute(
                        "SELECT DISTINCT path,digest FROM location WHERE digest IS NOT NULL"
                    )
                ],
                repo,
            )
            paths = {
                str(row["name"]): str(_body(row["body"]).get("path"))
                for row in db.execute("SELECT name,body FROM element WHERE kind='module'")
            }
            layout = _layout_of(repo, set(paths.values()))
            result = _derive(db, components_of(layout), paths)
    except (ValueError, sqlite3.Error) as error:
        if isinstance(error, SnapshotRefused | NothingToDraft):
            raise
        raise SnapshotRefused(f"{snapshot}: {error}") from error
    result.language, result.namespace = layout.language, layout.namespace
    result.snapshot = {
        "id": snapshot.stem,
        "revision": identity.revision,
        "contract": identity.contract,
        "source": identity.source,
        "measured": overview,
    }
    result.nodes = _nodes(layout)
    return result


def _identity(db: sqlite3.Connection) -> SnapshotIdentity:
    row = db.execute("SELECT revision,contract,source FROM snapshot WHERE complete=1").fetchone()
    if row is None:
        raise SnapshotRefused("the snapshot is not complete")
    return SnapshotIdentity(row["revision"], row["contract"], row["source"])


def _derive(
    db: sqlite3.Connection, components: tuple[Component, ...], paths: dict[str, str]
) -> Derived:
    result = Derived()
    owners = {name: _owner(components, path) for name, path in paths.items()}
    for item in components:
        if item.id not in owners.values():
            result.gaps.append(Gap(item.id, "no_source_evidence", item.directory))
    functions: dict[str, tuple[str | None, str]] = {}
    for row in db.execute("SELECT name,body FROM element WHERE kind='function'"):
        body = _body(row["body"])
        public = _object(body.get("visibility_detail")).get("kind") == "public"
        if public and not body.get("lexical_parent_id"):
            module = str(body.get("module"))
            functions[str(row["name"])] = (
                owners.get(module),
                f"{module}:{body.get('display_name')}",
            )
    edges: dict[tuple[str, str], set[str]] = defaultdict(set)
    consumers: dict[tuple[str, str], set[str]] = defaultdict(set)
    for row in db.execute("SELECT body FROM relation WHERE kind='import_site'"):
        body = _body(row["body"])
        resolution = body.get("resolution")
        if resolution in {"external", "builtin"}:
            continue
        source, target = str(body.get("source_module")), str(body.get("target_module"))
        consumer, provider = owners.get(source), owners.get(target)
        if consumer is None:
            result.gaps.append(Gap("(no owner)", "unowned_module", source))
            continue
        if resolution != "local":
            result.gaps.append(Gap(consumer, "unresolved_import", str(body.get("specifier"))))
            continue
        if provider is None:
            result.gaps.append(Gap(consumer, "unowned_module", target))
            continue
        if provider == consumer:
            continue
        edges[(consumer, provider)].update(_places(body))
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
            result.gaps.append(Gap(consumer, "route_not_proven", f"{provider}:{symbol}"))
    result.edges = [
        Edge(consumer, provider, tuple(sorted(places)))
        for (consumer, provider), places in sorted(edges.items())
    ]
    result.operations = [
        Operation(provider, binding, tuple(sorted(users)))
        for (provider, binding), users in sorted(consumers.items())
    ]
    result.gaps = sorted(set(result.gaps), key=lambda gap: (gap.component, gap.cause, gap.subject))
    return result


def _nodes(layout: Layout) -> dict[str, Row]:
    """The documents: the intent skeleton. Nothing observed enters them."""
    components = components_of(layout)
    nodes: dict[str, Row] = {
        NODE: {
            "schema": _MARKER,
            "id": layout.namespace.replace("_", "-").lower(),
            "responsibilities": [_OPEN],
            "scan": {
                "language": layout.language,
                "roots": list(layout.roots),
                "namespace": layout.namespace,
            },
        }
    }
    for item in components:
        nodes[f"{item.directory}/{NODE}"] = {
            "schema": _MARKER,
            "id": item.id,
            "responsibilities": [_OPEN],
        }
    return nodes


def sidecar(derived: Derived) -> Row:
    """The facts behind the draft. The Core never reads this file; no entry is a decision."""
    return {
        "schema": "archkeel-draft-1",
        "snapshot": derived.snapshot,
        "documents": "intent skeleton only: no requires, no provides, no operation",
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
                    {g.subject for g in derived.gaps if (g.component, g.cause) == (name, cause)}
                )
                for cause in causes
            }
            for name, causes in derived.gap_counts().items()
        },
    }


def write_draft(out: Path, derived: Derived) -> list[str]:
    """Check each document against the frozen schema, then write the draft into a folder where no
    document exists. Return the names written.

    Refuses when any target exists: a contract of the user is never replaced, not even in part."""
    for path, node in derived.nodes.items():
        check_node6(node, root=path == NODE)
    texts = {path: json.dumps(node, indent=2) + "\n" for path, node in derived.nodes.items()}
    texts[SIDECAR] = json.dumps(sidecar(derived), indent=2) + "\n"
    taken = sorted(path for path in texts if (out / path).exists())
    if taken:
        raise FileExistsError(f"{out} holds {', '.join(taken)} already; init replaces none")
    plan = Draft(
        tuple(File(path, text) for path, text in sorted(texts.items())),
        derived.language,
        derived.namespace,
        tuple(sorted(path for path in derived.nodes)),
    )
    return write_missing(out, plan)
