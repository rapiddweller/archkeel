# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The v6 workflow from an empty contract to a verdict, through the real product entries.

Every step runs a real process: the command line (`python -m archkeel.cli`), the Studio server
(`explore`, HTTP), the MCP server (`archkeel.explorer_mcp`, stdio) and the real Core binary. The
repository is the fixture `fixtures/e2e-v6-python`: two components (`lib`, `cli`), one typed public
operation (`lib` publishes `api.decide`) and one unwanted dependency (the file
`src/app/cli/main.py` imports the unpublished module `app.lib.internal` of `lib`;
the refactor makes it call the published `decide`). No mock stands in for evidence.

Two installs run the same steps. `source` starts the tools from this checkout. `wheel` starts them
from a clean virtual environment that holds only the platform wheel (`archkeel`, `archkeel studio`,
`archkeel-mcp`, the bundled Core and the packaged Studio assets): set `ARCHKEEL_E2E_WHEEL` to the
wheel file. Acceptance uses `wheel`.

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
LIB_NODE = "src/app/lib/.archkeel.json"
CLI_NODE = "src/app/cli/.archkeel.json"
MAIN = "src/app/cli/main.py"
GOOD_MAIN = (
    "from app.lib.impl import decide\n\n\ndef run(amount: int) -> bool:\n"
    + "    return decide(amount)\n"
)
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
    "rationale": "A component uses another one only through a granted operation.",
    "provenance": ["docs/architecture.md"],
    "decided_by": "architect",
}
# The rule that compares the declared signature with the written Python signature. A human writes
# it into the root node: the Writer has no `add_rule` edit and no role is invented.
SIGNATURE_RULE = {
    "id": "SIGNATURE",
    "kind": "signature_conformity",
    "rationale": (
        "A declared signature agrees with the Python signature text that the collector measured."
    ),
    "provenance": ["docs/architecture.md"],
    "decided_by": "architect",
}
IMPL = "src/app/lib/impl.py"
# Declared `integer` and measured Python `int` are two forms: the table maps one to the other.
DECIDE = {
    "parameters": [{"name": "amount", "type": "integer"}],
    "returns": "bool",
}


class Install:
    """How a test starts the tools: the argument lists of the command line and of the MCP server."""

    def __init__(self, cli: list[str], mcp: list[str], env: dict[str, str]) -> None:
        self.cli, self.mcp, self.env = cli, mcp, env


def _wheel_install(wheel: Path, venv: Path) -> Install:
    """A clean environment that holds the wheel and its dependencies, below no checkout."""
    uv = shutil.which("uv")
    assert uv is not None, "the wheel install needs uv"
    kept = {k: v for k, v in os.environ.items() if k not in {"VIRTUAL_ENV", "PYTHONPATH"}}
    for argv in (
        [uv, "venv", "--python", "3.12", str(venv)],
        [
            uv,
            "pip",
            "install",
            "--python",
            str(venv / "bin" / "python"),
            f"archkeel[mcp] @ {wheel.resolve().as_uri()}",
        ],
    ):
        done = subprocess.run(argv, capture_output=True, text=True, check=False, env=kept)
        assert done.returncode == 0, done.stderr
    bin_dir = venv / "bin"
    path = f"{bin_dir}:/usr/bin:/bin"
    env = {"PATH": path, "HOME": os.environ["HOME"], "NO_COLOR": "1", "LANG": "C.UTF-8"}
    probe = subprocess.run(
        [str(bin_dir / "python"), "-I", "-c", "import archkeel,sys;print(archkeel.__file__)"],
        capture_output=True,
        text=True,
        check=True,
        env=env,
    )
    assert str(venv) in probe.stdout, probe.stdout
    assert not Path(probe.stdout.strip()).is_relative_to(ROOT), (
        "the wheel must not run from the checkout"
    )
    core = Path(probe.stdout.strip()).parent / "_native" / "archkeel-core"
    assert core.is_file(), "the wheel carries no core"
    return Install([str(bin_dir / "archkeel")], [str(bin_dir / "archkeel-mcp")], env)


