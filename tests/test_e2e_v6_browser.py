# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The v6 workflow in a real browser against the installed product.

It shares the fixture, the install (`ARCHKEEL_E2E_WHEEL`: a clean venv that holds the wheel) and
the helpers of `test_e2e_v6_workflow`. `archkeel studio` runs from the install. The browser is the
headless Chrome of the Studio harness (`explorer_support.Browser`, the DevTools pipe; no Node).

Step 8, the protected Git authorization, stays MANUAL: Studio shows the procedure and never claims
it (`ce-authorize`). The test never approves anything and never changes `decided_by`.
"""

# ruff: noqa: F811, F401  (the fixtures of the workflow test are imported by name)
from __future__ import annotations

import json
import shutil
from pathlib import Path
from typing import Any

import pytest
from explorer_authoring import Editor
from explorer_support import browser
from studio_dataset import READY
from test_e2e_v6_workflow import (
    FIXTURE,
    RULE,
    SHORTCUT,
    Shop,
    install,
    repository,
    violations,
)

PANEL = "document.getElementById('verification-status')?.dataset.status"
LIB = "src/app/lib/.archkeel.json"
CLI = "src/app/cli/.archkeel.json"


def open_verification(editor: Editor) -> None:
    editor.page.evaluate("document.getElementById('studio-more').open = true")
    editor.page.evaluate("document.getElementById('verification').open = true")


@pytest.fixture
def installed_only(install: Any) -> None:  # noqa: F811
    """The browser flow is the acceptance of the product: it runs on the wheel, not the checkout."""
    if not str(install.cli[0]).endswith("/bin/archkeel"):
        pytest.skip("the browser flow runs on the installed wheel (ARCHKEEL_E2E_WHEEL)")


def draft(shop: Shop) -> None:
    """Steps 1-2: discovery and the v6 draft, then the rule that a person decides."""
    shop.edit("none", {"op": "init_contract", "id": "app", "responsibilities": ["Own the shop."]})
    for directory, name in (("src/app/lib", "lib"), ("src/app/cli", "cli")):
        added = {"op": "add_component", "directory": directory, "id": name, "responsibilities": []}
        assert shop.edit(shop.revision(), added)[0] == 0
    node = shop.root / ".archkeel.json"
    document = json.loads(node.read_text(encoding="utf-8"))
    node.write_text(json.dumps({**document, "rules": [RULE]}), encoding="utf-8")
    shop.git("add", "-A")
    shop.git("commit", "-qm", "draft contract tree")


def edit_in_browser(editor: Editor) -> str:
    """Step 3: a typed public interface and its dependency, entered in Studio. Returns the text."""
    editor.fill("ce-component", "lib")
    editor.fill("ce-resp-text", "Decide whether an amount is accepted.")
    editor.press("ce-resp-add")
    editor.fill("ce-if-id", "api")
    editor.fill("ce-op-name", "decide")
    editor.fill("ce-op-binding", "app.lib.impl:decide")
    editor.fill("ce-op-params", "amount: int")
    editor.fill("ce-op-returns", "bool")
    editor.press("ce-if-add")
    editor.save()
    editor.fill("ce-component", "cli")
    editor.fill("ce-resp-text", "Run the shop.")
    editor.press("ce-resp-add")
    editor.save()
    editor.fill("ce-component", "cli")
    editor.fill("ce-grant-provider", "lib")
    editor.choose_many("ce-grant-through", ["api.decide"])
    editor.fill("ce-grant-rationale", "The command line decides through the library.")
    editor.press("ce-grant-add")
    editor.save()
    seen = {
        name: editor.text(name) for name in ("ce-state", "ce-pending", "ce-refusal", "ce-revision")
    }
    assert seen["ce-state"].startswith("Saved"), seen
    return editor.text("ce-revision")


def test_the_browser_workflow_on_the_installed_wheel(
    repository: Shop,
    installed_only: None,
    tmp_path: Path,  # noqa: F811
) -> None:
    shop, root = repository, repository.root
    draft(shop)
    baseline = shop.revision()

    # Step 3-4: edit in Studio; the saved files differ on disk.
    with shop.studio_url() as url, browser(tmp_path / "profile") as page:
        page.send("Page.navigate", url=url)
        page.wait(READY, 60)
        editor = Editor(page)
        editor.tab("edit")
        editor.wait("document.getElementById('contract-edit') !== null")
        shown = edit_in_browser(editor)
        # Step 8: Studio shows the authorization procedure and claims no authorization.
        assert "protected Git review" in editor.text("ce-authorize")
        assert "draft intent only" in shown, shown
        # Step 5: the valid architecture passes in the same page, with no restart.
        open_verification(editor)
        editor.wait(f"{PANEL} === 'PASS'", 120)
    assert set(shop.git("diff", "--name-only").split()) == {LIB, CLI}
    operation = json.loads((root / LIB).read_text(encoding="utf-8"))["provides"][0]["operations"][0]
    assert operation["name"] == "decide" and operation["binding"] == "app.lib.impl:decide"
    assert operation["signature"], "the typed signature is persisted"

    # Step 4: Studio, CLI and MCP read one revision.
    revision = shop.revision()
    assert revision != baseline and revision[:12] in shown
    assert shop.mcp_revision() == revision
    code, valid = shop.validate()
    assert code == 0 and valid["frame"]["status"] == "PASS", valid

    # Step 6: an intentionally forbidden dependency: Studio shows rule, file and line.
    shutil.copyfile(FIXTURE / SHORTCUT, root / SHORTCUT)
    with shop.studio_url() as url, browser(tmp_path / "profile2") as page:
        page.send("Page.navigate", url=url)
        page.wait(READY, 60)
        editor = Editor(page)
        open_verification(editor)
        editor.wait(f"{PANEL} === 'FAIL'", 120)
        editor.wait("document.querySelectorAll('#verification-findings li').length > 0")
        findings = editor.text("verification-findings")
    assert "REQUIRES" in findings and "shortcut.py" in findings, findings
    code, broken = shop.validate()
    assert code == 1 and violations(broken["frame"], "REQUIRES")[0]["places"] == [f"{SHORTCUT}:1"]

    # Step 7: correct the implementation (remove the source file); the contract stays as it is.
    contract = {name: (root / name).read_bytes() for name in (LIB, CLI, ".archkeel.json")}
    (root / SHORTCUT).unlink()
    assert {name: (root / name).read_bytes() for name in contract} == contract
    with shop.studio_url() as url, browser(tmp_path / "profile3") as page:
        page.send("Page.navigate", url=url)
        page.wait(READY, 60)
        editor = Editor(page)
        open_verification(editor)
        editor.wait(f"{PANEL} === 'PASS'", 120)
    code, fixed = shop.validate()
    assert code == 0 and fixed["frame"]["status"] == "PASS", fixed
