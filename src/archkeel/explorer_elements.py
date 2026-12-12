# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Project the topology of the core into the element rows of one snapshot."""

import sqlite3
from collections import Counter
from collections.abc import Callable, Iterable, Iterator, Mapping
from json import dumps

from .explorer_map_nodes import _Metric, _MetricLevel
from .explorer_records import (
    _calls,
    _endpoint,
    _key,
    _module_endpoint,
    _object,
    _records,
    _strings,
)
from .explorer_source import Row, _number, _text
from .explorer_symbols import _symbol_rows

_AddElement = Callable[[str, str, str, str, Row], None]
_Reference = Callable[[str, int], str]


def _measure(
    count: int, *, warning: int, critical: int, high: int | None = None, lower_bound: bool = False
) -> _Metric:
    """A display hint for the shared map. Only Eval decides compliance."""
    level: _MetricLevel = "unknown" if lower_bound else "normal"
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
    for selection in _object(topology.get("file_sizes") or {}).values():
        inventory = _object(selection)
        unavailable.update(_strings(inventory, "unreadable"))
        for path, count in _object(inventory["lines"]).items():
            if type(count) is not int or count < 0 or counts.setdefault(path, count) != count:
                unavailable.add(path)
    for path in unavailable:
        counts.pop(path, None)
    return counts


