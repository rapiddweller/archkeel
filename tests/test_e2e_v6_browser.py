# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The vertical slice on the installed product: measure, design (MCP, Studio), implement, verify.

The fixture `fixtures/e2e-v6-python` holds an unwanted dependency: `cli` reaches `app.lib.internal`.
The steps, with the real Core, the real Writer and the installed wheel (`ARCHKEEL_E2E_WHEEL`):
1 discover the code. 2 draft the Python skeleton into `--out`, then initialize the v6 tree
with test rules through the Writer and measure the unwanted dependency (rule, file, line).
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
import re
from http.client import HTTPConnection
from pathlib import Path
from typing import Any
from urllib.parse import urlparse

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
TYPED = {"parameters": [{"name": "amount", "type": "integer"}], "returns": "bool"}
SIGNATURE_RULE = {
    "id": "SIG",
    "kind": "signature_conformity",
    "rationale": "A declared signature agrees with the measured one.",
    "provenance": ["docs/architecture.md"],
    "decided_by": "architect",
}


@pytest.fixture
def installed_only(install: Any) -> None:
    """The slice is the acceptance of the product: it runs on the wheel, not on the checkout."""
    if not str(install.cli[0]).endswith("/bin/archkeel"):
        pytest.skip("the slice runs on the installed wheel (ARCHKEEL_E2E_WHEEL)")


def draft(shop: Shop) -> None:
    """Initialize through the Writer (`init_contract`, `add_component`): the two components.

    A person then writes the rule: the Writer has no rule edit.
    """
    shop.edit("none", {"op": "init_contract", "id": "app", "responsibilities": ["Own the shop."]})
    for directory, name in (("src/app/lib", "lib"), ("src/app/cli", "cli")):
        added = {"op": "add_component", "directory": directory, "id": name, "responsibilities": []}
        assert shop.edit(shop.revision(), added)[0] == 0
    node = shop.root / ".archkeel.json"
    document = json.loads(node.read_text(encoding="utf-8"))
    node.write_text(json.dumps({**document, "rules": [RULE, SIGNATURE_RULE]}), encoding="utf-8")
    shop.git("add", "-A")
    shop.git("commit", "-qm", "draft contract tree")


def read_verification(url: str) -> dict[str, Any]:
    """The published verification of the running Studio (the page reads the same route)."""
    parsed = urlparse(url)
    assert parsed.port is not None
    client = HTTPConnection(parsed.hostname or "127.0.0.1", parsed.port, timeout=120)
    status, answer = call(client, "GET", "/api/v1/verification")
    assert status == 200, answer
    return answer  # type: ignore[no-any-return]


def evaluated_contract_revision(published: dict[str, Any]) -> str:
    revision = published["verification"]["revision"]["contract_revision"]
    assert isinstance(revision, str) and re.fullmatch(r"[0-9a-f]{64}", revision), published
    return revision


@pytest.mark.parametrize("revision", [None, "", "a" * 12, "g" * 64])
def test_wheel_evaluated_revision_refuses_missing_or_partial_identity(revision: str | None) -> None:
    with pytest.raises(AssertionError):
        evaluated_contract_revision({"verification": {"revision": {"contract_revision": revision}}})
    with pytest.raises(KeyError):
        evaluated_contract_revision(
            {"evaluated_revision": "a" * 64, "verification": {"revision": {}}}
        )
    assert (
        evaluated_contract_revision({"verification": {"revision": {"contract_revision": "a" * 64}}})
        == "a" * 64
    )
    assert (
        evaluated_contract_revision(
            {"verification": {"revision": {"contract_revision": "a" * 12 + "b" * 52}}}
        )
        != "a" * 64
    )


def open_studio(page: Any, url: str) -> Editor:
    page.send("Page.navigate", url=url)
    page.wait(READY, 60)
    return Editor(page)


def open_verification(editor: Editor) -> None:
    editor.page.evaluate("document.getElementById('studio-more').open = true")
    editor.page.evaluate("document.getElementById('verification').open = true")


