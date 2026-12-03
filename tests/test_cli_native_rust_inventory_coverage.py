# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""An unresolved written site holds rules that need the Rust inventory."""

import json
from pathlib import Path

import pytest
from corpus_support import commit_tree
from rust_repository import CRATE_RULES, repository, rule, validate
from rustc_dev_support import needs_rustc_dev, use_worker_facts_cache

pytestmark = needs_rustc_dev
GAP = "pub fn invoke(callback: impl FnOnce()) { callback(); }\n"


@pytest.mark.parametrize(
    ("use_name", "gap", "expected"),
    [
        (True, False, "PASS"),
        (False, False, "FAIL"),
        (True, True, "UNKNOWN"),
        (False, True, "UNKNOWN"),
    ],
)
def test_unused_public_requires_coverage_of_written_users(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    use_name: bool,
    gap: bool,
    expected: str,
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    root = repository(
        tmp_path / "repo",
        release_core,
        files={
            "crates/app/src/lib.rs": ("pub fn run() { base_crate::make(); }\n" if use_name else "")
            + (GAP if gap else ""),
        },
        rules=(rule("USERS", "unused_public", source="native.base_crate"),),
        type_reach=True,
    )
    frame = validate(root)["frame"]
    assert frame["rules"]["USERS"][1] == expected, frame["rules"]


@pytest.mark.parametrize(
    ("write_edge", "gap", "expected"),
    [
        (True, False, "PASS"),
        (False, False, "FAIL"),
        (True, True, "UNKNOWN"),
        (False, True, "UNKNOWN"),
    ],
)
def test_uml_imports_require_coverage_of_the_source(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    write_edge: bool,
    gap: bool,
    expected: str,
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    root = repository(
        tmp_path / "repo",
        release_core,
        files={
            "crates/app/src/lib.rs": (
                "pub fn run() { base_crate::make(); }\n" if write_edge else ""
            )
            + (GAP if gap else ""),
        },
        rules=(CRATE_RULES[0],),
        type_reach=True,
    )
    path = root / "architecture-contract.json"
    contract = json.loads(path.read_text())
    contract["schema_version"] = "3.26.0"
    contract["declarations"]["uml"] = {
        "schema_version": "1.1.0",
        "entities": [
            {
                "id": name,
                "kind": "module",
                "qualified_name": qualified,
                "language": "rust",
                "presence": "planned",
                "provenance": ["docs/target.md"],
                "responsibilities": ["Own this module."],
            }
            for name, qualified in (
                ("app-module", "native.app"),
                ("base-module", "native.base_crate"),
            )
        ],
        "relationships": [
            {
                "id": "app-imports-base",
                "kind": "imports",
                "source_id": "app-module",
                "target_id": "base-module",
                "provenance": ["docs/target.md"],
            }
        ],
        "scopes": [],
    }
    path.write_text(json.dumps(contract))
    commit_tree(root)
    frame = validate(root)["frame"]
    [verdict] = [row[1] for key, row in frame["rules"].items() if key.startswith("UML-TARGET-")]
    assert verdict == expected, frame["explained"]
