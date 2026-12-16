# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Project the topology of the core into the element rows of one snapshot."""

import sqlite3
from collections import Counter
from collections.abc import Callable, Iterable, Iterator, Mapping
from json import dumps
from typing import Protocol

from ..records.filters import number_arg, text_arg
from ..records.locations import Row
from ..records.rows import (
    call_records,
    endpoint,
    module_endpoint,
    record_key,
    record_object,
    row_iter,
    strings,
)
from .nodes import Metric, MetricLevel
from .symbols import _symbol_rows


class _AddElement(Protocol):
    def __call__(self, key: str, name: str, kind: str, parent: str, row: Row, /) -> None: ...


LocationReference = Callable[[str, int], str]
LINE_LIMIT = 500


def metric_hint(
    count: int, *, warning: int, critical: int, high: int | None = None, lower_bound: bool = False
) -> Metric:
    """A display hint for the shared map. Only Eval decides compliance."""
    level: MetricLevel = "unknown" if lower_bound else "normal"
    if count >= critical:
        level = "critical"
    elif high is not None and count >= high:
        level = "high"
    elif count >= warning:
        level = "warning"
    return {"count": count, "level": level, "lower_bound": lower_bound}


def _line_counts(topology: Row) -> dict[str, int]:
    counts: dict[str, int] = {}
    unavailable: set[str] = set()

    def observe(path: str, count: object) -> None:
        if type(count) is not int or count < 0 or counts.setdefault(path, count) != count:
            unavailable.add(path)

    for part in row_iter(topology.get("explorer")):
        for file in row_iter(part.get("files")):
            if "physical_lines" in file:
                observe(text_arg(file, "path"), file["physical_lines"])
    for selection in record_object(topology.get("file_sizes") or {}).values():
        inventory = record_object(selection)
        unavailable.update(strings(inventory, "unreadable"))
        for path, count in record_object(inventory["lines"]).items():
            observe(path, count)
    for path in unavailable:
        counts.pop(path, None)
    return counts