def _elements(topology: Row, element: _AddElement, reference: _Reference) -> None:
    parts = list(_records(topology.get("system_parts")))
    part_ids = {_text(part, "id") for part in parts}
    modules = list(_records(topology["modules"]))
    components = list(_records(topology["components"]))
    parents = {_text(row, "id"): row["parent"] for row in components}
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
        key = _text(part, "id")
        files = [module for module in modules if module.get("part") == key]
        langs = sorted(
            {lang for module in files if isinstance(lang := module.get("language"), str)}
        )
        unknown = not files or any(not module.get("language") for module in files)
        element(
            _key("part", key),
            _text(part, "title"),
            "part",
            "system",
            dict(
                part,
                languages=langs,
                language_unknown=unknown,
                language=langs[0] if len(langs) == 1 and not unknown else None,
            ),
        )
    interfaces: dict[str, _Metric] = {}
    for node in _object(topology.get("documents") or {}).values():
        doc = _object(node)
        count = sum(1 for _ in _records(doc.get("provides")))
        interfaces[_text(doc, "id")] = _measure(count, warning=5, critical=10)
    for row in components:
        key = _text(row, "id")
        owners = component_parts.get(key, set())
        part = row.get("part")
        if "part" not in row and len(owners) == 1 and key not in unknown_parts:
            part = next(iter(owners))
        parent = _endpoint("component", row["parent"])
        assigned_part = part if isinstance(part, str) and part in part_ids else None
        if parent is None and assigned_part is not None:
            parent = _key("part", assigned_part)
        langs = sorted(component_languages.get(key, set()))
        element(
            _key("component", key),
            _text(row, "name"),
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

    def file_fields(path: str) -> Row:
        fields: Row = {"source": reference(path, 1)}
        if path in lines:
            fields["physical_lines"] = _measure(lines[path], warning=301, high=501, critical=1001)
        return fields

    module_keys: set[str] = set()
    for row in modules:
        owner = _endpoint("component", row["component"])
        key = _key("module", _text(row, "name"), row.get("part"))
        element(
            key,
            _text(row, "name"),
            "module",
            owner or "system",
            dict(row, component=owner, **file_fields(_text(row, "path"))),
        )
        module_keys.add(key)
    for part in _records(topology.get("explorer")):
        scope = part.get("part")
        if parts and scope not in part_ids:
            raise ValueError("invalid Explorer part")
        observed: set[str] = set()
        for file in _records(part.get("files")):
            module_name = _text(file, "module")
            if scope is not None and module_name in observed:
                raise ValueError(f"repeated module {module_name} in part {scope}")
            observed.add(module_name)
            key = _key("module", module_name, scope)
            if key not in module_keys:
                element(
                    key,
                    module_name,
                    "module",
                    "system",
                    {
                        "path": file["path"],
                        **file_fields(_text(file, "path")),
                        "language": part.get("language"),
                        "ownership": "unknown",
                        "part": scope,
                        "fact_id": file.get("id"),
                        "evidence_id": file.get("evidence_id"),
                    },
                )
                module_keys.add(key)


def _field_sources(
    body: Row, files: list[Row], locations: Row, counts: Counter[str], reference: _Reference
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
    class_ids = _strings(body, "evidence_ids")
    if len(class_ids) != 1 or class_ids[0] not in locations:
        return body
    class_sites = [_object(locations[key]) for key in class_ids]
    if any(site.get("path") != path for site in class_sites):
        return body
    enriched = []
    for value in fields:
        field = _object(value)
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
            site = _object(locations[ids[0]])
            line = site.get("line")
            if site.get("path") == path and type(line) is int and 1 <= line <= 2**31 - 1:
                field["declaration_evidence"] = [
                    site | {"evidence_id": ids[0], "reference": reference(path, line)}
                ]
        enriched.append(field)
    return body | {"attributes": enriched}


def _symbols(
    db: sqlite3.Connection, topology: Row, element: _AddElement, reference: _Reference
) -> list[Iterator[Row]]:
    calls: list[Iterator[Row]] = []
    locations = _object(topology.get("locations", {}))
    for part in _records(topology.get("explorer")):
        scope = part.get("part")
        symbols = list(_records(part.get("symbols")))
        files = list(_records(part.get("files")))
        counts: Counter[str] = Counter()
        for symbol in symbols:
            if isinstance(fact := symbol.get("id"), str):
                counts[fact] += 1
            for field in _records(symbol.get("attributes")):
                if isinstance(fact := field.get("definition_id"), str):
                    counts[fact] += 1
        for row in _symbol_rows(symbols):
            name = row.get("qualified_name")
            if not isinstance(name, str) or not row.get("module"):
                continue
            key = _key("definition", _text(row, "id"), scope)
            domain, parent = _text(row, "parent_domain"), _text(row, "parent")
            owner = (
                _module_endpoint(db, parent, scope, row.get("module_file"))
                if domain == "module"
                else _key(domain, parent, scope)
            )
            evidence = []
            for evidence_id in _strings(row, "evidence_ids"):
                if evidence_id in locations:
                    loc = _object(locations[evidence_id])
                    loc.update(
                        evidence_id=evidence_id,
                        reference=reference(_text(loc, "path"), _number(loc, "line", 1, 2**31 - 1)),
                    )
                    evidence.append(loc)
            anchor = evidence[0]["reference"] if evidence else None
            element(
                key,
                name,
                _text(row, "kind"),
                owner or "system",
                _field_sources(_object(row["body"]), files, locations, counts, reference)
                | {
                    "source": anchor,
                    "language": part.get("language"),
                    "part": scope,
                    "declaration_evidence": evidence,
                },
            )
        calls.append(_calls(db, part, locations))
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


def _signature_links(db: sqlite3.Connection, items: Iterable[Mapping[str, object]]) -> None:
    bindings: dict[str, list[Row]] = {}
    for item in items:
        shapes = [item.get("returns_shape")]
        shapes.extend(row.get("shape") for row in _records(item.get("parameters")))
        for shape in shapes:
            for fact, binding in _defined_bindings(shape):
                key = _key("definition", fact, item.get("part"))
                bindings.setdefault(key, []).append(binding)
    if not bindings:
        return
    for (key,) in db.execute(
        "SELECT id FROM element WHERE id IN (SELECT value FROM json_each(?))",
        (dumps(list(bindings)),),
    ):
        for binding in bindings[key]:
            binding["definition_element"] = key