def test_the_vertical_slice_discovery_then_a_draft_contract_on_the_installed_wheel(
    repository: Shop, installed_only: None, tmp_path: Path
) -> None:
    shop, root = repository, repository.root

    # 1. Discover the existing code: no contract, observed structure only.
    with shop.studio("--discovery") as client:
        status, overview = call(client, "GET", "/api/v1/overview")
        _, shown = call(client, "GET", "/api/v1/verification")
        _, verdict = call(client, "GET", "/api/v1/verdict")
    assert shown["kind"] == "discovery" and shown["verification"] is None, shown
    assert verdict["status"] is None, verdict
    assert status == 200 and overview["artifact"]["kind"] == "discovery", overview
    facts = overview["coverage"]["parts"][0]["facts"]
    assert facts["imports"] >= 1 and facts["symbols"] >= 3, facts
    # Discovery publishes observed facts and no verdict: nothing to pass or fail.
    assert overview["coverage"]["verdict"] is None and overview["coverage"]["observed_only"], (
        overview
    )
    assert not (root / ".archkeel.json").exists()

    # 2. `archkeel init` drafts the Python skeleton cleanly into `--out` without touching `root`.
    init_out = tmp_path / "init-draft"
    code, out, err = shop.run("init", "--root", str(root), "--out", str(init_out))
    assert code == 0, out + err
    assert (init_out / "archkeel.toml").is_file() and (init_out / ".archkeel.json").is_file()
    assert not (root / ".archkeel.json").exists()
    # Initialize through the Writer. Only a DRAFT contract gives a verdict: its measurement
    # names the unwanted dependency (rule, file, line).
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
        assert {
            "contract_edit_schema",
            "contract_revision",
            "contract_read",
            "contract_edit",
            "rescan",
            "relationship_review",
            "session_info",
        } <= set(tools), tools
        assert "comparison" not in tools, "Target mode has no verification runs to compare"
        [found] = shop.mcp([("findings", {"rule": "REQUIRES"})], before_snapshot)
    assert "REQUIRES" in json.dumps(found) and "main.py" in json.dumps(found), found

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
    assert first["outcome"] == "applied" and first["authorized"] is False, first["message"]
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
    # DECLARED signature: the contract holds it, as the agent wrote it.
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
        fail_published = read_verification(url)
        fail_run = fail_published["verification"]
    assert "REQUIRES" in shown and "main.py" in shown, shown
    assert fail_run["status"] == "FAIL", fail_run
    # MEASURED signature: the collector read `decide(amount: int) -> bool` from the code.
    [measured] = [
        item
        for item in shop.mcp([("search", {"text": "decide"})], fail_snapshot)[0]["items"]
        if item.get("qualified_name") == "app.lib.impl.decide"
    ]
    assert [(p["name"], p["annotation"]) for p in measured["parameters"]] == [("amount", "int")]
    assert measured["returns"] == "bool" and measured["signature_complete"] is True, measured
    code, fails = shop.validate()
    [row] = violations(fails["frame"], "REQUIRES")
    assert code == 1 and row["places"] == [f"{MAIN}:1"], fails
    assert fails["frame"]["rules"]["SIG"][1] == "PASS", fails

    # 8. Refactor the implementation: `cli` calls the published operation; the contract is as is.
    contract = {n: (root / n).read_bytes() for n in (".archkeel.json", LIB_NODE, CLI_NODE)}
    (root / MAIN).write_text(GOOD_MAIN, encoding="utf-8")
    assert {n: (root / n).read_bytes() for n in contract} == contract

    # 9. The SAME contract revision now gives PASS: only the implementation changed.
    with shop.studio_url() as url, browser(tmp_path / "profile3") as page:
        editor = open_studio(page, url)
        open_verification(editor)
        editor.wait(f"{PANEL} !== null && {PANEL} !== 'running'", 120)
        pass_published = read_verification(url)
        pass_run = pass_published["verification"]
        after_snapshot = shop.snapshot
    # The two runs evaluated the same contract revision: the one that the CLI reads now.
    evaluated = evaluated_contract_revision(fail_published)
    assert evaluated == evaluated_contract_revision(pass_published)
    assert after_snapshot != fail_snapshot, "the FAIL run keeps its own snapshot"
    # The frame names the architecture by the revision of the whole tree (`contract_revision`).
    # The Writer's revision is `<tree revision>:<layout revision>`. The frame carries the first
    # part, whole: equal at FAIL and at the next run, and equal to the tree part that the Writer,
    # Studio, the CLI and MCP read. A layout-only edit changes the second part only.
    code, again = shop.validate()
    assert code == 0, again
    revisions = [fails["frame"]["contract_revision"], again["frame"]["contract_revision"]]
    tree, _, layout_part = shop.revision().partition(":")
    assert revisions[0] == revisions[1] == tree == evaluated, (revisions, tree, evaluated)
    assert all(
        frame["verification"]["revision"]["contract_revision"] == evaluated
        for frame in (fails["frame"], again["frame"])
    )
    assert shop.mcp_revision() == shop.revision()
    layout = {"op": "set_layout", "positions": [{"id": "lib", "x": 10.0, "y": 20.0}]}
    assert shop.edit(shop.revision(), layout)[0] == 0
    _, moved = shop.validate()
    assert moved["frame"]["contract_revision"] == revisions[0], "a layout edit moved the revision"
    assert (
        shop.revision().partition(":")[0] == tree
        and layout_part != shop.revision().partition(":")[2]
    )
    # ENFORCED conformity: the Eval verdict. Until S8 is ported (`iface-1`) it is UNKNOWN and the
    # candidate is PARTIAL: the typed interface is declared and measured, not yet enforced.
    kinds = [gap["kind"] for gap in pass_run["gaps"]]
    assert "contract_hygiene_not_ported" not in kinds, (
        "PARTIAL: the signature conformity (S8) is not enforced yet; declared and measured only",
        pass_run["status"],
        kinds,
    )
    assert pass_run["status"] == "PASS", pass_run["status"]
    code, fixed = shop.validate()
    assert code == 0 and fixed["frame"]["status"] == "PASS", fixed
    assert fixed["frame"]["rules"]["SIG"][1] == "PASS", fixed

    # 10. Before and after, from the two kept snapshots: the old one still reads FAIL.
    after_verdict = shop.mcp([("verdict", {})], after_snapshot)[0]
    old_verdict = shop.mcp([("verdict", {})], fail_snapshot)[0]
    assert "PASS" in json.dumps(after_verdict), after_verdict
    assert "FAIL" in json.dumps(old_verdict), old_verdict
    assert after_verdict != old_verdict

    # Negative check: no grant reaches an internal, now or before.
    final = json.loads((root / CLI_NODE).read_text(encoding="utf-8"))
    assert "internal" not in json.dumps(final["requires"])
    assert "internal" not in json.dumps(json.loads((root / ".archkeel.json").read_text()))

    # A signature mismatch must fail the individual rule with observed evidence.
    implementation = root / "src/app/lib/impl.py"
    original = implementation.read_text(encoding="utf-8")
    assert "amount: int" in original
    implementation.write_text(original.replace("amount: int", "amount: str"), encoding="utf-8")
    code, mismatch = shop.validate()
    assert code == 1 and mismatch["frame"]["rules"]["SIG"][1] == "FAIL", mismatch
    [signature] = violations(mismatch["frame"], "SIG")
    assert "declared integer, measured str" in signature["target"], signature
    assert signature["places"] == ["src/app/lib/impl.py:1"], signature