def store_elements(topology: Row, element: _AddElement, reference: LocationReference) -> None:
    """Project topology elements into the snapshot."""
    parts = list(row_iter(topology.get("system_parts")))
    part_ids = {text_arg(part, "id") for part in parts}
    modules = list(row_iter(topology["modules"]))
    components = list(row_iter(topology["components"]))
    parents = {text_arg(row, "id"): row["parent"] for row in components}
    component_parts: dict[str, set[str]] = {}
    component_languages: dict[str, set[str]] = {}
    unknown_languages: set[str] = set()
    unknown_parts: set[str] = set()
    for module in modules:
        owner, part, language = module.get("component"), module.get("part"), module.get("language")
        if not isinstance(owner, str):
            continue
        if isinstance(part, str):
            component_parts.setdefault(owner, set()).add(part)
        else:
            unknown_parts.add(owner)
        # Include the languages of nested modules. Part ownership stays direct.
        seen: set[str] = set()
        while isinstance(owner, str) and owner not in seen:
            seen.add(owner)
            if isinstance(language, str) and language:
                component_languages.setdefault(owner, set()).add(language)
            else:
                unknown_languages.add(owner)
            owner = parents.get(owner)
    for part in parts:
        key = text_arg(part, "id")
        files = [module for module in modules if module.get("part") == key]
        langs = sorted(
            {lang for module in files if isinstance(lang := module.get("language"), str)}
        )
        unknown = not files or any(not module.get("language") for module in files)
        element(
            record_key("part", key),
            text_arg(part, "title"),
            "part",
            "system",
            dict(
                part,
                languages=langs,
                language_unknown=unknown,
                language=langs[0] if len(langs) == 1 and not unknown else None,
            ),
        )
    interfaces: dict[str, Metric] = {}
    for node in record_object(topology.get("documents") or {}).values():
        doc = record_object(node)
        count = sum(1 for _ in row_iter(doc.get("provides")))
        interfaces[text_arg(doc, "id")] = metric_hint(count, warning=5, critical=10)
    for row in components:
        key = text_arg(row, "id")
        owners = component_parts.get(key, set())
        part = row.get("part")
        if "part" not in row and len(owners) == 1 and key not in unknown_parts:
            part = next(iter(owners))
        parent = endpoint("component", row["parent"])
        assigned_part = part if isinstance(part, str) and part in part_ids else None
        if parent is None and assigned_part is not None:
            parent = record_key("part", assigned_part)
        langs = sorted(component_languages.get(key, set()))
        element(
            record_key("component", key),
            text_arg(row, "name"),
            "component",
            parent or "system",
            dict(
                row,
                **({"declared_interfaces": interfaces[key]} if key in interfaces else {}),
                language=langs[0] if len(langs) == 1 and key not in unknown_languages else None,
                languages=langs,
                language_unknown=key in unknown_languages or not langs,
                part_ownership="assigned" if assigned_part else "unknown",
                part_candidates=sorted(owners),
            ),
        )
    lines = _line_counts(topology)

    measures = {
        (
            record_key("module", text_arg(row, "module"), part.get("part")),
            text_arg(row, "file"),
        ): row
        for part in row_iter(topology.get("explorer"))
        for row in row_iter(part.get("measures"))
    }

    def file_fields(key: str, path: str) -> Row:
        fields: Row = {"source": reference(path, 1)}
        if measured := measures.get((key, path)):
            for name in ("calls_total", "typing_positions", "untyped_private_accesses"):
                value = measured[name]
                if type(value) is not int or value < 0:
                    raise ValueError(f"invalid {name} for {path}")
                fields[name] = value
        if path in lines:
            fields["physical_lines"] = metric_hint(
                lines[path], warning=301, high=LINE_LIMIT + 1, critical=2 * LINE_LIMIT + 1
            )
        return fields

    module_keys: set[str] = set()
    for row in modules:
        owner = endpoint("component", row["component"])
        key = record_key("module", text_arg(row, "name"), row.get("part"))
        element(
            key,
            text_arg(row, "name"),
            "module",
            owner or "system",
            dict(row, component=owner, **file_fields(key, text_arg(row, "path"))),
        )
        module_keys.add(key)
    for part in row_iter(topology.get("explorer")):
        scope = part.get("part")
        if parts and scope not in part_ids:
            raise ValueError("invalid Explorer part")
        observed: set[str] = set()
        for file in row_iter(part.get("files")):
            module_name = text_arg(file, "module")
            if scope is not None and module_name in observed:
                raise ValueError(f"repeated module {module_name} in part {scope}")
            observed.add(module_name)
            key = record_key("module", module_name, scope)
            if key not in module_keys:
                element(
                    key,
                    module_name,
                    "module",
                    "system",
                    {
                        "path": file["path"],
                        **file_fields(key, text_arg(file, "path")),
                        "language": part.get("language"),
                        "ownership": "unknown",
                        "part": scope,
                        "fact_id": file.get("id"),
                        "evidence_id": file.get("evidence_id"),
                    },
                )
                module_keys.add(key)


def _field_sources(
    body: Row, files: list[Row], locations: Row, counts: Counter[str], reference: LocationReference
) -> Row:
    fields = body.get("attributes")
    owner = body.get("module_file")
    if (
        not isinstance(fields, list)
        or not isinstance(owner, dict)
        or owner.get("kind") != "observed"
    ):
        return body
    file_id = owner.get("id")
    if not isinstance(file_id, str) or not file_id.strip():
        return body
    matches = [file for file in files if file.get("id") == file_id]
    if len(matches) != 1 or matches[0].get("module") != body.get("module"):
        return body
    path = matches[0].get("path")
    if not isinstance(path, str) or not path:
        return body
    class_ids = strings(body, "evidence_ids")
    if len(class_ids) != 1 or class_ids[0] not in locations:
        return body
    class_sites = [record_object(locations[key]) for key in class_ids]
    if any(site.get("path") != path for site in class_sites):
        return body
    enriched = []
    for value in fields:
        field = record_object(value)
        fact = field.get("definition_id")
        ids = field.get("evidence_ids")
        if (
            isinstance(fact, str)
            and fact
            and counts[fact] == 1
            and isinstance(ids, list)
            and len(ids) == 1
            and isinstance(ids[0], str)
            and ids[0] in locations
        ):
            site = record_object(locations[ids[0]])
            line = site.get("line")
            if site.get("path") == path and type(line) is int and 1 <= line <= 2**31 - 1:
                field["declaration_evidence"] = [
                    site | {"evidence_id": ids[0], "reference": reference(path, line)}
                ]
        enriched.append(field)
    return body | {"attributes": enriched}


