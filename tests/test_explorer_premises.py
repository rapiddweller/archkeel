# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Read the same verdict and premise from the CLI, Studio and MCP (AD-1960)."""

import json
import sqlite3
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import pytest
from explorer_support import browser
from test_cli_core_only_scan import command
from test_cli_typescript_window_patterns import (
    ACCEPTANCE,
    BODY,
    browser_project,
    entry,
    scan,
    write_pattern,
)

from archkeel import explorer_mcp
from archkeel.cli import core_explorer, core_only
from archkeel.cli.core_arguments import OutputMode, parse
from archkeel.cli.core_explorer_http import _ExplorerServer
from archkeel.explorer_queries import populate, query
from archkeel.explorer_store import SnapshotIdentity, publish_snapshot


def _snapshot(core: Path, cache: Path, root: Path, patch: pytest.MonkeyPatch) -> Path:
    launches = []
    patch.setattr(core_only, "locate_core", lambda: core)
    patch.setenv("XDG_CACHE_HOME", str(cache))
    patch.setattr(core_explorer, "launch", lambda *args: launches.append(args) or 0)
    options = parse(["explore", "--root", str(root), "--no-open", "--no-scip"])
    assert core_only._explore(options, OutputMode.TEXT) == 0
    options, _, project, binary, run, render = launches[0]
    path, _, _ = core_explorer._prepare_snapshot(options, project, binary, run, observed=False)
    assert render is not None
    return path


def _mcp_verdicts(path: Path, root: Path) -> tuple[dict[str, object], dict[str, object]]:
    tools = {}

    class Server:
        def tool(self, callback):
            tools[callback.__name__] = callback

    explorer_mcp._verdict_tools(Server(), path, root)
    return tools["rules"](), tools["verdict"]()


def _studio_rules(path: Path, root: Path, profile: Path) -> tuple[str, list[str]]:
    with _ExplorerServer(path, root, None, 0) as server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        try:
            with browser(profile) as page:
                page.send("Page.setLifecycleEventsEnabled", enabled=True)
                navigation = page.send(
                    "Page.navigate", url=f"http://127.0.0.1:{server.server_port}/"
                )
                page.wait_for_load(navigation["loaderId"])
                page.evaluate("""new Promise((done) => {
                    const ready = () => document.querySelector('#map[aria-pressed="true"]');
                    if (ready()) return done();
                    const observer = new MutationObserver(() => {
                        if (ready()) { observer.disconnect(); done(); }
                    });
                    observer.observe(document.documentElement, { attributes: true, subtree: true });
                })""")
                page.evaluate("""new Promise((done) => {
                    const rows = document.getElementById('rule-rows');
                    const observer = new MutationObserver(() => {
                        if (rows.querySelector('li')) { observer.disconnect(); done(); }
                    });
                    observer.observe(rows, { childList: true });
                    document.querySelector('#rule-verdicts summary').click();
                })""")
                return (
                    page.evaluate("document.querySelector('#rule-summary').textContent"),
                    page.evaluate(
                        "[...document.querySelectorAll('#rule-rows li')]"
                        ".map(row => row.textContent)"
                    ),
                )
        finally:
            server.shutdown()
            running.result(timeout=5)