@pytest.fixture(scope="module", params=["wheel", "source"])
def install(request: pytest.FixtureRequest, tmp_path_factory: pytest.TempPathFactory) -> Install:
    if request.param == "wheel":
        wheel = os.environ.get("ARCHKEEL_E2E_WHEEL")
        # The workflow sets the guard: a missing or invalid wheel is a failure there, never a skip.
        required = bool(os.environ.get("ARCHKEEL_E2E_REQUIRE_WHEEL"))
        if not wheel:
            if required:
                pytest.fail("ARCHKEEL_E2E_REQUIRE_WHEEL is set and ARCHKEEL_E2E_WHEEL is empty")
            pytest.skip(
                "set ARCHKEEL_E2E_WHEEL to a platform wheel to run the installed-wheel flow"
            )
        if required and not (Path(wheel).is_file() and wheel.endswith(".whl")):
            pytest.fail(f"ARCHKEEL_E2E_WHEEL is not a wheel file: {wheel}")
        return _wheel_install(Path(wheel), tmp_path_factory.mktemp("venv") / "venv")
    # The core that `python -m archkeel.cli` finds in this checkout, built from this checkout.
    native = ROOT / "native" / "target"
    if prebuilt_core(native / "release" / ("archkeel-core" + (".exe" * (os.name == "nt")))) is None:
        _build()
    check_build_tree(locate_core())
    env = {**os.environ, "NO_COLOR": "1"}
    python = [sys.executable, "-I", "-m"]
    return Install([*python, "archkeel.cli"], [*python, "archkeel.explorer_mcp"], env)


def run_tool(install: Install, root: Path, *argv: str, mcp: bool = False) -> tuple[int, str, str]:
    done = subprocess.run(
        [*(install.mcp if mcp else install.cli), *argv],
        cwd=root,
        capture_output=True,
        text=True,
        check=False,
        timeout=300,
        env=install.env,
    )
    return done.returncode, done.stdout, done.stderr


class Shop:
    """One repository and the install that runs the tools on it."""

    def __init__(self, root: Path, install: Install) -> None:
        self.root, self.install = root, install
        self.snapshot: Path | None = None  # the snapshot of the last `studio` run

    def run(self, *argv: str, mcp: bool = False) -> tuple[int, str, str]:
        tool = self.install.mcp if mcp else self.install.cli
        done = subprocess.run(
            [*tool, *argv],
            cwd=self.root,
            capture_output=True,
            text=True,
            check=False,
            timeout=300,
            env=self.install.env,
        )
        return done.returncode, done.stdout, done.stderr

    def cli(self, *argv: str) -> tuple[int, dict[str, Any]]:
        """Run `archkeel <argv> --root ROOT [--json]`; return the exit code and the JSON."""
        # `contract` always prints JSON and takes no `--json`.
        flags = ["--root", str(self.root)] + ([] if argv[0] == "contract" else ["--json"])
        code, out, err = self.run(*argv, *flags)
        return code, json.loads(out) if out.strip() else {"stderr": err}

    def git(self, *argv: str) -> str:
        done = subprocess.run(
            ["git", "-C", str(self.root), *argv],
            capture_output=True,
            text=True,
            check=True,
            env={**os.environ, **GIT},
        )
        return done.stdout

    def revision(self) -> str:
        code, answer = self.cli("contract", "revision")
        assert code == 0 and answer["revision"], answer
        return str(answer["revision"])

    def edit(self, revision: str, edit: dict[str, Any]) -> tuple[int, dict[str, Any]]:
        argv = ["contract", "edit", "--expected-revision", revision, "--edit", json.dumps(edit)]
        return self.cli(*argv)

    def validate(self) -> tuple[int, dict[str, Any]]:
        return self.cli("validate")

    @contextmanager
    def studio_url(self, *mode: str) -> Iterator[str]:
        """Run `archkeel studio` as a process and give the URL that it prints."""
        server = subprocess.Popen(
            [*self.install.cli, "studio", "--root", str(self.root), *mode, "--no-open", "--json"],
            cwd=self.root,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            text=True,
            env=self.install.env,
        )
        try:
            assert server.stdout is not None
            line = server.stdout.readline()
            assert line, "studio printed no URL"
            started = json.loads(line)
            assert "url" in started, f"studio did not start: {started}"
            self.snapshot = Path(started["snapshot"]) if started.get("snapshot") else None
            yield str(started["url"])
        finally:
            server.terminate()
            server.wait(timeout=30)

    @contextmanager
    def studio(self, *mode: str) -> Iterator[HTTPConnection]:
        with self.studio_url(*mode) as address:
            url = urlparse(address)
            assert url.port is not None
            yield HTTPConnection(url.hostname or "127.0.0.1", url.port, timeout=120)

    def mcp(
        self, calls: list[tuple[str, dict[str, Any]]], snapshot: Path | None = None
    ) -> list[dict[str, Any]]:
        """Start the real MCP server (stdio) and call the tools in order. `snapshot`: a measured
        run of Studio; without it the server reads the declared tree (`--target`)."""
        from fastmcp import Client
        from fastmcp.client.transports import StdioTransport

        mode = ["--snapshot", str(snapshot)] if snapshot else ["--target"]

        async def ask() -> list[dict[str, Any]]:
            transport = StdioTransport(
                command=self.install.mcp[0],
                args=[*self.install.mcp[1:], *mode, "--root", str(self.root)],
                cwd=str(self.root),
                env=self.install.env,
            )
            async with Client(transport) as client:
                return [(await client.call_tool(name, args)).data for name, args in calls]

        return asyncio.run(ask())

    def mcp_tools(self) -> list[str]:
        from fastmcp import Client
        from fastmcp.client.transports import StdioTransport

        async def ask() -> list[str]:
            transport = StdioTransport(
                command=self.install.mcp[0],
                args=[*self.install.mcp[1:], "--target", "--root", str(self.root)],
                cwd=str(self.root),
                env=self.install.env,
            )
            async with Client(transport) as client:
                return [tool.name for tool in await client.list_tools()]

        return asyncio.run(ask())

    def mcp_revision(self) -> str:
        """Ask the real MCP server for the revision that the next edit carries."""
        [answer] = self.mcp([("contract_revision", {})])
        assert answer["authorized"] is False, answer
        return str(answer["revision"])


