# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The tree lists components. Modules, operations, data types and source are reachable from one."""

from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import pytest
from explorer_support import browser
from studio_dataset import READY

from archkeel.cli.core_explorer_http import _ExplorerServer
from archkeel.explorer.snapshot.store import SnapshotIdentity, publish_snapshot
from archkeel.explorer_queries import populate

pytestmark = pytest.mark.usefixtures("studio_assets")

CODE = "def run(value):\n    return Result(value)\n\n\nclass Result:\n    pass\n"


def test_module_operation_data_type_and_source_are_reachable_from_a_component(
    tmp_path: Path,
) -> None:
    (tmp_path / "core").mkdir()
    (tmp_path / "core/api.py").write_text(CODE)
    topology = {
        "version": 1,
        "components": [
            {"id": "core", "name": "Core", "parent": None, "public": ["pkg.core.api.run"]}
        ],
        "modules": [{"name": "pkg.core.api", "component": "core", "path": "core/api.py"}],
        "edges": [],
        "locations": {
            "E1": {"path": "core/api.py", "line": 1},
            "E2": {"path": "core/api.py", "line": 5},
        },
        "explorer": [
            {
                "language": "python",
                "symbols": [
                    {
                        "id": "run",
                        "module": "pkg.core.api",
                        "kind": "function",
                        "qualified_name": "pkg.core.api.run",
                        "evidence_ids": ["E1"],
                    },
                    {
                        "id": "Result",
                        "module": "pkg.core.api",
                        "kind": "class",
                        "qualified_name": "pkg.core.api.Result",
                        "evidence_ids": ["E2"],
                    },
                ],
            }
        ],
    }
    snapshot = tmp_path / "navigation.sqlite"
    publish_snapshot(
        snapshot,
        SnapshotIdentity("revision", "contract", "source"),
        lambda db: populate(db, topology, tmp_path),
        "UNKNOWN",
    )
    with _ExplorerServer(snapshot, tmp_path, 0) as server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        try:
            with browser(tmp_path / "profile") as page:
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                page.wait(READY)
                card = "document.querySelector('[data-id=\"%s\"] .ak-wb-card-button')"
                item = '[role=treeitem][data-component-id="component:core"]'
                tree = f"document.querySelector('{item}')"
                assert page.wait(tree + " !== null"), "the tree lists the component"
                page.wait((card % "component:core") + " !== null")
                # Component -> module: the scope view of the component draws its modules.
                page.evaluate((card % "component:core") + ".focus()")
                page.press("Enter")
                module = """document.querySelector('li[data-id="module:pkg.core.api"]')"""
                page.wait(module + " !== null")
                page.evaluate("document.querySelector('.ak-structure-details summary').click()")
                untargeted = page.evaluate(
                    "[...document.querySelectorAll('.ak-structure-details dt')]"
                    ".find(term => term.textContent === 'Untargeted sites')?.nextElementSibling"
                    "?.textContent"
                )
                assert untargeted == "0"
                page.evaluate(module + ".querySelector('.ak-inventory-item').focus()")
                page.press(" ")
                page.wait(
                    "document.getElementById('selection-details').textContent.includes('api.py')"
                )
                # Module -> operation and data type: the scope view of the module draws both.
                page.evaluate(module + ".querySelector('.ak-inventory-open').focus()")
                page.press(" ")
                symbol = "document.querySelector('.ak-wb-card [aria-label$=\"%s\"]')"
                page.wait((symbol % "function") + " !== null")
                assert page.evaluate((symbol % "class") + " !== null"), "the data type is drawn"
                # Operation -> source evidence: the Inspector opens the source of the declaration.
                page.evaluate((symbol % "function") + ".click()")
                page.wait(
                    "document.querySelector('#selection-details .source button')"
                    "?.textContent === 'Open source'"
                )
                page.evaluate("document.querySelector('#selection-details .source button').click()")
                excerpt = "document.querySelector('#selection-details .source')?.textContent"
                page.wait(f"{excerpt}.includes('return Result(value)')")
        finally:
            server.shutdown()
            running.result(timeout=5)
