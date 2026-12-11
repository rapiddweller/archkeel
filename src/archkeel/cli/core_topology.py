# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Decode the optional topology display. It cannot supply a verdict or a scope proof."""

from collections import Counter
from collections.abc import Mapping
from dataclasses import dataclass
from enum import StrEnum
from typing import Final

from .core_evidence import Location, read_locations
from .core_json import CoreError, as_count, as_object, as_text

LIMITS: Final = {
    "components": 4096,
    "modules": 10_000,
    "edges": 20_000,
    "component_edges": 20_000,
    "evidence_per_edge": 5,
    "requires": 20_000,
    "layers": 4096,
}


class _Ownership(StrEnum):
    """Whether exactly one component owns a module."""

    OWNED = "owned"
    UNOWNED = "unowned"
    AMBIGUOUS = "ambiguous"


class _Resolution(StrEnum):
    """Whether an import resolved to a module, failed to resolve or is external."""

    RESOLVED = "resolved"
    UNRESOLVED = "unresolved"
    EXTERNAL = "external"
    BUILTIN = "builtin"


@dataclass(frozen=True, slots=True)
class Component:
    """A component of the contract as the topology lists it."""

    id: str
    name: str
    parent: str | None
    exact_modules: tuple[str, ...]
    planned: bool
    layer: str | None
    public: tuple[str, ...]
    responsibilities: tuple[str, ...]
    forbidden_responsibilities: tuple[str, ...]
    planned_public: tuple[str, ...]
    part: str | None = None


@dataclass(frozen=True, slots=True)
class _Module:
    """A scanned module, its path and its owning component."""

    name: str
    path: str
    component: str | None
    ownership: _Ownership
    language: str | None
    fact_id: str | None = None
    evidence_id: str | None = None
    part: str | None = None


@dataclass(frozen=True, slots=True)
class _Edge:
    """An import edge between two modules or two components, with its evidence and rules."""

    id: str
    source: str
    target: str
    resolution: _Resolution
    count: int
    evidence: tuple[Location, ...]
    evidence_total: int
    rules: tuple[str, ...]
    target_file: str | None = None
    part: str | None = None


@dataclass(frozen=True, slots=True)
class Require:
    """One declared `requires` entry and the observed imports that use it (AD-594)."""

    source: str
    target: str
    imports: int
    rationale: str
    through: tuple[str, ...]


@dataclass(frozen=True, slots=True)
class LayerOrder:
    """The layers of one `layer_order` rule, from the inner layer to the outer layer."""

    rule: str
    layers: tuple[str, ...]
    part: str | None = None


@dataclass(frozen=True, slots=True)
class TargetEvidence:
    """One original evidence reference and its optional safe location."""

    id: str
    part: str | None
    location: Location | None


@dataclass(frozen=True, slots=True)
class TargetHold:
    """An import whose target is unknown."""

    fact_id: str
    source: str
    part: str | None
    evidence: tuple[TargetEvidence, ...]
    evidence_total: int
    evidence_truncated: bool


@dataclass(frozen=True, slots=True)
class TargetHolds:
    """The bounded unknown-target imports."""

    items: tuple[TargetHold, ...]
    total: int
    truncated: bool


@dataclass(frozen=True, slots=True)
class Topology:
    """The topology part of a frame: components, modules and edges."""

    complete: bool
    truncated: bool
    gaps: tuple[str, ...]
    total: Mapping[str, int]
    components: tuple[Component, ...]
    modules: tuple[_Module, ...]
    edges: tuple[_Edge, ...]
    component_edges: tuple[_Edge, ...]
    requires: tuple[Require, ...]
    layers: tuple[LayerOrder, ...]
    target_holds: TargetHolds | None = None


def _bool(value: object) -> bool:
    if not isinstance(value, bool):
        raise CoreError("topology: expected a boolean")
    return value


def _optional(value: object) -> str | None:
    return None if value is None else as_text(value, "topology")


def _list(value: object, limit: int) -> list[object]:
    if not isinstance(value, list) or len(value) > limit:
        raise CoreError("topology: invalid or over-budget list")
    return value


