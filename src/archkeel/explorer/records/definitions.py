# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Match one observed definition to a binding and its snapshot owner."""

import json
import sqlite3
from typing import NamedTuple

from .ownership import element_owners
from .rows import has_table, module_endpoint, record_key


class DefinitionEvidence(NamedTuple):
    """Keep the observed definition separate from its optional source reference."""

    observed: bool | None
    definition_id: str | None
    source_reference: str | None


def definition_evidence(db: sqlite3.Connection, binding: str, component: str) -> DefinitionEvidence:
    """Check the complete binding, file identity and provider before returning a definition."""
    module, separator, symbol = binding.partition(":")
    if not separator or not module or not symbol or ":" in symbol or "*" in binding:
        return DefinitionEvidence(None, None, None)
    slim = has_table(db, "snapshot_meta")
    if slim:
        rows = db.execute(
            "SELECT e.id, e.kind, e.fact_id, e.part, l.ref_id, e.body "
            "FROM element e LEFT JOIN location l ON l.loc_id=e.source_loc_id "
            "WHERE e.name=? AND e.id GLOB 'definition[:@]*' LIMIT 2",
            (f"{module}.{symbol}",),
        ).fetchall()
    else:
        rows = db.execute(
            "SELECT id,kind,body FROM element WHERE name=? AND id GLOB 'definition[:@]*' LIMIT 2",
            (f"{module}.{symbol}",),
        ).fetchall()
    if len(rows) != 1:
        return DefinitionEvidence(False if not rows else None, None, None)
    if slim:
        key, kind, fact, part, source_ref, raw = rows[0]
        body = json.loads(raw) if kind in ("function", "method", "binding") else {}
        body["id"] = key
        if source_ref is not None:
            body["source"] = source_ref
    else:
        key, kind, raw = rows[0]
        body = json.loads(raw) if kind in ("function", "method", "binding") else {}
        fact, part = body.get("fact_id"), body.get("part")
    file = body.get("module_file")
    if not isinstance(fact, str) or not fact or type(part) not in (str, type(None)) or part == "":
        return DefinitionEvidence(None, None, None)
    if not isinstance(file, dict) or file.get("kind") != "observed":
        return DefinitionEvidence(None, None, None)
    if not isinstance(file.get("id"), str) or not file["id"]:
        return DefinitionEvidence(None, None, None)
    expected = key, module, record_key("definition", fact, part)
    if (body.get("id"), body.get("module"), key) != expected:
        return DefinitionEvidence(None, None, None)
    owner = module_endpoint(db, module, part, file)
    if not owner or not element_owners(db, {owner}, {component: component}):
        return DefinitionEvidence(None, None, None)
    reference = body.get("source")
    source = reference if isinstance(reference, str) and reference else None
    # A binding can locate a declaration without establishing a callable definition.
    if kind == "binding":
        return DefinitionEvidence(None, None, source)
    return DefinitionEvidence(True, key, source)
