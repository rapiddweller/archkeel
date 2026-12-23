# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Follow declarations into Studio and keep runtime evidence separate from file limits."""

import json
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from urllib.error import HTTPError
from urllib.parse import urlencode
from urllib.request import urlopen

import pytest
from corpus_support import commit_tree

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.explorer.http.server import _ExplorerServer
from archkeel.explorer.publish.current_store import current_store


@pytest.mark.parametrize(
    ("language", "extension", "source", "runtime_status"),
    [
        (
            "java",
            "java",
            "package shop;\nclass PaymentService {\n    void execute() {}\n}\n",
            "UNKNOWN",
        ),
        (
            "kotlin",
            "kt",
            "package shop\nclass PaymentService {\n    fun execute() {}\n}\n",
            "UNKNOWN",
        ),
        ("dart", "dart", "// Orders\nclass PaymentService {\n    void execute() {}\n}\n", "PASS"),
    ],
)
def test_studio_links_method_to_checked_input(
    tmp_path: Path,
    release_core: Path,
    language: str,
    extension: str,
    source: str,
    runtime_status: str,
) -> None:
    root = tmp_path / "shop"
    path = f"src/Orders.{extension}"
    file = root / path
    file.parent.mkdir(parents=True)
    file.write_text(source, encoding="utf-8")
    (root / "archkeel.toml").write_text(
        f'[scan]\nlanguage = "{language}"\nroots = ["src"]\nnamespace = "shop"\n',
        encoding="utf-8",
    )
    (root / ".archkeel.json").write_text(
        json.dumps(
            {
                "schema": "archkeel-contract-6",
                "id": "shop",
                "decided_by": "architect",
                "responsibilities": ["Process payments."],
                "modules": ["shop.Orders"],
                "rules": [
                    {
                        "id": "FILE-SIZE",
                        "kind": "limit",
                        "source": {"include": [path], "exclude": []},
                        "metric": "physical_lines",
                        "unit": "file",
                        "max": 10,
                        "rationale": "Bound source file length.",
                        "provenance": ["archkeel.toml"],
                        "decided_by": "architect",
                    }
                ],
            }
        ),
        encoding="utf-8",
    )
    if language == "dart":
        (root / "pubspec.yaml").write_text(
            'name: shop\nenvironment:\n  sdk: ">=3.0.0 <4.0.0"\n', encoding="utf-8"
        )
    commit_tree(root)
    store = current_store(
        ProjectRoot.of(root, None), release_core, discovery=False, cache=tmp_path / "cache"
    )
    with _ExplorerServer(store.base_path, root, 0) as server, ThreadPoolExecutor() as pool:
        base = f"http://127.0.0.1:{server.server_port}/api/v1"

        def get(operation: str, **args: str) -> dict:
            with urlopen(f"{base}/{operation}?{urlencode(args)}", timeout=10) as response:
                return json.load(response)

        running = pool.submit(server.serve_forever, 0.01)
        try:
            page = get("map", parent="module:shop.Orders", view="contents")
            (part,) = page["coverage"]["parts"]
            assert part["language"] == language
            assert part["facts"]["symbols"] >= 2
            if language in {"java", "kotlin"}:
                # A missing stream must not appear as a complete inventory of zero calls.
                assert part["facts"]["calls"] is None
            classes = page["items"]
            (service,) = [item for item in classes if item["name"] == "shop.Orders.PaymentService"]
            assert service["kind"] == "class"
            (site,) = service["declaration_evidence"]
            assert (site["path"], site["line"]) == (path, 2)
            members = get("map", parent=service["id"], view="contents")["items"]
            (method,) = [item for item in members if item["name"] == f"{service['name']}.execute"]
            assert method["kind"] == "method"
            (anchor,) = method["declaration_evidence"]
            assert (anchor["path"], anchor["line"]) == (path, 3)
            excerpt = get("source", reference=anchor["reference"], start="3", limit="1")
            assert excerpt["lines"] == [source.splitlines()[2]]

            rules = {row["rule"]: row["status"] for row in get("rules")["items"]}
            assert rules["FILE-SIZE"] == "PASS", rules
            assert rules["FIXED-RUNTIME-LOAD"] == runtime_status, rules
            assert rules["WINDOWS-ACCEPTED"] == runtime_status, rules

            file.unlink()
            with pytest.raises(HTTPError) as missing:
                get("source", reference=anchor["reference"])
            assert missing.value.code == 409
        finally:
            server.shutdown()
            running.result(timeout=5)