def store_symbols(
    db: sqlite3.Connection, topology: Row, element: _AddElement, reference: LocationReference
) -> list[Iterator[Row]]:
    """Project symbols and return the call records."""
    calls: list[Iterator[Row]] = []
    locations = record_object(topology.get("locations", {}))
    for part in row_iter(topology.get("explorer")):
        scope = part.get("part")
        symbols = list(row_iter(part.get("symbols")))
        files = list(row_iter(part.get("files")))
        counts: Counter[str] = Counter()
        for symbol in symbols:
            if isinstance(fact := symbol.get("id"), str):
                counts[fact] += 1
            for field in row_iter(symbol.get("attributes")):
                if isinstance(fact := field.get("definition_id"), str):
                    counts[fact] += 1
        for row in _symbol_rows(symbols):
            name = row.get("qualified_name")
            if not isinstance(name, str) or not row.get("module"):
                continue
            key = record_key("definition", text_arg(row, "id"), scope)
            domain, parent = text_arg(row, "parent_domain"), text_arg(row, "parent")
            owner = (
                module_endpoint(db, parent, scope, row.get("module_file"))
                if domain == "module"
                else record_key(domain, parent, scope)
            )
            evidence = []
            for evidence_id in strings(row, "evidence_ids"):
                if evidence_id in locations:
                    loc = record_object(locations[evidence_id])
                    loc.update(
                        evidence_id=evidence_id,
                        reference=reference(
                            text_arg(loc, "path"), number_arg(loc, "line", 1, 2**31 - 1)
                        ),
                    )
                    evidence.append(loc)
            anchor = evidence[0]["reference"] if evidence else None
            element(
                key,
                name,
                text_arg(row, "kind"),
                owner or "system",
                _field_sources(record_object(row["body"]), files, locations, counts, reference)
                | {
                    "source": anchor,
                    "language": part.get("language"),
                    "part": scope,
                    "declaration_evidence": evidence,
                },
            )
        calls.append(call_records(db, part, locations))
    return calls


def _defined_bindings(shape: object) -> Iterator[tuple[str, Row]]:
    if not isinstance(shape, dict):
        return
    binding = shape.get("binding")
    if isinstance(binding, dict):
        match binding:
            case {"binding": "defined", "definition_id": str(definition)}:
                yield definition, binding
    for field in ("head", "inner"):
        yield from _defined_bindings(shape.get(field))
    for field in ("args", "arms"):
        children = shape.get(field)
        if isinstance(children, list):
            for child in children:
                yield from _defined_bindings(child)


def add_signature_links(db: sqlite3.Connection, items: Iterable[Mapping[str, object]]) -> None:
    """Add source links to published signatures."""
    bindings: dict[str, list[Row]] = {}
    for item in items:
        shapes = [item.get("returns_shape")]
        shapes.extend(row.get("shape") for row in row_iter(item.get("parameters")))
        for shape in shapes:
            for fact, binding in _defined_bindings(shape):
                key = record_key("definition", fact, item.get("part"))
                bindings.setdefault(key, []).append(binding)
    if not bindings:
        return
    for (key,) in db.execute(
        "SELECT id FROM element WHERE id IN (SELECT value FROM json_each(?))",
        (dumps(list(bindings)),),
    ):
        for binding in bindings[key]:
            binding["definition_element"] = key
