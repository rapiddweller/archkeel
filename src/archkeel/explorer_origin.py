# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Project explicit source evidence for aggregate origins."""

from collections.abc import Callable

from .explorer_source import Row


def _origin_locations(
    row: Row, refs: list[Row], locations: Row, parts: object, reference: Callable[[str, int], str]
) -> tuple[list[Row], bool]:
    if "origin_facts" not in row and "origin_facts_complete" not in row:
        return refs, False
    complete = row.get("origin_facts_complete") is True
    origin_rows = row.get("origin_facts")
    incomplete = not isinstance(row.get("origin_facts_complete"), bool)
    if not isinstance(origin_rows, list):
        incomplete = True
        origin_rows = []
    origins: dict[tuple[str | None, str], Row] = {}
    fact_parts: dict[str, set[str | None]] = {}
    evidence_parts: dict[str, set[str | None]] = {}
    for origin in origin_rows:
        if not isinstance(origin, dict):
            continue
        part = origin.get("part")
        if part is not None and not isinstance(part, str):
            continue
        fact_id = origin.get("id")
        if isinstance(fact_id, str) and fact_id.strip():
            fact_parts.setdefault(fact_id, set()).add(part)
        evidence_ids = origin.get("evidence_ids")
        if isinstance(evidence_ids, list):
            for evidence_id in evidence_ids:
                if isinstance(evidence_id, str) and evidence_id.strip():
                    evidence_parts.setdefault(evidence_id, set()).add(part)
    for origin in origin_rows:
        if not isinstance(origin, dict):
            incomplete = True
            continue
        part = origin.get("part")
        fact_id = origin.get("id")
        if (
            not isinstance(fact_id, str)
            or not fact_id.strip()
            or len(fact_parts.get(fact_id, ())) != 1
        ):
            incomplete = True
            continue
        if (parts is None and part is not None) or (
            parts is not None and (not isinstance(parts, list) or part not in parts)
        ):
            incomplete = True
            continue
        if (row.get("part") is not None and part != row.get("part")) or (
            part is not None and not isinstance(part, str)
        ):
            incomplete = True
            continue
        evidence_ids = origin.get("evidence_ids")
        if (
            not isinstance(evidence_ids, list)
            or not evidence_ids
            or not all(isinstance(value, str) for value in evidence_ids)
        ):
            incomplete = True
            continue
        for evidence_id in evidence_ids:
            if not evidence_id.strip() or len(evidence_parts.get(evidence_id, ())) != 1:
                incomplete = True
                continue
            place = locations.get(evidence_id)
            if not isinstance(place, dict):
                incomplete = True
                continue
            name, line = place.get("path"), place.get("line")
            if not isinstance(name, str) or type(line) is not int or line < 1:
                incomplete = True
                continue
            item = dict(place, evidence_id=evidence_id, reference=reference(name, line))
            if part is not None:
                item["part"] = part
            origins[part, evidence_id] = item
    found = {(item["evidence_id"], item["reference"]) for item in origins.values()}
    refs = [
        item
        for item in refs
        if (
            not isinstance((evidence_id := item.get("evidence_id")), str)
            or len(evidence_parts.get(evidence_id, ())) <= 1
        )
        and (item.get("evidence_id"), item["reference"]) not in found
    ] + list(origins.values())
    refs.sort(key=lambda item: (item["path"], item["line"], item.get("part", "")))
    return refs, incomplete or not complete
