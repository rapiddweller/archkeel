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

import json
import sqlite3
from collections import defaultdict
from dataclasses import dataclass, field, replace
from pathlib import Path

from archkeel.explorer.publish.current_store import check_store_identity
from archkeel.explorer.query.dispatch import query
from archkeel.explorer.records.rows import (
    ArtifactKind,
    DiscoveryFacts,
    ImportResolution,
    read_artifact,
    read_discovery_facts,
)
from archkeel.explorer.snapshot.store import open_snapshot, read_snapshot_context

from ..exchange.core_binary import locate_core
from ..exchange.core_binding import CONTRACT_FILE
from ..explorer.draft.plan import (
    Draft,
    NothingToDraft,
    scan_config,
    slug_id,
    unique_ids,
    valid_id,
)
from ..explorer.draft.write import write_draft
from .init_areas import Layout
from .init_cargo import UnsupportedRootCargo
from .init_draft import DOCUMENT, File, _detect, write_missing

NODE = CONTRACT_FILE
SIDECAR = ".archkeel.draft.json"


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


class NeedsScan(NothingToDraft):
    """The manifests name no components here. A scan can measure the folders."""


def _area(repo: Path, area: str | None) -> Layout:
    """The one Rust or Python area layout: the named folder, or the only area of the repository."""
    try:
        areas = _detect(repo)
    except UnsupportedRootCargo:
        raise
    except NothingToDraft as error:
        if area is None:
            raise NeedsScan(str(error)) from error
        raise
    found = [item for item in areas if area is None or item.folder == area]
    if len(found) != 1:
        folders = ", ".join(item.folder for item in areas)
        raise NothingToDraft(
            f"the repository has {len(areas)} language areas ({folders}); name one with --area"
        )
    return found[0].layout


def skeleton(repo: Path, area: str | None) -> Draft:
    """The intent skeleton of the layout of `repo`: no snapshot, no observed use."""
    layout = _area(repo, area)
    if layout.language not in {"rust", "python"}:
        raise (NeedsScan if area is None else NothingToDraft)(
            f"with --area, init drafts Python and Rust areas only, not {layout.language}. "
            f"Run `archkeel studio --discovery` to inspect this area. Guide: {DOCUMENT}"
        )
    if layout.language == "rust" and (
        len(layout.crates) != len(layout.parts) or not all(part.directory for part in layout.parts)
    ):
        raise (NeedsScan if area is None else NothingToDraft)(
            "with --area, a Rust draft supports a Cargo workspace with two or more crates"
        )
    config = scan_config(layout.language, layout.namespace, layout.roots, layout.extra)
    components: list[tuple[str, str]] = []
    for part in layout.parts:
        if not part.directory:
            continue
        identifier = slug_id(part.label)
        if not valid_id(identifier):
            raise NothingToDraft(f"the component label {part.label!r} is no component id")
        components.append((part.directory, identifier))
    raw_root = layout.namespace or layout.root_name or repo.name
    root_id = slug_id(raw_root)
    if not valid_id(root_id):
        raise NothingToDraft(f"the root label {raw_root!r} is no component id")
    dirs = [directory for directory, _ in components]
    if len(set(dirs)) != len(dirs):
        raise NothingToDraft("two components share one directory")
    return Draft(config, root_id, unique_ids(root_id, components))


def derive(snapshot: Path, repo: Path) -> Derived:
    """Derive the proposals from the published verification snapshot of `repo`; read only."""
    try:
        with open_snapshot(snapshot) as db:
            # The artifact kind is the Core's metadata: a Target with the old `declared_node`
            # table is still a Target.
            if read_artifact(db)["kind"] is ArtifactKind.TARGET:
                raise SnapshotRefused("a target snapshot holds no source facts")
            context = read_snapshot_context(db)
            if context is None:
                raise SnapshotRefused("the snapshot is not complete")
            identity = context.identity
            facts = read_discovery_facts(db)
            if not facts.components:
                raise SnapshotRefused(
                    "the snapshot has no Core-attributed owner (a Discovery snapshot has none): "
                    "adopt the skeleton, run `archkeel explore`, and use that snapshot"
                )
            if facts.missing_digest is not None:
                raise SnapshotRefused(
                    f"the snapshot has no source digest for {facts.missing_digest}"
                )
            current = check_store_identity(snapshot, repo, describe_changes=True)
            if current is None:
                raise SnapshotRefused(
                    "the snapshot is from another repository or cannot be checked"
                )
            changes = current.changed_inputs()
            if changes is not None:
                unit = "path" if changes.count == 1 else "paths"
                raise SnapshotRefused(
                    f"the snapshot does not match the tree of {repo}: "
                    f"{changes.count} changed {unit} (first: {changes.first_path}). "
                    "Run `archkeel explore` again"
                )
            if current.identity() != identity:
                reason = (
                    "Git HEAD changed"
                    if current.identity().revision != identity.revision
                    else "the scan identity changed"
                )
                raise SnapshotRefused(
                    f"{reason} with 0 changed paths. Run `archkeel explore` again"
                )
            measured = query(snapshot, repo, "overview", {}).get("identity")
            result = _derive(facts)
    except (OSError, ValueError, sqlite3.Error) as error:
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


def _derive(facts: DiscoveryFacts) -> Derived:
    components = list(facts.components)
    owned = set(facts.modules.values())
    gaps = [Gap(name, "no_source_evidence", name) for name in components if name not in owned]
    edges: dict[tuple[str, str], set[str]] = defaultdict(set)
    consumers: dict[tuple[str, str], set[str]] = defaultdict(set)
    for site in facts.imports:
        resolution = site.resolution
        if resolution in {ImportResolution.EXTERNAL, ImportResolution.BUILTIN}:
            continue
        consumer = facts.modules.get(site.source)
        if consumer is None:
            gaps.append(Gap("(no owner)", "unowned_module", site.source))
            continue
        if resolution is not ImportResolution.LOCAL:
            gaps.append(Gap(consumer, "unresolved_import", site.specifier))
            continue
        provider = facts.modules.get(site.target) if site.target is not None else None
        if provider is None:
            gaps.append(Gap(consumer, "unowned_module", site.target or site.specifier))
            continue
        if provider == consumer:
            continue
        edges[(consumer, provider)].update(site.evidence)
        if site.symbol is None:
            continue
        binding = (
            facts.functions.get(provider, {}).get(site.last_hop)
            if site.route_complete and site.last_hop is not None
            else None
        )
        if binding is not None:
            consumers[(provider, binding)].add(consumer)
        else:
            gaps.append(Gap(consumer, "route_not_proven", f"{provider}:{site.symbol}"))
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


def create_contract(out: Path, plan: Draft) -> list[str]:
    """Write the draft with the installed Core."""
    return write_draft(out, locate_core(), plan)[0]


def write_sidecar(out: Path, derived: Derived) -> list[str]:
    """Write the sidecar into `out`; the skeleton that may be there stays."""
    if (out / SIDECAR).exists():
        raise FileExistsError(f"{out} holds {SIDECAR} already; init replaces none")
    return write_missing(out, (File(SIDECAR, json.dumps(sidecar(derived), indent=2) + "\n"),))
