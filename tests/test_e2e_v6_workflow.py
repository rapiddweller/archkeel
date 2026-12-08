# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The v6 workflow from an empty contract to a verdict, through the real product entries.

Every step runs a real process: the command line (`python -m archkeel.cli`), the Studio server
(`explore`, HTTP), the MCP server (`archkeel.explorer_mcp`, stdio) and the real Core binary. The
repository is the fixture `fixtures/e2e-v6-python`: two components (`lib`, `cli`), one typed public
operation (`lib` publishes `api.decide`) and one controllable violation (the file
`src/app/cli/shortcut.py` imports an unpublished module of `lib`). No mock stands in for evidence.

Step 8, the protected Git authorization, is MANUAL: no local process authorizes a revision (see
`test_the_authorization_step_is_manual`). Nothing here approves, signs or sets `decided_by`.
"""

from __future__ import annotations

import asyncio
import importlib.util
import json
import os
import shutil
import subprocess
import sys
from collections.abc import Iterator
from contextlib import contextmanager
from http.client import HTTPConnection
from pathlib import Path
from typing import Any
from urllib.parse import urlparse

import pytest
from core_support import ROOT, _build, check_build_tree, prebuilt_core

from archkeel.cli.core_binary import locate_core

FIXTURE = ROOT / "fixtures" / "e2e-v6-python"
SHORTCUT = "src/app/cli/shortcut.py"
SCAN = '[scan]\nlanguage = "python"\nroots = ["src"]\nnamespace = "app"\n'
GIT = {
    "GIT_AUTHOR_NAME": "Fixture Person",
    "GIT_AUTHOR_EMAIL": "person@example.invalid",
    "GIT_COMMITTER_NAME": "Fixture Person",
    "GIT_COMMITTER_EMAIL": "person@example.invalid",
}
# The Writer has no `add_rule` edit: a person writes the rule text into the root node. The text is
# an intent in the working tree, as every edit is. It is not an authorization (step 8).
RULE = {
    "id": "REQUIRES",
    "kind": "complete_requires",
    "rationale": "A component uses another one only through an operation that it holds a grant for.",
    "provenance": ["docs/architecture.md"],
    "decided_by": "architect",
}


@pytest.fixture(scope="module")
def installed_core() -> Path:
    """The core that `python -m archkeel.cli` finds in this checkout, built from this checkout."""
    native = ROOT / "native" / "target"
    prebuilt = prebuilt_core(native / "release" / ("archkeel-core" + (".exe" * (os.name == "nt"))))
    if prebuilt is None:
        _build()
    binary = locate_core()
    check_build_tree(binary)
    return binary


def run_tool(root: Path, *argv: str, module: str = "archkeel.cli") -> tuple[int, str, str]:
    done = subprocess.run(
        [sys.executable, "-I", "-m", module, *argv],
        cwd=root,
        capture_output=True,
        text=True,
        check=False,
        timeout=300,
        env={**os.environ, "NO_COLOR": "1"},
    )
    return done.returncode, done.stdout, done.stderr


def cli(root: Path, *argv: str) -> tuple[int, dict[str, Any]]:
    """Run `archkeel <argv> --root ROOT --json`; return the exit code and the one JSON document."""
    # `contract` always prints JSON and takes no `--json`.
    flags = ["--root", str(root)] + ([] if argv[0] == "contract" else ["--json"])
    code, out, err = run_tool(root, *argv, *flags)
    return code, json.loads(out) if out.strip() else {"stderr": err}


def git(root: Path, *argv: str) -> str:
    done = subprocess.run(
        ["git", "-C", str(root), *argv],
        capture_output=True,
        text=True,
        check=True,
        env={**os.environ, **GIT},
    )
    return done.stdout


def contract_revision(root: Path) -> str:
    code, answer = cli(root, "contract", "revision")
    assert code == 0 and answer["revision"], answer
    return str(answer["revision"])


def contract_edit(root: Path, revision: str, edit: dict[str, Any]) -> tuple[int, dict[str, Any]]:
    argv = ["contract", "edit", "--expected-revision", revision, "--edit", json.dumps(edit)]
    return cli(root, *argv)


def validate(root: Path) -> tuple[int, dict[str, Any]]:
    return cli(root, "validate")


@pytest.fixture
def repository(tmp_path: Path, installed_core: Path) -> Path:
    """The fixture sources as a Git repository with a scan configuration and no contract."""
    root = tmp_path / "shop"
    shutil.copytree(FIXTURE, root)
    (root / "archkeel.toml").write_text(SCAN, encoding="utf-8")
    (root / SHORTCUT).unlink()
    git(root, "init", "-q")
    git(root, "add", "-A")
    git(root, "commit", "-qm", "sources only")
    return root


@contextmanager
def studio(root: Path, *mode: str) -> Iterator[HTTPConnection]:
    """Run `archkeel explore` as a process and connect to the URL that it prints."""
    argv = [sys.executable, "-I", "-m", "archkeel.cli", "explore", "--root", str(root)]
    server = subprocess.Popen(
        [*argv, *mode, "--no-open", "--json"],
        cwd=root,
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
        text=True,
    )
    try:
        assert server.stdout is not None
        line = server.stdout.readline()
        assert line, "explore printed no URL"
        url = urlparse(json.loads(line)["url"])
        assert url.port is not None
        yield HTTPConnection(url.hostname or "127.0.0.1", url.port, timeout=120)
    finally:
        server.terminate()
        server.wait(timeout=30)


def call(client: HTTPConnection, method: str, path: str, body: object = None) -> tuple[int, Any]:
    host = f"{client.host}:{client.port}"
    headers = {"Host": host}
    payload = None
    if body is not None:
        payload = json.dumps(body)
        headers |= {"Content-Type": "application/json", "Origin": f"http://{host}"}
    client.request(method, path, body=payload, headers=headers)
    answer = client.getresponse()
    return answer.status, json.loads(answer.read())


def post_edit(client: HTTPConnection, revision: str, edit: dict[str, Any]) -> dict[str, Any]:
    status, answer = call(
        client, "POST", "/api/v1/contract/edit", {"expected_revision": revision, "edit": edit}
    )
    assert status == 200, answer
    return answer  # type: ignore[no-any-return]


def mcp_revision(root: Path) -> str:
    """Ask the real MCP server (stdio, `--target`) for the revision that the next edit carries."""
    from fastmcp import Client
    from fastmcp.client.transports import StdioTransport

    async def ask() -> str:
        transport = StdioTransport(
            command=sys.executable,
            args=["-I", "-m", "archkeel.explorer_mcp", "--target", "--root", str(root)],
            cwd=str(root),
        )
        async with Client(transport) as client:
            answer = await client.call_tool("contract_revision", {})
            assert answer.data["authorized"] is False, answer.data
            return str(answer.data["revision"])

    return asyncio.run(ask())


def violations(frame: dict[str, Any], rule: str) -> list[dict[str, Any]]:
    """The rows of one rule with the source, the target, the cause and the place of the evidence."""
    rows = []
    for detail in frame.get("details", {}).get(rule, []):
        places = [
            f"{frame['locations'][item]['path']}:{frame['locations'][item]['line']}"
            for item in detail["evidence"]
        ]
        rows.append(
            {
                "source": detail["source"],
                "target": detail["target"],
                "cause": detail["cause"],
                "places": places,
            }
        )
    return rows


def test_the_workflow_from_discovery_to_a_proven_violation(repository: Path) -> None:
    root = repository
    # Step 1: discover the repository without a contract.
    code, refused = validate(root)
    assert code == 2 and refused["outcome"] == "command_refused", refused
    assert "cannot read the contract .archkeel.json" in refused["refusal"]["message"], refused
    with studio(root, "--discovery") as client:
        status, overview = call(client, "GET", "/api/v1/overview")
    assert status == 200 and overview["artifact"]["kind"] == "discovery", overview
    facts = overview["coverage"]["parts"][0]["facts"]
    assert facts["imports"] == 1 and facts["symbols"] >= 3, facts
    assert not (root / ".archkeel.json").exists(), "discovery writes no contract"

    # Step 2: initialize the v6 tree with the Core's Writer: a root and one node for each component.
    code, done = contract_edit(
        root,
        "none",
        {"op": "init_contract", "id": "app", "responsibilities": ["Own the shop."]},
    )
    assert code == 0 and done["files"] == [".archkeel.json"], done
    for directory, name in (("src/app/lib", "lib"), ("src/app/cli", "cli")):
        edit = {"op": "add_component", "directory": directory, "id": name, "responsibilities": []}
        code, done = contract_edit(root, contract_revision(root), edit)
        assert code == 0 and done["files"] == [f"{directory}/.archkeel.json"], done
    node = root / ".archkeel.json"
    document = json.loads(node.read_text(encoding="utf-8"))
    node.write_text(json.dumps({**document, "rules": [RULE]}), encoding="utf-8")
    git(root, "add", "-A")
    git(root, "commit", "-qm", "draft contract tree")
    baseline = contract_revision(root)

    # Step 3: start Studio and read the contract over HTTP: the revision is the CLI's revision.
    with studio(root, "--target") as client:
        status, tree = call(client, "GET", "/api/v1/contract")
        assert status == 200 and tree["revision"] == baseline and tree["authorized"] is False
        assert set(tree["documents"]) == {
            ".archkeel.json",
            "src/app/lib/.archkeel.json",
            "src/app/cli/.archkeel.json",
        }
        # Before any grant, the import of `lib` by `cli` is a proven violation.
        code, before = validate(root)
        assert code == 1, before
        rows = violations(before["frame"], "REQUIRES")
        assert [(r["source"], r["target"]) for r in rows] == [("app.cli.main", "app.lib.impl")]

        # Step 4: edit a component and its public interface through POST /api/v1/contract/edit.
        text = "Decide whether an amount is accepted."
        edit = {"op": "add_responsibility", "component": "lib", "text": text}
        first = post_edit(client, baseline, edit)
        assert (first["outcome"], first["cause"], first["authorized"]) == ("applied", None, False)
        operation = {"name": "decide", "binding": "app.lib.impl:decide"}
        edit = {"op": "add_interface", "component": "lib", "id": "api", "operation": operation}
        second = post_edit(client, first["revision"], edit)
        assert second["outcome"] == "applied" and second["files"] == ["src/app/lib/.archkeel.json"]

        # Step 5: define the allowed dependency: `cli` may use `api.decide` of `lib`.
        grant = {
            "component": "lib",
            "rationale": "The command line decides through the library.",
            "through": ["api.decide"],
        }
        edit = {"op": "add_grant", "component": "cli", "grant": grant}
        third = post_edit(client, second["revision"], edit)
        assert third["outcome"] == "applied" and third["authorized"] is False, third

        # Step 6: save and reload. The files on disk changed, and a new read shows the edits.
        status, after = call(client, "GET", "/api/v1/contract")
    assert status == 200 and after["revision"] == third["revision"] != baseline
    assert set(git(root, "diff", "--name-only").split()) == {
        "src/app/lib/.archkeel.json",
        "src/app/cli/.archkeel.json",
    }
    patch = git(root, "diff")
    assert text in patch and '"api.decide"' in patch and "app.lib.impl:decide" in patch
    assert text in after["documents"]["src/app/lib/.archkeel.json"]["responsibilities"]

    # Step 7: the command line and MCP read the revision that Studio persisted.
    assert contract_revision(root) == third["revision"]
    if importlib.util.find_spec("fastmcp") is None:
        assert not os.environ.get("CI"), "the mcp extra is missing on CI"
    else:
        assert mcp_revision(root) == third["revision"]

    # Step 9: the valid architecture passes. The violation fails with evidence. The fix passes.
    code, valid = validate(root)
    assert code == 0 and valid["frame"]["status"] == "PASS", valid
    shutil.copyfile(FIXTURE / SHORTCUT, root / SHORTCUT)
    code, broken = validate(root)
    assert code == 1 and broken["frame"]["status"] == "FAIL", broken
    assert broken["frame"]["rules"]["REQUIRES"][1] == "FAIL"
    assert violations(broken["frame"], "REQUIRES") == [
        {
            "source": "app.cli.shortcut",
            "target": "app.lib.internal:secret",
            "cause": "missing dependency port",
            "places": [f"{SHORTCUT}:1"],
        }
    ]
    (root / SHORTCUT).unlink()
    code, fixed = validate(root)
    assert code == 0 and fixed["frame"]["status"] == "PASS", fixed


def test_a_stale_revision_is_refused_and_a_legacy_contract_is_refused_by_name(
    repository: Path,
) -> None:
    root = repository
    contract_edit(root, "none", {"op": "init_contract", "id": "app", "responsibilities": ["x"]})
    first = contract_revision(root)
    edit = {"op": "add_responsibility", "component": "app", "text": "One."}
    assert contract_edit(root, first, edit)[0] == 0
    current = contract_revision(root)
    written = (root / ".archkeel.json").read_bytes()

    # Step 10a: an edit from an old revision writes nothing, over the CLI and over Studio.
    edit = {"op": "add_responsibility", "component": "app", "text": "Two."}
    code, stale = contract_edit(root, first, edit)
    assert (code, stale["outcome"], stale["cause"], stale["revision"]) == (
        1,
        "refused",
        "stale",
        current,
    )
    with studio(root, "--target") as client:
        answer = post_edit(client, first, edit)
    assert (answer["outcome"], answer["cause"], answer["revision"]) == ("refused", "stale", current)
    assert (root / ".archkeel.json").read_bytes() == written

    # Step 10b: a contract of the old generation is refused by its schema name; nothing is written.
    old = json.loads(written)
    (root / ".archkeel.json").write_text(
        json.dumps({**old, "schema": "archkeel-contract-5"}), encoding="utf-8"
    )
    legacy = (root / ".archkeel.json").read_bytes()
    code, out, _ = run_tool(root, "validate", "--root", str(root), "--text")
    assert code == 2 and 'expected schema "archkeel-contract-6"' in out, out
    code, answer = contract_edit(
        root, "x", {"op": "add_responsibility", "component": "app", "text": "Three."}
    )
    assert (code, answer["outcome"], answer["authorized"]) == (1, "refused", False), answer
    assert 'expected schema "archkeel-contract-6"' in answer["message"], answer
    assert (root / ".archkeel.json").read_bytes() == legacy


def test_the_authorization_step_is_manual() -> None:
    pytest.skip(
        "MANUAL (step 8). The Writer, Studio and MCP write draft intent and answer authorized=false. "
        "No local command authorizes a revision: authorization is the protected Git review of the "
        "revision (AD-3405, S4). A person does this: "
        "1. git switch -c review/<topic>; git add -A; git commit -m '<topic>'; git push -u origin "
        "review/<topic>. 2. gh pr create --base <protected branch>. "
        "3. A reviewer who is not the author approves the pull request; the protected branch needs "
        "that review. 4. Merge. 5. Run `archkeel validate` on the protected branch. "
        "The test does not approve, merge or set decided_by."
    )