@pytest.mark.parametrize("approval", ["unapproved", "approved", "stale"])
def test_core_verdicts_agree_across_the_surfaces(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch, approval: str
) -> None:
    root = browser_project(tmp_path / "project")
    if approval != "unapproved":
        write_pattern(root, entry(root, scan(release_core, root)))
    if approval == "stale":
        earlier = _snapshot(release_core, tmp_path / "earlier", root, monkeypatch)
        assert query(earlier, root, "verdict", {})["label"] == "PASS under premise P-PAGE-GLOBALS"
        (root / "app.js").write_text(BODY + "\n")
    document = json.loads(command(release_core, root, "--json").stdout)
    cli = {row["rule"]: row for row in document["rule_verdicts"]}
    approved = approval == "approved"
    expected = {
        "FIXED-RUNTIME-LOAD": ("PASS", []),
        ACCEPTANCE: (
            "PASS under premise P-PAGE-GLOBALS" if approved else "UNKNOWN",
            ["P-PAGE-GLOBALS"] if approved else [],
        ),
    }
    text = command(release_core, root, "--text", "--all").stdout
    for rule, (label, ids) in expected.items():
        assert (cli[rule]["label"], cli[rule]["premise_ids"]) == (label, ids)
        assert f"{rule}: {label}\n" in text
    if approval == "stale":
        [window] = document["frame"]["windows"][ACCEPTANCE]
        assert window["action"].startswith("Entry stale")
        assert cli[ACCEPTANCE]["reason"] == window["action"]
        assert window["action"] in text
        cached_rules, cached_verdict = _mcp_verdicts(earlier, root)
        cached_rule = next(row for row in cached_rules["items"] if row["rule"] == ACCEPTANCE)
        for row in (cached_rule, cached_verdict):
            assert (row["label"], row["premise_ids"]) == ("UNKNOWN", [])
            assert "changed" in row["reason"]
        summary, shown = _studio_rules(earlier, root, tmp_path / "earlier-browser")
        assert summary == "UNKNOWN · " + cached_verdict["reason"]
        assert ACCEPTANCE + ": UNKNOWN · " + cached_rule["reason"] in shown

    path = _snapshot(release_core, tmp_path / "cache", root, monkeypatch)
    mcp_rules, mcp_verdict = _mcp_verdicts(path, root)
    assert {row["rule"]: row for row in mcp_rules["items"]} == cli
    for field in ("status", "label", "premise_ids"):
        assert mcp_rules["verdict"][field] == mcp_verdict[field] == document[field]
    summary, shown = _studio_rules(path, root, tmp_path / "profile")
    assert summary == document["label"]
    for rule, (label, _) in expected.items():
        suffix = " · " + cli[rule]["reason"] if cli[rule].get("reason") else ""
        assert rule + ": " + label + suffix in shown


def test_a_snapshot_without_premise_data_never_asserts_pass(tmp_path: Path) -> None:
    path = tmp_path / "legacy.sqlite3"

    def build(db: sqlite3.Connection) -> None:
        populate(db, {"version": 1, "components": [], "modules": [], "edges": []}, tmp_path)
        db.execute("INSERT INTO verdict VALUES ('PASS',0,0,0,NULL)")
        db.execute(
            "INSERT INTO rule_verdict VALUES (?,?)",
            ("R", json.dumps({"rule": "R", "kind": "layer_order", "status": "PASS", "windows": 0})),
        )
        db.execute(
            "INSERT INTO rule_verdict VALUES (?,?)",
            ("S", json.dumps({"rule": "S", "status": "PASS", "premise_ids": ["P-OLD"]})),
        )

    publish_snapshot(path, SnapshotIdentity("old", "contract", "source"), build, "complete")
    with sqlite3.connect(path) as db:
        db.execute("PRAGMA user_version=7")
    verdict = query(path, tmp_path, "verdict", {})
    assert (verdict["status"], verdict["label"], verdict["exit_code"]) == ("UNKNOWN", "UNKNOWN", 2)
    assert verdict["premise_ids"] is None
    assert verdict["recorded_status"] == "PASS"
    rule, historical = query(path, tmp_path, "rules", {})["items"]
    assert rule["status"] == rule["label"] == "UNKNOWN"
    assert rule["premise_ids"] is None
    assert historical["status"] == "UNKNOWN"
    assert historical["recorded_premise_ids"] == ["P-OLD"]