def _strings(value: object) -> tuple[str, ...]:
    return tuple(as_text(item, "topology") for item in _list(value, 100_000))


def _component(value: object) -> Component:
    row = as_object(value, "topology.component")
    return Component(
        as_text(row["id"], "id"),
        as_text(row["name"], "name"),
        _optional(row["parent"]),
        _strings(row["exact_modules"]),
        _bool(row["planned"]),
        _optional(row["layer"]),
        _strings(row["public"]),
        _strings(row["responsibilities"]),
        _strings(row["forbidden_responsibilities"]),
        _strings(row["planned_public"]),
        _optional(row.get("part")),
    )


def _module(value: object) -> _Module:
    row = as_object(value, "topology.module")
    try:
        ownership = _Ownership(as_text(row["ownership"], "ownership"))
    except ValueError as error:
        raise CoreError("topology: unknown ownership") from error
    component = _optional(row["component"])
    if (ownership is _Ownership.OWNED) != (component is not None):
        raise CoreError("topology: ownership and component differ")
    return _Module(
        as_text(row["name"], "name"),
        as_text(row["path"], "path"),
        component,
        ownership,
        _optional(row["language"]),
        _optional(row.get("fact_id")),
        _optional(row.get("evidence_id")),
        as_text(row["part"], "topology.module.part") if "part" in row else None,
    )


def _edge(value: object, rules: Mapping[str, object]) -> _Edge:
    row = as_object(value, "topology.edge")
    try:
        resolution = _Resolution(as_text(row["resolution"], "resolution"))
    except ValueError as error:
        raise CoreError("topology: unknown resolution") from error
    evidence = []
    for item in _list(row["evidence"], LIMITS["evidence_per_edge"]):
        location = as_object(item, "topology.location")
        evidence.append(
            Location(
                as_text(location["path"], "path"),
                as_count(location["line"], "line"),
                _optional(location.get("evidence_id")),
            )
        )
    count = as_count(row["count"], "count")
    total = as_count(row["evidence_total"], "evidence_total")
    linked = _strings(row["rules"])
    if (
        count == 0
        or len(evidence) != min(total, LIMITS["evidence_per_edge"])
        or not set(linked) <= rules.keys()
    ):
        raise CoreError("topology: inconsistent edge counts or rule links")
    return _Edge(
        as_text(row["id"], "id"),
        as_text(row["source"], "source"),
        as_text(row["target"], "target"),
        resolution,
        count,
        tuple(evidence),
        total,
        linked,
        _optional(row.get("target_file")),
        as_text(row["part"], "topology.edge.part") if "part" in row else None,
    )


def _require(value: object) -> Require:
    row = as_object(value, "topology.require")
    return Require(
        as_text(row["source"], "source"),
        as_text(row["target"], "target"),
        as_count(row["imports"], "imports"),
        as_text(row["rationale"], "rationale"),
        _strings(row["through"]),
    )


def _layer_order(value: object) -> LayerOrder:
    # The rule is a rule of the contract. A frame that decides no rule can still state it.
    row = as_object(value, "topology.layer_order")
    part = row.get("part")
    return LayerOrder(
        as_text(row["rule"], "rule"),
        _strings(row["layers"]),
        as_text(part, "part") if part is not None else None,
    )


