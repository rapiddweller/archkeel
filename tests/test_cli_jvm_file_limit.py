# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check the file limit when a JVM source cannot supply declarations or text."""

import json
import os
from pathlib import Path

import pytest
from corpus_support import commit_tree
from test_cli_core_only_scan import command


@pytest.mark.parametrize(("language", "extension"), [("java", "java"), ("kotlin", "kt")])
@pytest.mark.parametrize(
    ("source", "deny_read", "expected", "refusal_cause"),
    [
        pytest.param(b"class Orders {}\n", False, {"PASS"}, None, id="control"),
        pytest.param(b"class {\n    ???\n}\n", False, {"FAIL"}, None, id="syntax"),
        pytest.param(
            b"class Orders {\n    // \xff\n}\n",
            False,
            {"UNKNOWN", "FAIL"},
            "invalid UTF-8 in",
            id="utf8",
        ),
        pytest.param(
            b"class Orders {\n    // Orders\n}\n",
            True,
            {"UNKNOWN", "FAIL"},
            "cannot read",
            id="chmod",
            marks=pytest.mark.skipif(os.name == "nt", reason="Windows ignores POSIX read bits"),
        ),
    ],
)
def test_jvm_file_limit(
    tmp_path: Path,
    release_core: Path,
    language: str,
    extension: str,
    source: bytes,
    deny_read: bool,
    expected: set[str],
    refusal_cause: str | None,
) -> None:
    root = tmp_path / "shop"
    src = root / "src"
    src.mkdir(parents=True)
    (src / f"Cart.{extension}").write_bytes(b"class Cart {}\n")
    orders = src / f"Orders.{extension}"
    orders.write_bytes(source)
    (root / "archkeel.toml").write_text(
        f'[scan]\nlanguage = "{language}"\nroots = ["src"]\nnamespace = "shop"\n',
        encoding="utf-8",
    )
    contract = {
        "schema": "archkeel-contract-6",
        "id": "shop",
        "decided_by": "architect",
        "responsibilities": ["Process orders."],
        "modules": ["shop.Cart", "shop.Orders"],
        "rules": [
            {
                "id": "FILE-SIZE",
                "kind": "limit",
                "source": {"include": [f"src/*.{extension}"], "exclude": []},
                "metric": "physical_lines",
                "unit": "file",
                "max": 2,
                "rationale": "Bound source file length.",
                "provenance": ["archkeel.toml"],
                "decided_by": "architect",
            }
        ],
    }
    (root / ".archkeel.json").write_text(json.dumps(contract), encoding="utf-8")
    commit_tree(root)
    if deny_read:
        orders.chmod(0)
        if os.access(orders, os.R_OK):
            pytest.skip("This user can read files with mode 000")
    run = command(release_core, root, "--json")
    result = json.loads(run.stdout)
    if result["outcome"] == "command_refused":
        assert refusal_cause is not None, result
        assert run.returncode == 2 and result["status"] is None and "frame" not in result
        assert result["refusal"]["kind"] == "collection_refused"
        assert f"{refusal_cause} src/{orders.name}" in result["refusal"]["message"]
        return
    frame = result["frame"]
    assert frame["rules"]["FILE-SIZE"][1] in expected, frame["rules"]
    if expected == {"FAIL"}:
        assert any(
            gap["kind"] == "exception_gap"
            and any(site["path"] == f"src/{orders.name}" for site in gap["locations"])
            for gap in frame["verification"]["gaps"]
        )
