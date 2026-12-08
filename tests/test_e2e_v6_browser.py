# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The vertical slice on the installed product: measure, design (MCP, Studio), implement, verify.

The fixture `fixtures/e2e-v6-python` holds an unwanted dependency: `cli` reaches `app.lib.internal`.
The steps, with the real Core, the real Writer and the installed wheel (`ARCHKEEL_E2E_WHEEL`):
1 discover the code. 2 draft the v6 tree and measure the unwanted dependency (rule, file, line).
3 an agent defines the typed public operation and the allowed dependency through the MCP tools.
4 a human opens the same revision in a real browser, then edits in Studio. 5 the files on disk.
6 authorization: MANUAL (see `test_the_authorization_step_is_manual`). 7 the access to the internal
fails. 8 the implementation of `cli` changes to call the published operation. 9 PASS. 10 Studio
shows the PASS now and the old FAIL measurement stays readable with its own revision.

The browser is the headless Chrome of the Studio harness (DevTools pipe; no Node, no Playwright).
No step grants access to the internal, and no step approves anything or sets `decided_by`.
"""

# ruff: noqa: F811, F401  (the fixtures of the workflow test are imported by name)
from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest
from explorer_authoring import Editor
from explorer_support import browser
from studio_dataset import READY
from test_e2e_v6_workflow import (
    CLI_NODE,
    FIXTURE,
    GOOD_MAIN,
    LIB_NODE,
    MAIN,
    RULE,
    Shop,
    call,
    install,
    post_edit,
    repository,
    violations,
)

PANEL = "document.getElementById('verification-status')?.dataset.status"
TYPED = {"parameters": [{"name": "amount", "type": "int"}], "returns": "bool"}


@pytest.fixture
def installed_only(install: Any) -> None:
    """The slice is the acceptance of the product: it runs on the wheel, not on the checkout."""
    if not str(install.cli[0]).endswith("/bin/archkeel"):
        pytest.skip("the slice runs on the installed wheel (ARCHKEEL_E2E_WHEEL)")


def draft(shop: Shop) -> None:
    """The v6 tree of the two components, and the rule that a person decides."""
    shop.edit("none", {"op": "init_contract", "id": "app", "responsibilities": ["Own the shop."]})
    for directory, name in (("src/app/lib", "lib"), ("src/app/cli", "cli")):
        added = {"op": "add_component", "directory": directory, "id": name, "responsibilities": []}
        assert shop.edit(shop.revision(), added)[0] == 0
    node = shop.root / ".archkeel.json"
    document = json.loads(node.read_text(encoding="utf-8"))
    node.write_text(json.dumps({**document, "rules": [RULE]}), encoding="utf-8")
    shop.git("add", "-A")
    shop.git("commit", "-qm", "draft contract tree")


def open_studio(page: Any, url: str) -> Editor:
    page.send("Page.navigate", url=url)
    page.wait(READY, 60)
    return Editor(page)


def open_verification(editor: Editor) -> None:
    editor.page.evaluate("document.getElementById('studio-more').open = true")
    editor.page.evaluate("document.getElementById('verification').open = true")


def test_the_vertical_slice_on_the_installed_wheel(
    repository: Shop, installed_only: None, tmp_path: Path
) -> None:
    shop, root = repository, repository.root

    # 1. Discover the existing code: no contract, observed structure only.
    with shop.studio("--discovery") as client:
        status, overview = call(client, "GET", "/api/v1/overview")
    assert status == 200 and overview["artifact"]["kind"] == "discovery", overview
    facts = overview["coverage"]["parts"][0]["facts"]
    assert facts["imports"] >= 1 and facts["symbols"] >= 3, facts
    assert not (root / ".archkeel.json").exists()

    # 2. Draft the v6 tree. The measurement names the unwanted dependency: rule, file, line.
    draft(shop)
    code, measured = shop.validate()
    assert code == 1 and measured["frame"]["rules"]["REQUIRES"][1] == "FAIL", measured
    [row] = violations(measured["frame"], "REQUIRES")
    assert (row["source"], row["places"]) == ("app.cli.main", [f"{MAIN}:1"]), row
    assert row["target"].startswith("app.lib.internal"), row
    with shop.studio_url() as url:
        before_snapshot = shop.snapshot
        assert before_snapshot is not None and before_snapshot.is_file()
        # The agent measures through MCP, from the same snapshot.
        tools = shop.mcp_tools()
        assert len(tools) == 22 and {"contract_revision", "contract_edit"} <= set(tools), tools
        found, before_verdict = shop.mcp(
            [("findings", {"rule": "REQUIRES"}), ("verdict", {})], before_snapshot
        )
    assert "REQUIRES" in json.dumps(found) and "main.py" in json.dumps(found), found
    before_text = json.dumps(before_verdict)

    # 3. The agent designs through the MCP tools: the typed public operation and the dependency.
    [revision] = shop.mcp([("contract_revision", {})])
    operation = {"name": "decide", "binding": "app.lib.impl:decide", "signature": TYPED}
    interface = {"op": "add_interface", "component": "lib", "id": "api", "operation": operation}
    grant = {
        "component": "lib",
        "rationale": "The command line decides through the library.",
        "through": ["api.decide"],
    }
    [first] = shop.mcp(
        [("contract_edit", {"expected_revision": revision["revision"], "edit": interface})]
    )
    assert first["outcome"] == "applied" and first["authorized"] is False, first
    [applied] = shop.mcp(
        [
            (
                "contract_edit",
                {
                    "expected_revision": first["revision"],
                    "edit": {"op": "add_grant", "component": "cli", "grant": grant},
                },
            )
        ]
    )
    assert applied["outcome"] == "applied" and applied["authorized"] is False, applied
    agent_revision = applied["revision"]
    assert shop.revision() == agent_revision, "MCP edit, then CLI read: one revision"

    # 4. The human opens the same revision in Studio, inspects it and edits in the browser.
    with shop.studio_url() as url, browser(tmp_path / "profile") as page:
        editor = open_studio(page, url)
        editor.tab("edit")
        editor.wait("document.getElementById('contract-edit') !== null")
        loaded = editor.text("ce-revision")
        assert agent_revision[:12] in loaded, (agent_revision, loaded)
        assert "protected Git review" in editor.text("ce-authorize")
        editor.fill("ce-component", "lib")
        editor.fill("ce-resp-text", "Decide whether an amount is accepted.")
        editor.press("ce-resp-add")
        editor.save()
        saved = editor.text("ce-revision")
    human_revision = shop.revision()
    assert human_revision != agent_revision and human_revision[:12] in saved, saved
    assert shop.mcp_revision() == human_revision, "Studio edit, then MCP read: one revision"
    status = shop.mcp([("contract_edit", {"expected_revision": agent_revision, "edit": interface})])
    assert (status[0]["outcome"], status[0]["cause"]) == ("refused", "stale"), status

    # 5. Save and reload the v6 tree: the files changed on disk, and the signature is typed.
    assert set(shop.git("diff", "--name-only").split()) == {LIB_NODE, CLI_NODE}
    lib = json.loads((root / LIB_NODE).read_text(encoding="utf-8"))
    assert "Decide whether an amount is accepted." in lib["responsibilities"]
    assert lib["provides"][0]["operations"][0]["signature"] == TYPED

    # 7. The contract grants `api.decide` only. The access to the internal still FAILS, in the
    # browser too, with the source place.
    requires = json.loads((root / CLI_NODE).read_text(encoding="utf-8"))["requires"]
    assert [need["through"] for need in requires] == [["api.decide"]]
    with shop.studio_url() as url, browser(tmp_path / "profile2") as page:
        editor = open_studio(page, url)
        open_verification(editor)
        editor.wait(f"{PANEL} === 'FAIL'", 120)
        editor.wait("document.querySelectorAll('#verification-findings li').length > 0")
        shown = editor.text("verification-findings")
        fail_snapshot = shop.snapshot
    assert "REQUIRES" in shown and "main.py" in shown, shown
    code, fails = shop.validate()
    [row] = violations(fails["frame"], "REQUIRES")
    assert code == 1 and row["places"] == [f"{MAIN}:1"], fails

    # 8. Refactor the implementation: `cli` calls the published operation; the contract is as is.
    contract = {n: (root / n).read_bytes() for n in (".archkeel.json", LIB_NODE, CLI_NODE)}
    (root / MAIN).write_text(GOOD_MAIN, encoding="utf-8")
    assert {n: (root / n).read_bytes() for n in contract} == contract

    # 9. PASS, by the command line and in the browser.
    code, fixed = shop.validate()
    gaps = fixed.get("frame", {}).get("explained") or fixed.get("frame", {}).get("gaps")
    assert code == 0 and fixed["frame"]["status"] == "PASS", (code, gaps, json.dumps(fixed)[:1500])
    with shop.studio_url() as url, browser(tmp_path / "profile3") as page:
        editor = open_studio(page, url)
        open_verification(editor)
        editor.wait(f"{PANEL} === 'PASS'", 120)
        after_snapshot = shop.snapshot
    assert after_snapshot != fail_snapshot

    # 10. Before and after. The new snapshot says PASS. The old one still reads as the old FAIL.
    [after_verdict, old_verdict] = [
        shop.mcp([("verdict", {})], after_snapshot)[0],
        shop.mcp([("verdict", {})], fail_snapshot)[0],
    ]
    assert "PASS" in json.dumps(after_verdict), after_verdict
    assert "FAIL" in json.dumps(old_verdict), old_verdict
    assert after_verdict != old_verdict
    assert "FAIL" in before_text

    # Negative check: no grant reaches an internal, now or before.
    final = json.loads((root / CLI_NODE).read_text(encoding="utf-8"))
    assert "internal" not in json.dumps(final["requires"])
    assert "internal" not in json.dumps(json.loads((root / ".archkeel.json").read_text()))
