# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Marker-6 contracts via product entry: Dart refusals stay non-PASS; TS ports decide."""

from __future__ import annotations

import contextlib
import io
import json
import shutil
import subprocess
import sys
from pathlib import Path

import pytest
from contract_projects import project, rule
from core_support import run

from archkeel.cli import core_only

ROOT = Path(__file__).resolve().parents[1]
LOCAL = "shop.src.data.local_x2e_ts"
PAGE = "shop.src.presentation.page_x2e_ts"


@pytest.mark.parametrize(
    ("selectors", "called", "status"),
    [
        (["api", "other.read"], "later", "PASS"),
        (["api.current", "other.read"], "later", "FAIL"),
        (["api"], "other_read", "FAIL"),
        (["api"], "planned", "FAIL"),
        (["api"], "unbound", "FAIL"),
        ([], "current", "FAIL"),
    ],
)
def test_whole_interface_grants_only_its_active_bound_operations(
    tmp_path: Path,
    core_binary: Path,
    monkeypatch: pytest.MonkeyPatch,
    selectors: list[str],
    called: str,
    status: str,
) -> None:
    provider = _node(
        "provider",
        provides=[
            {
                "id": "api",
                "operations": [
                    {"name": "current", "binding": "app.lib:current"},
                    {"name": "later", "binding": "app.lib:later"},
                    {"name": "planned", "binding": "app.lib:planned", "lifecycle": "planned"},
                    {"name": "unbound"},
                ],
            },
            {"id": "other", "operations": [{"name": "read", "binding": "app.lib:other_read"}]},
        ],
    )
    consumer = _node(
        "consumer",
        requires=[
            {"component": "provider", "rationale": "Read the provider.", "through": selectors}
        ],
    )
    root = project(
        tmp_path,
        "python",
        {
            "src/app/__init__.py": "",
            "src/app/lib/__init__.py": "".join(
                f"def {name}():\n    return 1\n\n"
                for name in ("current", "later", "planned", "unbound", "other_read")
            ),
            "src/app/cli/__init__.py": "",
            "src/app/cli/__main__.py": f"from app.lib import {called}\nassert {called}() == 1\n",
        },
        rules=[rule("REQ", "complete_requires")],
        nodes={"src/app/lib": provider, "src/app/cli": consumer},
    )
    subprocess.run([sys.executable, "-B", "-m", "app.cli"], cwd=root / "src", check=True)
    monkeypatch.setattr(core_only, "locate_core", lambda: core_binary)
    _, envelope = run("validate", "--root", str(root))
    assert envelope["frame"]["rules"]["REQ"] == ["complete_requires", status], envelope


@pytest.mark.parametrize(
    ("selector", "expression", "status"),
    [
        ("api", "item.read()", "PASS"),
        ("api.issue", "item.read()", "FAIL"),
        ("api", "item.internal", "FAIL"),
    ],
)
def test_whole_interface_member_rights_reach_eval(
    tmp_path: Path,
    core_binary: Path,
    monkeypatch: pytest.MonkeyPatch,
    selector: str,
    expression: str,
    status: str,
) -> None:
    provider = _node(
        "provider",
        provides=[
            {
                "id": "api",
                "operations": [
                    {
                        "name": "issue",
                        "binding": "app.lib:issue",
                        "signature": {"parameters": [], "returns": "Item"},
                    }
                ],
                "uses": [{"type": "Item", "members": ["read"]}],
            }
        ],
        types=[
            {
                "kind": "opaque",
                "name": "Item",
                "binding": "app.lib:Item",
                "methods": [{"name": "read", "binding": "app.lib.Item:read"}],
            }
        ],
    )
    consumer = _node(
        "consumer",
        requires=[{"component": "provider", "rationale": "Read the item.", "through": [selector]}],
    )
    root = project(
        tmp_path,
        "python",
        {
            "src/app/__init__.py": "",
            "src/app/lib/__init__.py": (
                "class Item:\n"
                "    internal = 1\n\n"
                "    def read(self) -> int:\n"
                "        return self.internal\n\n"
                "def issue() -> Item:\n"
                "    return Item()\n"
            ),
            "src/app/cli/__init__.py": "",
            "src/app/cli/__main__.py": (
                "from app.lib import Item, issue\n\n"
                "def read(item: Item) -> int:\n"
                f"    return {expression}\n\n"
                "assert read(issue()) == 1\n"
            ),
        },
        rules=[rule("REQ", "complete_requires")],
        nodes={"src/app/lib": provider, "src/app/cli": consumer},
    )
    subprocess.run([sys.executable, "-B", "-m", "app.cli"], cwd=root / "src", check=True)
    monkeypatch.setattr(core_only, "locate_core", lambda: core_binary)
    _, envelope = run("validate", "--root", str(root))
    assert envelope["frame"]["rules"]["REQ"] == ["complete_requires", status], envelope