def _check_references(topology: "Topology") -> None:
    """Each edge end names a listed row. A list that the budget cut can omit the row.

    A local target without a module row names its file. Component edges name assigned components."""
    components = {item.id for item in topology.components}
    modules = {(item.part, item.name) for item in topology.modules}
    # The Core refuses a module name that two parts hold (DuplicateModule), so an edge of one part
    # may end in a module of another part by name alone. A frame that still holds a name twice
    # keeps each edge in its own part: a name held by two other parts has no single target.
    holders: dict[str, set[str | None]] = {}
    for holder, name in modules:
        holders.setdefault(name, set()).add(holder)
    qualified = any(part is not None for part, _ in modules)
    cut_components = topology.total["components"] > len(components)
    cut_modules = topology.total["modules"] > len(modules)
    for edge in topology.edges:
        local = edge.resolution is _Resolution.RESOLVED
        part = edge.part if qualified else None
        source_parts = holders.get(edge.source, set())
        if not cut_modules and (
            not source_parts
            or (part is not None and part not in source_parts and None not in source_parts)
        ):
            raise CoreError("topology: a module edge names no listed module")
        missing = (part, edge.target) not in modules
        if not cut_modules and local and not edge.target_file and missing:
            parts_of_target = holders.get(edge.target, set())
            if not parts_of_target:
                raise CoreError("topology: a module edge names no listed module")
            if len(parts_of_target) > 1:
                raise CoreError("topology: a module edge target is held by two parts")
    for edge in topology.component_edges:
        if not cut_components and (edge.source not in components or edge.target not in components):
            raise CoreError("topology: a component edge names no listed component")
    for require in topology.requires:
        if not cut_components and not {require.source, require.target} <= components:
            raise CoreError("topology: a requirement names no listed component")


def _target_holds(
    value: object, parts: set[str] | None, locations: Mapping[str, Location]
) -> TargetHolds | None:
    if value is None:
        return None
    row = as_object(value, "topology.target_holds")
    total = as_count(row["total"], "target_holds.total")
    truncated = _bool(row["truncated"])
    items = _list(row["items"], LIMITS["edges"])
    if (
        total < 1
        or len(items) != min(total, LIMITS["edges"])
        or truncated != (total > LIMITS["edges"])
    ):
        raise CoreError("topology: inconsistent target holds")
    observed: dict[str, set[str | None]] = {}
    for item in items:
        for evidence in _list(
            as_object(item, "target_hold")["evidence"], LIMITS["evidence_per_edge"]
        ):
            ref = as_object(evidence, "target evidence")
            observed.setdefault(as_text(ref["id"], "evidence.id"), set()).add(
                _optional(ref.get("part"))
            )
    holds = []
    for item in items:
        hold = as_object(item, "target_hold")
        part = _optional(hold.get("part"))
        if part is not None and (not part.strip() or parts is None or part not in parts):
            raise CoreError("topology: invalid target hold part")
        evidence_total = as_count(hold["evidence_total"], "target_hold.evidence_total")
        evidence_truncated = _bool(hold["evidence_truncated"])
        refs = _list(hold["evidence"], LIMITS["evidence_per_edge"])
        if len(refs) != min(evidence_total, LIMITS["evidence_per_edge"]) or evidence_truncated != (
            evidence_total > LIMITS["evidence_per_edge"]
        ):
            raise CoreError("topology: inconsistent target hold evidence")
        evidence_out: list[TargetEvidence] = []
        for value in refs:
            ref = as_object(value, "target evidence")
            identity = as_text(ref["id"], "evidence.id")
            ref_part = _optional(ref.get("part"))
            if not identity.strip() or (
                ref_part is not None
                and (not ref_part.strip() or parts is None or ref_part not in parts)
            ):
                raise CoreError("topology: invalid target evidence identity")
            location = (
                locations.get(identity)
                if part is not None and ref_part == part and observed[identity] == {part}
                else None
            )
            evidence_out.append(TargetEvidence(identity, ref_part, location))
        fact_id = as_text(hold["fact_id"], "target_hold.fact_id")
        source = as_text(hold["source"], "target_hold.source")
        if not fact_id.strip() or not source.strip():
            raise CoreError("topology: invalid target hold identity")
        holds.append(
            TargetHold(
                fact_id, source, part, tuple(evidence_out), evidence_total, evidence_truncated
            )
        )
    return TargetHolds(tuple(holds), total, truncated)


