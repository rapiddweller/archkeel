# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Derive a draft marker-6 contract from an admitted Discovery snapshot (AD-3247, work package F1).

The input is the snapshot that `archkeel explore --discovery` already published: this module reads
it through the Shared Query tables and collects nothing. The component boundaries come from the
layout of the manifests (`init_areas`), the one owner of that knowledge. Each module of the
snapshot belongs to the one component that claims its name, as the model claims it (`in_scope`).

The draft states intent that the facts support and nothing else:

* an import from one component into another (the written door, resolved by the collector) is a
  PROPOSED grant (`requires`). The imported name is a PROPOSED operation of the provider
  (`provides`) when it is the one public function of that name. Each has its source line in the
  sidecar. The Rust collector resolves no call across crates, so a call is no evidence here;
* every text that a person must write (`responsibilities`, each `rationale`) is `TODO`, the word the
  report already shows as open; no `decided_by` is set, because nobody has decided;
* what the facts do not prove is a gap in the sidecar, never a guess: no signature is written when
  a type is not proven, a name with no or several public items is not mapped, and a component
  without a module in the snapshot gets no interface.

The documents go into a new directory, never into the contract of the repository. A person reads
the draft, edits it and moves it. The sidecar `.archkeel.draft.json` is not part of the contract
grammar: the reader ignores it.
"""

from __future__ import annotations

import json
import re
import sqlite3
from collections import defaultdict
from dataclasses import asdict, dataclass, field
from pathlib import Path

from archkeel.explorer_store import SnapshotIdentity, open_snapshot

from .init_areas import Layout, NothingToDraft
from .init_draft import Draft, File, _detect, write_missing

NODE = ".archkeel.json"
SIDECAR = ".archkeel.draft.json"
_MARKER = "archkeel-contract-6"
_OPEN = "TODO"
_SLUG = re.compile(r"[a-z0-9][a-z0-9_-]*")
_IDENTIFIER = re.compile(r"[A-Za-z_][A-Za-z0-9_]*")
Row = dict[str, object]


@dataclass(frozen=True)
class Component:
    """One component of the layout: its id, its directory below the repository, its packages."""

    id: str
    directory: str
    packages: tuple[str, ...]

    def claims(self, module: str) -> bool:
        """The collector names a module `<package>` or `<package>.<path>`."""
        return any(module == name or module.startswith(name + ".") for name in self.packages)


@dataclass(frozen=True)
class Gap:
    """What the facts leave open. The draft states no intent for it."""

    component: str
    cause: str
    detail: str


@dataclass(frozen=True)
class Edge:
    """A written dependency of one component on another: the evidence of one proposed grant."""

    consumer: str
    provider: str
    evidence: tuple[str, ...]


@dataclass(frozen=True)
class Use:
    """One operation of a provider that a consumer calls, with the call sites that show it."""

    consumer: str
    provider: str
    module: str
    name: str
    evidence: tuple[str, ...]
    signature: tuple[tuple[str, str], ...] | None


@dataclass
class Derived:
    """The documents, with their path below the output folder, and what the facts left open."""

    nodes: dict[str, Row] = field(default_factory=dict)
    edges: list[Edge] = field(default_factory=list)
    uses: list[Use] = field(default_factory=list)
    gaps: list[Gap] = field(default_factory=list)


def components_of(layout: Layout) -> tuple[Component, ...]:
    """The components of a Cargo workspace layout, each with the folder of its crate."""
    if layout.language != "rust" or len(layout.crates) != len(layout.parts):
        raise NothingToDraft(
            "a draft from Discovery supports a Cargo workspace now; "
            f"the layout is {layout.language}. TypeScript waits for its published facts (#2491)"
        )
    found = []
    for part, crate in zip(layout.parts, layout.crates, strict=True):
        slug = part.label.replace("_", "-").lower()
        found.append(Component(slug if _SLUG.fullmatch(slug) else part.label, crate, part.packages))
    return tuple(found)


def _layout_of(repo: Path, modules: set[str]) -> Layout:
    """The one language area of the repository whose packages claim a module of the snapshot."""
    found = [
        area.layout
        for area in _detect(repo, observed=True)
        if any(
            Component(part.label, "", part.packages).claims(name)
            for part in area.layout.parts
            for name in modules
        )
    ]
    if len(found) != 1:
        raise NothingToDraft(
            f"the snapshot matches {len(found)} language areas of {repo}; it must match one"
        )
    return found[0]


def _owner(components: tuple[Component, ...], module: str) -> str | None:
    """The one claimant of a module; none or several leave it without an owner."""
    claimants = [item.id for item in components if item.claims(module)]
    return claimants[0] if len(claimants) == 1 else None


def _object(value: object) -> Row:
    return value if isinstance(value, dict) else {}


def _body(row: sqlite3.Row) -> Row:
    return _object(json.loads(row["body"]))


# The builtin names of the grammar, for the scalars that a collector proves.
_SCALARS = {
    "bool": "bool",
    "i8": "integer",
    "i16": "integer",
    "i32": "integer",
    "i64": "integer",
    "u8": "integer",
    "u16": "integer",
    "u32": "integer",
    "u64": "integer",
    "usize": "integer",
    "isize": "integer",
    "f32": "number",
    "f64": "number",
    "str": "text",
    "String": "text",
}


def _builtin(shape: object) -> str | None:
    """The grammar builtin for a proven scalar position, else `None`: the type is not proven."""
    item = _object(shape)
    if item.get("shape") == "nothing":
        return "unit"
    if item.get("shape") != "primitive":
        return None
    name = item.get("name")
    return _SCALARS.get(name) if isinstance(name, str) else None


def _signature(body: Row) -> tuple[tuple[str, str], ...] | None:
    """`(name, builtin)` for each parameter, then `("->", builtin)`; `None` unless all are proven.

    A named type, a generic and an unproven binding are not written: S8 will check a signature
    against the source, and a guessed type would fail there."""
    parameters = body.get("parameters")
    if not isinstance(parameters, list) or body.get("signature_complete") is not True:
        return None
    pairs: list[tuple[str, str]] = []
    for parameter in parameters:
        item = _object(parameter)
        name, builtin = item.get("name"), _builtin(item.get("shape"))
        if not isinstance(name, str) or not _IDENTIFIER.fullmatch(name) or builtin is None:
            return None
        pairs.append((name, builtin))
    returns = _builtin(body.get("returns_shape"))
    return None if returns is None else (*pairs, ("->", returns))


def _places(body: Row) -> tuple[str, ...]:
    places = []
    evidence = body.get("evidence")
    for item in evidence if isinstance(evidence, list) else []:
        place = _object(item)
        if isinstance(place.get("path"), str) and isinstance(place.get("line"), int):
            places.append(f"{place['path']}:{place['line']}")
    return tuple(places)


def _definitions(db: sqlite3.Connection) -> dict[str, Row]:
    """Each defined symbol of the snapshot by its element id."""
    rows = db.execute("SELECT id,name,kind,body FROM element WHERE kind != 'module'")
    return {row["id"]: _body(row) | {"kind": row["kind"]} for row in rows}


def _public_items(definitions: dict[str, Row]) -> dict[str, list[Row]]:
    """The public definitions at module level by short name; a method is a member, not an item."""
    found: dict[str, list[Row]] = defaultdict(list)
    for body in definitions.values():
        public = _object(body.get("visibility_detail")).get("kind") == "public"
        if public and body["kind"] != "method" and not body.get("lexical_parent_id"):
            found[str(body.get("display_name"))].append(body)
    return found


def _derive(db: sqlite3.Connection, layout: Layout, modules: set[str]) -> Derived:
    components = components_of(layout)
    result = Derived()
    definitions = _definitions(db)
    for item in components:
        if not any(item.claims(name) for name in modules):
            result.gaps.append(
                Gap(item.id, "no_source_evidence", "no module of the snapshot belongs to it")
            )
    public = {
        item.id: _public_items(
            {
                key: body
                for key, body in definitions.items()
                if _owner(components, str(body.get("module", ""))) == item.id
            }
        )
        for item in components
    }
    edges: dict[tuple[str, str], set[str]] = defaultdict(set)
    uses: dict[tuple[str, str, str, str], Use] = {}
    unresolved: dict[str, int] = defaultdict(int)
    # The written door is the import: the collector resolves it across crates, and it does not
    # resolve a call across crates. The route from the name to its definition is not proven
    # (`route_complete` is false), so the definition is the one public item of that name.
    for row in db.execute("SELECT body FROM relation WHERE kind='import_site'"):
        body = _body(row)
        consumer = _owner(components, str(body.get("source_module", "")))
        resolution = body.get("resolution")
        if consumer is None or resolution in {"external", "builtin"}:
            continue
        provider = _owner(components, str(body.get("target_module", "")))
        if resolution != "local":
            unresolved[consumer] += 1
            continue
        if provider is None or provider == consumer:
            continue
        edges[(consumer, provider)].update(_places(body))
        symbol = body.get("symbol")
        if not isinstance(symbol, str):
            continue
        chain = body.get("reexport_chain")
        ends = str(chain[-1]).rpartition(".")[0] if isinstance(chain, list) and chain else None
        origin = provider if ends is None else _owner(components, ends)
        named = public[provider].get(symbol, []) if origin == provider else []
        if len(named) != 1:
            result.gaps.append(
                Gap(
                    provider,
                    "symbol_not_mapped",
                    f"{consumer} imports {symbol}: {len(named)} public items of {provider} "
                    f"have this name"
                    + ("" if origin == provider else f"; the route ends in {origin}"),
                )
            )
            continue
        target = named[0]
        if target["kind"] != "function":
            result.gaps.append(
                Gap(
                    provider,
                    "member_not_derived",
                    f"{consumer} imports {target['qualified_name']} ({target['kind']}): "
                    "only a public function becomes an operation now",
                )
            )
            continue
        module, name = str(target["module"]), str(target["display_name"])
        key = (consumer, provider, module, name)
        known = uses[key].evidence if key in uses else ()
        places = tuple(sorted({*known, *_places(body)}))
        uses[key] = Use(consumer, provider, module, name, places, _signature(target))
    result.edges = [
        Edge(consumer, provider, tuple(sorted(places)))
        for (consumer, provider), places in sorted(edges.items())
    ]
    result.uses = sorted(uses.values(), key=lambda use: (use.consumer, use.provider, use.name))
    for consumer, count in sorted(unresolved.items()):
        result.gaps.append(
            Gap(consumer, "unresolved_imports", f"{count} imports have no resolved target")
        )
    for use in result.uses:
        if use.signature is None:
            result.gaps.append(
                Gap(
                    use.provider,
                    "signature_not_proven",
                    f"{use.module}.{use.name}: a type is not proven",
                )
            )
    result.gaps = list(dict.fromkeys(result.gaps))
    result.nodes = _nodes(components, layout, result.edges, result.uses)
    return result


def derive(snapshot: Path, repo: Path) -> tuple[Derived, SnapshotIdentity, Layout]:
    """Derive the draft from a published Discovery snapshot of `repo`; the snapshot is read only."""
    with open_snapshot(snapshot) as db:
        row = db.execute(
            "SELECT revision,contract,source FROM snapshot WHERE complete=1"
        ).fetchone()
        identity = SnapshotIdentity(row["revision"], row["contract"], row["source"])
        modules = {
            str(item["name"]) for item in db.execute("SELECT name FROM element WHERE kind='module'")
        }
        layout = _layout_of(repo, modules)
        return _derive(db, layout, modules), identity, layout


def _interface_id(module: str) -> str:
    last = module.rsplit(".", 1)[-1].lower().replace("_", "-")
    return last if _SLUG.fullmatch(last) else "api"


def _operation(use: Use) -> Row:
    operation: Row = {"name": use.name, "binding": f"{use.module}:{use.name}"}
    if use.signature is not None:
        *parameters, (_, returns) = use.signature
        operation["signature"] = {
            "parameters": [{"name": name, "type": kind} for name, kind in parameters],
            "returns": returns,
        }
    return operation


def _nodes(
    components: tuple[Component, ...], layout: Layout, edges: list[Edge], uses: list[Use]
) -> dict[str, Row]:
    provided: dict[str, dict[str, dict[str, Row]]] = defaultdict(lambda: defaultdict(dict))
    # A dependency with no proven operation is a type-only grant: `through` is empty.
    required: dict[str, dict[str, set[str]]] = defaultdict(lambda: defaultdict(set))
    for edge in edges:
        required[edge.consumer][edge.provider] = set()
    for use in uses:
        interface = _interface_id(use.module)
        provided[use.provider][interface][use.name] = _operation(use)
        required[use.consumer][use.provider].add(f"{interface}.{use.name}")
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
        node: Row = {"schema": _MARKER, "id": item.id, "responsibilities": [_OPEN]}
        if provided[item.id]:
            node["provides"] = [
                {"id": interface, "operations": [operations[name] for name in sorted(operations)]}
                for interface, operations in sorted(provided[item.id].items())
            ]
        if required[item.id]:
            node["requires"] = [
                {"component": provider, "rationale": _OPEN, "through": sorted(through)}
                for provider, through in sorted(required[item.id].items())
            ]
        nodes[f"{item.directory}/{NODE}"] = node
    return nodes


def sidecar(derived: Derived, identity: SnapshotIdentity) -> Row:
    """The facts behind the draft: each grant and operation is `proposed`, with its source lines."""
    return {
        "schema": "archkeel-draft-1",
        "snapshot": {
            "revision": identity.revision,
            "contract": identity.contract,
            "source": identity.source,
        },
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
                "consumer": use.consumer,
                "provider": use.provider,
                "operation": f"{_interface_id(use.module)}.{use.name}",
                "binding": f"{use.module}:{use.name}",
                "signature": "written" if use.signature else "not written",
                "evidence": list(use.evidence),
            }
            for use in derived.uses
        ],
        "needs_human_decision": ["decided_by", "rationale", "responsibilities"],
        "gaps": [asdict(gap) for gap in derived.gaps],
    }


def write_draft(
    out: Path, derived: Derived, identity: SnapshotIdentity, layout: Layout
) -> list[str]:
    """Write the draft into a folder where no document exists, and return the names written.

    Refuses when any target exists: a contract of the user is never replaced, not even in part."""
    texts = {path: json.dumps(node, indent=2) + "\n" for path, node in derived.nodes.items()}
    texts[SIDECAR] = json.dumps(sidecar(derived, identity), indent=2) + "\n"
    taken = sorted(path for path in texts if (out / path).exists())
    if taken:
        raise FileExistsError(f"{out} holds {', '.join(taken)} already; init replaces none")
    plan = Draft(
        tuple(File(path, text) for path, text in sorted(texts.items())),
        layout.language,
        layout.namespace,
        tuple(path for path in texts if path != SIDECAR),
    )
    return write_missing(out, plan)
