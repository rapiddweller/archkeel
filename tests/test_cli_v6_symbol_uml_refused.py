# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A symbol-level UML target is refused for an import-level language (unsupported capability).

TypeScript and Dart are import-level in 5.0: the core has no symbol facts for them, so it refuses a
UML target that asks for a class or a member instead of holding it silently. The control is the same
tree with a module-level target, which gives a verdict.
"""

from __future__ import annotations

import json
from pathlib import Path

import pytest
from core_support import run
from v6_projects import project

from archkeel.cli import core_only

FILES = {
    "typescript": {"src/a/a.ts": "export class A {}\n"},
    "dart": {"pubspec.yaml": "name: shop\n", "lib/a.dart": "class A {}\n"},
}
NAMESPACE = {"typescript": "app.src.a.a_x2e_ts", "dart": "shop.a"}


def _entity(kind: str, language: str, identity: str, parent: str | None = None) -> dict:
    entity = {
        "id": identity,
        "kind": kind,
        "qualified_name": NAMESPACE[language] + ("" if kind == "module" else ".A"),
        "language": language,
        "presence": "planned",
        "provenance": ["README.md"],
        "responsibilities": ["Hold it."],
    }
    return {**entity, "parent_id": parent} if parent else entity


@pytest.mark.parametrize("language", ["typescript", "dart"])
def test_a_symbol_level_uml_target_is_refused_and_a_module_level_one_is_not(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch, language: str
) -> None:
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    module = _entity("module", language, "m")
    symbol = _entity("class", language, "c", "m")

    def uml(*entities: dict) -> dict:
        return {"uml": {"schema_version": "1.1.0", "entities": list(entities), "relationships": []}}

    refused = project(
        tmp_path / "symbol", language, FILES[language], declarations=uml(module, symbol)
    )
    code, envelope = run("validate", "--root", str(refused))
    assert code == 2 and "frame" not in envelope, envelope
    assert "symbol-level UML target" in json.dumps(envelope["refusal"]), envelope

    allowed = project(tmp_path / "module", language, FILES[language], declarations=uml(module))
    code, envelope = run("validate", "--root", str(allowed))
    assert "frame" in envelope, envelope