def test_a_snapshot_without_launch_input_records_withholds_an_approval(tmp_path: Path) -> None:
    path = tmp_path / "legacy.sqlite3"
    view = {"status": "PASS", "label": "PASS under premise P-OLD", "premise_ids": ["P-OLD"]}

    def build(db: sqlite3.Connection) -> None:
        populate(db, {"version": 1, "components": [], "modules": [], "edges": []}, tmp_path)
        db.execute("DROP TABLE pattern_input")
        db.execute("INSERT INTO verdict VALUES ('PASS',0,0,0,NULL)")
        db.execute("INSERT INTO verdict_view VALUES (?)", (json.dumps(view),))
        db.execute("INSERT INTO rule_verdict VALUES (?,?)", ("R", json.dumps(view | {"rule": "R"})))

    publish_snapshot(path, SnapshotIdentity("old", "contract", "source"), build, "complete")
    with sqlite3.connect(path) as db:
        db.execute("PRAGMA user_version=8")

    rules, verdict = _mcp_verdicts(path, tmp_path)
    assert rules["freshness"] == verdict["freshness"] == "unverified"
    [rule] = rules["items"]
    for row in (rule, verdict):
        assert (row["status"], row["label"], row["premise_ids"]) == ("UNKNOWN", "UNKNOWN", [])
        assert row["recorded_premise_ids"] == ["P-OLD"]
        assert "does not record launch inputs" in row["reason"]


@pytest.mark.parametrize("create_absent_input", [True, False], ids=["create", "delete"])
def test_snapshot_rechecks_exact_launch_inputs(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch, create_absent_input: bool
) -> None:
    root = browser_project(tmp_path / "project")
    with (root / ".git/info/exclude").open("a") as ignore:
        ignore.write("\n/aux.js\n/disabled.js\n")
    (root / "aux.js").write_text(BODY)
    pattern = entry(
        root,
        scan(release_core, root),
        inputs=("app.js", "index.html", "aux.js"),
        absent_inputs=("disabled.js",),
    )
    write_pattern(root, pattern)
    collected = scan(release_core, root)["self_test"]["collect"]
    assert collected["pattern_inputs"] == sorted(
        [[name, digest] for name, digest in pattern["browser"]["inputs"].items()]
        + [["disabled.js", None]]
    )
    path = _snapshot(release_core, tmp_path / "cache", root, monkeypatch)
    verdict = query(path, root, "verdict", {})
    assert (verdict["freshness"], verdict["label"]) == (
        "fresh",
        "PASS under premise P-PAGE-GLOBALS",
    )

    if create_absent_input:
        (root / "disabled.js").write_text("")
    else:
        (root / "aux.js").unlink()
    assert scan(release_core, root)["rules"][ACCEPTANCE][1] == "UNKNOWN"
    rules, verdict = _mcp_verdicts(path, root)
    assert rules["freshness"] == verdict["freshness"] == "stale"
    rule = next(row for row in rules["items"] if row["rule"] == ACCEPTANCE)
    for row in (rule, verdict):
        assert (row["label"], row["premise_ids"]) == ("UNKNOWN", [])
        assert "changed" in row["reason"]
    summary, shown = _studio_rules(path, root, tmp_path / "browser")
    assert summary == "UNKNOWN · " + verdict["reason"]
    assert ACCEPTANCE + ": UNKNOWN · " + rule["reason"] in shown


def test_large_premise_data_cannot_break_the_snapshot_answer_bound(tmp_path: Path) -> None:
    path = tmp_path / "snapshot.sqlite3"
    ids = [f"P-{index:05d}-example" for index in range(1200)]
    view = {"status": "PASS", "label": "PASS under premise " + ", ".join(ids), "premise_ids": ids}

    def build(db: sqlite3.Connection) -> None:
        populate(db, {"version": 1, "components": [], "modules": [], "edges": []}, tmp_path)
        db.execute("INSERT INTO verdict VALUES ('PASS',0,0,0,NULL)")
        db.execute("INSERT INTO verdict_view VALUES (?)", (json.dumps(view),))

    publish_snapshot(path, SnapshotIdentity("new", "contract", "source"), build, "complete")
    for operation in ("verdict", "rules"):
        with pytest.raises(ValueError, match="snapshot answer limit"):
            query(path, tmp_path, operation, {})