def _node(identifier: str, **fields: object) -> dict[str, object]:
    return {
        "schema": "archkeel-contract-6",
        "id": identifier,
        "responsibilities": ["Own its directory."],
        **fields,
    }


def _commit(repo: Path) -> Path:
    for command in (
        ["init", "-q"],
        ["add", "."],
        ["-c", "user.name=t", "-c", "user.email=t@e.x", "commit", "-qm", "v6"],
    ):
        subprocess.run(["git", *command], cwd=repo, check=True)
    return repo


def _repository(tmp_path: Path) -> Path:
    repo = tmp_path / "repo"
    shutil.copytree(ROOT / "fixtures" / "H-typescript", repo)
    (repo / "archkeel.toml").write_text(
        '[scan]\nlanguage = "typescript"\nroots = ["src"]\nnamespace = "shop"\n'
        'tsconfig = "tsconfig.json"\n',
        encoding="utf-8",
    )
    # A symbol-level grant: TypeScript decides symbol-level through ports.
    root = _node(
        "app",
        requires=[{"component": "data", "rationale": "Use it.", "through": ["ports.run"]}],
        rules=[
            {
                "id": "REQ",
                "kind": "complete_requires",
                "rationale": "Use only where granted.",
                "provenance": ["docs/architecture/shop.md"],
                "decided_by": "architect",
            }
        ],
    )
    data = _node(
        "data",
        provides=[{"id": "ports", "operations": [{"name": "run", "binding": f"{LOCAL}:local"}]}],
    )
    for path, node in ((".archkeel.json", root), ("src/data/.archkeel.json", data)):
        target = repo / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(json.dumps(node), encoding="utf-8")
    return _commit(repo)


def _dart_repository(tmp_path: Path) -> Path:
    repo = tmp_path / "dart-repo"
    files = {
        "pubspec.yaml": "name: shop\n",
        "archkeel.toml": '[scan]\nlanguage = "dart"\nroots = ["lib"]\nnamespace = "shop"\n',
        "docs/architecture/shop.md": "# Shop\n",
        "lib/data/local.dart": "int local() => 1;\n",
        "lib/main.dart": "import 'data/local.dart';\nint main() => local();\n",
    }
    for rel, content in files.items():
        target = repo / rel
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(content, encoding="utf-8")
    # A symbol-level grant: Dart is supported at import level, so the run must be refused.
    root = _node(
        "app",
        requires=[{"component": "data", "rationale": "Use it.", "through": ["ports.run"]}],
        rules=[
            {
                "id": "REQ",
                "kind": "complete_requires",
                "rationale": "Use only where granted.",
                "provenance": ["docs/architecture/shop.md"],
                "decided_by": "architect",
            }
        ],
    )
    data = _node(
        "data",
        provides=[
            {"id": "ports", "operations": [{"name": "run", "binding": "shop.data.local:local"}]}
        ],
    )
    for path, node in ((".archkeel.json", root), ("lib/data/.archkeel.json", data)):
        target = repo / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(json.dumps(node), encoding="utf-8")
    return _commit(repo)


def test_a_refused_marker_6_run_is_not_a_pass_for_the_exit_code_or_the_frame(
    tmp_path: Path, core_binary: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr(core_only, "locate_core", lambda: core_binary)
    output = io.StringIO()
    with contextlib.redirect_stdout(output):
        code = core_only.run(["validate", "--root", str(_dart_repository(tmp_path)), "--json"])
    frame = json.loads(output.getvalue())
    assert code == 2, frame
    # AD-735: a refusal has no verdict, so its status is null (the key stays in the envelope).
    assert frame.get("outcome") == "command_refused" and frame["status"] is None, frame
    assert "symbol-level through port" in json.dumps(frame), frame


def test_a_typescript_symbol_port_grant_is_decided_through_marker_6(
    tmp_path: Path, core_binary: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr(core_only, "locate_core", lambda: core_binary)
    output = io.StringIO()
    with contextlib.redirect_stdout(output):
        code = core_only.run(["validate", "--root", str(_repository(tmp_path)), "--json"])
    envelope = json.loads(output.getvalue())
    assert code == 1, envelope
    assert "refusal" not in envelope and "frame" in envelope, envelope
    frame = envelope["frame"]
    assert frame["rules"]["REQ"] == ["complete_requires", "FAIL"], frame["rules"]
    targets = {(row["source"], row["target"]) for row in frame["details"]["REQ"]}
    assert ("shop.src.main_x2e_ts", PAGE) in targets, targets
    assert not any(target.startswith(LOCAL) for _, target in targets), targets