def _read_topology(
    value: object,
    scope: str,
    rules: Mapping[str, object],
    parts: set[str] | None,
    locations: Mapping[str, Location],
) -> Topology:
    """Read the topology part of a frame into typed values and fail closed."""

    row = as_object(value, "topology")
    if as_count(row["version"], "topology.version") != 1:
        raise CoreError("topology: unsupported version")
    budgets = as_object(row["budgets"], "topology.budgets")
    if budgets != LIMITS or any(isinstance(v, bool) for v in budgets.values()):
        raise CoreError("topology: unknown budgets")
    total = {
        key: as_count(value, key)
        for key, value in as_object(row["total"], "topology.total").items()
    }
    complete, truncated = _bool(row["complete"]), _bool(row["truncated"])
    gaps = _strings(row["gaps"])
    lists = {
        key: _list(row[key], LIMITS[key])
        for key in ("components", "modules", "edges", "component_edges", "requires", "layers")
    }
    if any(len(items) != min(total[key], LIMITS[key]) for key, items in lists.items()):
        raise CoreError("topology: inconsistent list counts")
    over = any(total[key] > limit for key, limit in LIMITS.items())
    if (
        truncated != over
        or complete != (not gaps and not truncated)
        or (scope != "complete" and scope not in gaps)
    ):
        raise CoreError("topology: inconsistent completeness")
    if row.get("target_holds") is not None and not gaps:
        raise CoreError("topology: target holds require an incomplete scope")
    topology = Topology(
        complete,
        truncated,
        gaps,
        total,
        tuple(_component(item) for item in lists["components"]),
        tuple(_module(item) for item in lists["modules"]),
        tuple(_edge(item, rules) for item in lists["edges"]),
        tuple(_edge(item, rules) for item in lists["component_edges"]),
        tuple(_require(item) for item in lists["requires"]),
        tuple(_layer_order(item) for item in lists["layers"]),
        _target_holds(row.get("target_holds"), parts, locations),
    )
    if any(module.part is not None for module in topology.modules):
        if parts is None or any(
            module.part is not None and module.part not in parts for module in topology.modules
        ):
            raise CoreError("topology: module part is missing or not a system part")
    all_edges = (*topology.edges, *topology.component_edges)
    if any(edge.part is not None for edge in all_edges):
        if parts is None or any(
            edge.part is not None and edge.part not in parts for edge in all_edges
        ):
            raise CoreError("topology: edge part is missing or not a system part")
    identities = (
        ("components", Counter((None, item.id) for item in topology.components)),
        ("modules", Counter((item.part, item.name) for item in topology.modules)),
        ("edges", Counter((item.part, item.id) for item in topology.edges)),
        ("component_edges", Counter((item.part, item.id) for item in topology.component_edges)),
    )
    for label, counts in identities:
        repeated = sorted({key for (_, key), count in counts.items() if count > 1})
        if repeated:
            raise CoreError(f"topology: repeated identity in {label}: {', '.join(repeated[:5])}")
    _check_references(topology)
    pairs = [(item.source, item.target) for item in topology.requires]
    orders = [item.rule for item in topology.layers]
    if len(set(pairs)) != len(pairs) or len(set(orders)) != len(orders):
        raise CoreError("topology: repeated requirement or layer order")
    return topology


def require_topology(frame: Mapping[str, object], request: Mapping[str, object] | None) -> None:
    """A requested section that the frame does not hold is a refusal. A refused collection has
    no reply to project: its own refusal is the message."""
    self_test = frame.get("self_test")
    collect = self_test.get("collect") if isinstance(self_test, Mapping) else None
    if isinstance(collect, Mapping) and "refused" in collect:
        return
    if "topology" not in frame and request is not None and request.get("topology"):
        raise CoreError("the core did not produce the requested topology section")


def frame_topology(frame: Mapping[str, object], rules: Mapping[str, object]) -> Topology | None:
    """The decoded section of a frame, or `None` when the frame has none."""
    if "topology" not in frame:
        return None
    parts = None
    if frame.get("system") is not None:
        system = as_object(frame["system"], "system")
        rows = _list(system["parts"], 100_000)
        parts = {as_text(as_object(row, "system.parts[]")["id"], "system.parts.id") for row in rows}
    return _read_topology(
        frame["topology"],
        as_text(frame["scope"], "scope"),
        rules,
        parts,
        read_locations(frame.get("locations", {})),
    )
