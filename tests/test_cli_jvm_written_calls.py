# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Publish written JVM calls as observations that change no verdict."""

import json
import subprocess
from contextlib import ExitStack
from pathlib import Path

import pytest
from corpus_support import commit_tree
from test_cli_core_only_scan import command

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.explorer.code.operations import open_code_tools

# The second entry of each pair has the same declarations, imports and lines without a call.
SOURCES = {
    "java": (
        "class Order {\nvoid run() {\nthis.stock.reserve();\nrun();\n}\n}",
        "class Order {\nvoid run() {\n\n\n}\n}",
    ),
    "kotlin": (
        "class Order {\nfun run() {\nshop.stock.reserve()\nrun()\n}\n}",
        "class Order {\nfun run() {\n\n\n}\n}",
    ),
}


def project(root: Path, language: str, source: str) -> None:
    name = "Order.kt" if language == "kotlin" else "Order.java"
    (root / "src").mkdir(parents=True)
    (root / "src" / name).write_text(f"package shop;\n{source}\n", encoding="utf-8")
    (root / "archkeel.toml").write_text(
        f'[scan]\nlanguage = "{language}"\nroots = ["src"]\nnamespace = "shop"\n', encoding="utf-8"
    )
    contract = {
        "schema": "archkeel-contract-6",
        "id": "shop",
        "decided_by": "architect",
        "responsibilities": ["Process orders."],
        "modules": ["shop.Order"],
        "rules": [
            {
                "id": "FILE-SIZE",
                "kind": "limit",
                "source": {"include": [f"src/{name}"], "exclude": []},
                "metric": "physical_lines",
                "unit": "file",
                "max": 20,
                "rationale": "Bound source file length.",
                "provenance": ["archkeel.toml"],
                "decided_by": "architect",
            }
        ],
    }
    (root / ".archkeel.json").write_text(json.dumps(contract), encoding="utf-8")
    commit_tree(root)


@pytest.mark.parametrize("language", ["java", "kotlin"])
def test_written_calls_are_unresolved_and_change_no_verdict(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch, language: str
) -> None:
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    frames = []
    for name, source in zip(("calls", "quiet"), SOURCES[language], strict=True):
        root = tmp_path / name
        project(root, language, source)
        frames.append(json.loads(command(release_core, root, "--json").stdout)["frame"])
    # Only the code index has a consumer of the calls (AD-4465).
    for code_index in (False, True):
        request = {
            "protocol": "archkeel-core-scan-2",
            "root": str(tmp_path / "calls"),
            "config": "archkeel.toml",
            "discover_root": False,
            "mode": "discovery",
            "explorer": True,
            "code_index": code_index,
        }
        reply = subprocess.run(
            [release_core, "scan"],
            input=json.dumps(request),
            capture_output=True,
            text=True,
            check=True,
        )
        assert ("stock.reserve" in reply.stdout) is code_index
    calls, quiet = frames
    assert calls["rules"] == quiet["rules"]
    for key in ("gaps", "status"):
        assert calls["verification"].get(key) == quiet["verification"].get(key)

    with ExitStack() as lease:
        api = open_code_tools(
            ProjectRoot.of(tmp_path / "calls", None), release_core, False, None, lease
        )
        (method,) = [
            row for row in api.code_search("run")["items"] if row["name"].endswith(".Order.run")
        ]
        rows = api.code_search("", scope="calls")["items"]
        assert [row["line"] for row in rows] == [4, 5], rows
        for row in rows:
            assert row["resolution"] == "unresolved", row
            assert row["callee"] is None, row
            assert row["caller"] == method["id"], row