@pytest.fixture
def repository(tmp_path: Path, install: Install) -> Shop:
    """The fixture sources as a Git repository with a scan configuration and no contract."""
    root = tmp_path / "shop"
    shutil.copytree(FIXTURE, root)
    (root / "archkeel.toml").write_text(SCAN, encoding="utf-8")
    shop = Shop(root, install)
    shop.git("init", "-q")
    shop.git("add", "-A")
    shop.git("commit", "-qm", "sources only")
    return shop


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


def test_the_workflow_from_discovery_to_a_proven_violation(repository: Shop) -> None:
    shop, root = repository, repository.root
    # Step 1: discover the repository without a contract.
    code, refused = shop.validate()
    assert code == 2 and refused["outcome"] == "command_refused", refused
    assert "cannot read the contract .archkeel.json" in refused["refusal"]["message"], refused
    with shop.studio("--discovery") as client:
        status, overview = call(client, "GET", "/api/v1/overview")
    assert status == 200 and overview["artifact"]["kind"] == "discovery", overview
    facts = overview["coverage"]["parts"][0]["facts"]
    assert facts["imports"] == 1 and facts["symbols"] >= 3, facts
    assert not (root / ".archkeel.json").exists(), "discovery writes no contract"

    # Step 2: initialize the v6 tree through the Writer (`archkeel init` supports Cargo only).
    code, done = shop.edit(
        "none",
        {"op": "init_contract", "id": "app", "responsibilities": ["Own the shop."]},
    )
    assert code == 0 and done["files"] == [".archkeel.json"], done
    for directory, name in (("src/app/lib", "lib"), ("src/app/cli", "cli")):
        added = {"op": "add_component", "directory": directory, "id": name, "responsibilities": []}
        code, done = shop.edit(shop.revision(), added)
        assert code == 0 and done["files"] == [f"{directory}/.archkeel.json"], done
    node = root / ".archkeel.json"
    document = json.loads(node.read_text(encoding="utf-8"))
    node.write_text(json.dumps({**document, "rules": [RULE, SIGNATURE_RULE]}), encoding="utf-8")
    shop.git("add", "-A")
    shop.git("commit", "-qm", "draft contract tree")
    baseline = shop.revision()

    # Step 3: start Studio and read the contract over HTTP: the revision is the CLI's revision.
    with shop.studio("--target") as client:
        status, tree = call(client, "GET", "/api/v1/contract")
        assert status == 200 and tree["revision"] == baseline and tree["authorized"] is False
        assert set(tree["documents"]) == {
            ".archkeel.json",
            "src/app/lib/.archkeel.json",
            "src/app/cli/.archkeel.json",
        }
        # Before any grant, the import of `lib` by `cli` is a proven violation.
        code, before = shop.validate()
        assert code == 1, before
        rows = violations(before["frame"], "REQUIRES")
        assert [(r["source"], r["places"]) for r in rows] == [("app.cli.main", [f"{MAIN}:1"])]
        assert rows[0]["target"].startswith("app.lib.internal"), rows

        # Step 4: edit a component and its public interface through POST /api/v1/contract/edit.
        text = "Decide whether an amount is accepted."
        edit: dict[str, Any] = {"op": "add_responsibility", "component": "lib", "text": text}
        first = post_edit(client, baseline, edit)
        assert (first["outcome"], first["cause"], first["authorized"]) == ("applied", None, False)
        operation = {"name": "decide", "binding": "app.lib.impl:decide", "signature": DECIDE}
        edit = {
            "op": "add_interface",
            "component": "lib",
            "id": "api",
            "operation": operation,
        }
        second = post_edit(client, first["revision"], edit)
        assert second["outcome"] == "applied" and second["files"] == ["src/app/lib/.archkeel.json"]

        # Step 5: define the allowed dependency: `cli` may use `api.decide` of `lib`.
        grant: dict[str, Any] = {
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
    assert set(shop.git("diff", "--name-only").split()) == {
        "src/app/lib/.archkeel.json",
        "src/app/cli/.archkeel.json",
    }
    patch = shop.git("diff")
    assert text in patch and '"api.decide"' in patch and "app.lib.impl:decide" in patch
    assert text in after["documents"]["src/app/lib/.archkeel.json"]["responsibilities"]

    # Step 7: the command line and MCP read the revision that Studio persisted.
    assert shop.revision() == third["revision"]
    if importlib.util.find_spec("fastmcp") is None:
        assert not os.environ.get("CI"), "the mcp extra is missing on CI"
    else:
        assert shop.mcp_revision() == third["revision"]

    # Step 9: the grant opens `api.decide` only: the access to the internal still fails, with
    # evidence. The fix changes the implementation, never the contract.
    code, still = shop.validate()
    assert code == 1 and still["frame"]["rules"]["REQUIRES"][1] == "FAIL", still
    rows = violations(still["frame"], "REQUIRES")
    assert [(r["source"], r["places"]) for r in rows] == [("app.cli.main", [f"{MAIN}:1"])]
    assert rows[0]["target"].startswith("app.lib.internal"), rows
    contract = {n: (root / n).read_bytes() for n in (".archkeel.json", LIB_NODE, CLI_NODE)}
    (root / MAIN).write_text(GOOD_MAIN, encoding="utf-8")
    code, fixed = shop.validate()
    assert code == 0 and fixed["frame"]["status"] == "PASS", fixed
    assert {n: (root / n).read_bytes() for n in contract} == contract, "the contract is unchanged"
    assert "internal" not in json.dumps(json.loads((root / CLI_NODE).read_text())["requires"])

    # Step 11: the rule SIGNATURE decides declared `decide(amount: integer) -> bool` against
    # measured `decide(amount: int) -> bool`. Assert the rule row itself, not only the status.
    assert fixed["frame"]["rules"]["SIGNATURE"][1] == "PASS", fixed["frame"]["rules"]
    assert "SIGNATURE" not in fixed["frame"].get("rule_holds", {}), fixed["frame"].get("rule_holds")
    good = (root / IMPL).read_text(encoding="utf-8")
    assert "def decide(amount: int) -> bool" in good, "the measured text is `int`, never changed"
    # Changed parameter type: FAIL with the parameter, declared/measured forms, and the place.
    (root / IMPL).write_text(good.replace("amount: int", "amount: str"), encoding="utf-8")
    code, differ = shop.validate()
    frame = differ["frame"]
    assert code == 1 and frame["rules"]["SIGNATURE"][1] == "FAIL", frame["rules"]
    [row] = frame["details"]["SIGNATURE"]
    assert row["source"] == "lib.api.decide", row
    assert row["target"] == "parameter amount: declared integer, measured str", row
    assert "Python signature text compared" in row["cause"], row
    place = frame["locations"][row["evidence"][0]]
    assert place["path"] == IMPL and place["line"] >= 1, place
    assert frame["rules"]["REQUIRES"][1] == "PASS", "the other rules still decide"
    # Annotation removed: evidence is missing, so the rule is UNKNOWN and names it (never PASS).
    (root / IMPL).write_text(good.replace("amount: int", "amount"), encoding="utf-8")
    code, missing = shop.validate()
    frame = missing["frame"]
    assert frame["rules"]["SIGNATURE"][1] == "UNKNOWN", frame["rules"]
    held = json.dumps(frame["rule_holds"]["SIGNATURE"])
    assert "annotation missing: amount" in held and "signature.unmeasured" in held, held
    assert frame["rules"]["REQUIRES"][1] == "PASS" and frame["status"] == "UNKNOWN", frame["status"]
    (root / IMPL).write_text(good, encoding="utf-8")


def test_a_stale_revision_is_refused_and_writes_nothing(
    repository: Shop,
) -> None:
    shop, root = repository, repository.root
    shop.edit("none", {"op": "init_contract", "id": "app", "responsibilities": ["x"]})
    first = shop.revision()
    edit = {"op": "add_responsibility", "component": "app", "text": "One."}
    assert shop.edit(first, edit)[0] == 0
    current = shop.revision()
    written = (root / ".archkeel.json").read_bytes()

    # Step 10a: an edit from an old revision writes nothing, over the CLI and over Studio.
    edit = {"op": "add_responsibility", "component": "app", "text": "Two."}
    code, stale = shop.edit(first, edit)
    assert (code, stale["outcome"], stale["cause"], stale["revision"]) == (
        1,
        "refused",
        "stale",
        current,
    )
    with shop.studio("--target") as client:
        answer = post_edit(client, first, edit)
    assert (answer["outcome"], answer["cause"], answer["revision"]) == ("refused", "stale", current)
    assert (root / ".archkeel.json").read_bytes() == written


# The stable words of the refusal of each retired form. Not one exact sentence: the Legacy wording
# is the product text. Each form has its own name; all name the year of removal and the action.
RETIRED = {
    "marker-5 node": (
        ".archkeel.json",
        json.dumps({"schema": "archkeel-contract-5", "id": "app", "responsibilities": ["x"]}),
        ("RETIRED FORMAT", "archkeel-contract-5", "5.0", "archkeel init"),
    ),
    "flat file": (
        ".archkeel.json",
        json.dumps({"schema_version": "3.26.0", "components": [], "rules": []}),
        ("RETIRED FORMAT", "flat contract", "5.0", "archkeel init"),
    ),
    "contract key": (
        "archkeel.toml",
        SCAN + 'contract = "arch.json"\n',
        ("RETIRED FORMAT", "scan.contract", "removed"),
    ),
    "json system document": (
        "archkeel.toml",
        json.dumps({"parts": []}),
        ("RETIRED FORMAT", "JSON system document", "5.0", "archkeel init"),
    ),
}


@pytest.mark.parametrize("form", sorted(RETIRED))
def test_a_retired_contract_format_is_refused_by_its_name(repository: Shop, form: str) -> None:
    """Step 10b: each retired form gets its own named refusal and nothing is written."""
    shop, root = repository, repository.root
    shop.edit("none", {"op": "init_contract", "id": "app", "responsibilities": ["x"]})
    name, text, words = RETIRED[form]
    (root / name).write_text(text, encoding="utf-8")
    before = {p.name: p.read_bytes() for p in root.glob("*") if p.is_file()}
    code, out, err = shop.run("validate", "--root", str(root), "--text")
    refusal = out + err
    assert code == 2, refusal
    for word in words:
        assert word in refusal, (form, word, refusal)
    if name == ".archkeel.json":
        code, answer = shop.edit(
            "x", {"op": "add_responsibility", "component": "app", "text": "Y."}
        )
        assert (code, answer["authorized"]) == (1, False), answer
        assert "RETIRED FORMAT" in str(answer["message"]), answer
    assert {p.name: p.read_bytes() for p in root.glob("*") if p.is_file()} == before


def test_the_authorization_step_is_manual() -> None:
    pytest.skip(
        "MANUAL (step 8). The Writer, Studio and MCP write draft intent: authorized=false. "
        "No local command authorizes a revision: authorization is the protected Git review of the "
        "revision (AD-3405, S4). A person does this: "
        "1. git switch -c review/<topic>; git add -A; git commit -m '<topic>'; git push -u origin "
        "review/<topic>. 2. gh pr create --base <protected branch>. "
        "3. A reviewer who is not the author approves the pull request; the protected branch needs "
        "that review. 4. Merge. 5. Run `archkeel validate` on the protected branch. "
        "The test does not approve, merge or set decided_by."
    )
