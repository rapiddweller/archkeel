# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""What the Python door measures, through the real Core.

The note is docs/evidence/measurement-capabilities-2026-12-08.md. The door is the import:
`complete_requires` judges each written import of another component, and each name that
an import binds, against the `through` ports of the grant. No rule judges a call. A
computed load keeps `WINDOWS-ACCEPTED` open in structural mode and fails it without
a mode. `REQUIRES` keeps its own reading. Eval checks declared signatures separately.
"""

from __future__ import annotations

import json
import os
import shutil
import subprocess
import sys
from pathlib import Path
from typing import Any

import pytest
from core_support import ROOT, _build, check_build_tree, prebuilt_core
from test_cli_native_python_imports import edit_json

from archkeel.exchange.core_binary import locate_core

FIXTURE = ROOT / "fixtures" / "e2e-v6-python"
GIT = {
    "GIT_AUTHOR_NAME": "Fixture Person",
    "GIT_AUTHOR_EMAIL": "person@example.invalid",
    "GIT_COMMITTER_NAME": "Fixture Person",
    "GIT_COMMITTER_EMAIL": "person@example.invalid",
}
RULE = {
    "id": "REQUIRES",
    "kind": "complete_requires",
    "rationale": "A component uses another one only through a granted operation.",
    "provenance": ["docs/architecture.md"],
    "decided_by": "architect",
}
IMPL = (
    "def decide(amount: int) -> bool:\n    return amount > 0\n\n\n"
    "def decide2(amount: int) -> bool:\n    return amount > 1\n"
)
OPERATION: dict[str, Any] = {"name": "decide", "binding": "app.lib.impl:decide"}
GOOD = "from app.lib.impl import decide\n\n\ndef run(a: int) -> bool:\n    return decide(a)\n"


@pytest.fixture(scope="module", autouse=True)
def _core() -> None:
    native = ROOT / "src" / "engine" / "target"
    if prebuilt_core(native / "release" / ("archkeel-core" + (".exe" * (os.name == "nt")))) is None:
        _build()
    check_build_tree(locate_core())


def _run(root: Path, *argv: str) -> tuple[int, Any]:
    flags = [] if argv[0] == "contract" else ["--json"]
    done = subprocess.run(
        [sys.executable, "-I", "-m", "archkeel.cli", *argv, "--root", str(root), *flags],
        cwd=root,
        capture_output=True,
        text=True,
        check=False,
        timeout=300,
        env={**os.environ, **GIT, "NO_COLOR": "1"},
    )
    return done.returncode, json.loads(done.stdout) if done.stdout.strip() else done.stderr


def _edit(root: Path, edit: dict[str, Any], revision: str | None = None) -> None:
    if revision is None:
        revision = _run(root, "contract", "revision")[1]["revision"]
    code, answer = _run(
        root, "contract", "edit", "--expected-revision", revision, "--edit", json.dumps(edit)
    )
    assert code == 0, json.dumps(answer)


def _shop(tmp_path: Path, main: str, operation: dict[str, Any]) -> Path:
    root = tmp_path / "shop"
    shutil.copytree(FIXTURE, root)
    (root / "archkeel.toml").write_text(
        '[scan]\nlanguage = "python"\nroots = ["src"]\nnamespace = "app"\n', encoding="utf-8"
    )
    (root / "src/app/cli/shortcut.py").unlink(missing_ok=True)
    (root / "src/app/lib/impl.py").write_text(IMPL, encoding="utf-8")
    (root / "src/app/cli/main.py").write_text(main, encoding="utf-8")
    _edit(root, {"op": "init_contract", "id": "app", "responsibilities": ["Own the shop."]}, "none")
    for directory, name in (("src/app/lib", "lib"), ("src/app/cli", "cli")):
        _edit(
            root,
            {"op": "add_component", "directory": directory, "id": name, "responsibilities": []},
        )
    node = root / ".archkeel.json"
    node.write_text(json.dumps({**json.loads(node.read_text("utf-8")), "rules": [RULE]}), "utf-8")
    _edit(root, {"op": "add_interface", "component": "lib", "id": "api", "operation": operation})
    grant = {
        "component": "lib",
        "rationale": "The command line decides through the library.",
        "through": ["api.decide"],
    }
    _edit(root, {"op": "add_grant", "component": "cli", "grant": grant})
    subprocess.run(["git", "init", "-q"], cwd=root, check=True)
    subprocess.run(["git", "add", "-A"], cwd=root, check=True)
    subprocess.run(
        ["git", "commit", "-qm", "plant"], cwd=root, check=True, env={**os.environ, **GIT}
    )
    return root


def _requires(frame: dict[str, Any]) -> list[tuple[str, str]]:
    rows = frame.get("details", {}).get("REQUIRES", [])
    return sorted((row["target"], row["cause"]) for row in rows)


MISSING = "missing dependency port"
# name: (main.py, REQUIRES verdict, targets that fail). The first row is the valid control.
IMPORTS = {
    "from-import of the published name": (GOOD, "PASS", []),
    "from-import of an unpublished module": (
        "from app.lib.internal import secret\n\n\ndef run() -> int:\n    return secret()\n",
        "FAIL",
        [("app.lib.internal:secret", MISSING)],
    ),
    "from-import of an unpublished name of a published module": (
        "from app.lib.impl import decide2\n\n\ndef run(a: int) -> bool:\n    return decide2(a)\n",
        "FAIL",
        [("app.lib.impl:decide2", MISSING)],
    ),
    "import of a module object, then an attribute call": (
        "import app.lib.impl as m\n\n\ndef run(a: int) -> bool:\n    return m.decide2(a)\n",
        "FAIL",
        [("app.lib.impl", MISSING), ("app.lib.impl:decide2", MISSING)],
    ),
    "import of the unpublished module object": (
        "import app.lib.internal as i\n\n\ndef run() -> int:\n    return i.secret()\n",
        "FAIL",
        [("app.lib.internal", MISSING), ("app.lib.internal:secret", MISSING)],
    ),
    "module object, published name: the whole module is the port that it needs": (
        "import app.lib.impl as m\n\n\ndef run(a: int) -> bool:\n    return m.decide(a)\n",
        "FAIL",
        [("app.lib.impl", MISSING)],
    ),
    "unpublished name read through a package attribute": (
        "from app.lib import impl\n\n\ndef run(a: int) -> bool:\n    return impl.decide2(a)\n",
        "FAIL",
        [("app.lib.impl", MISSING), ("app.lib.impl:decide2", MISSING)],
    ),
    "a published name renamed after a granted import": (
        (
            "from app.lib.impl import decide\n\n\ndef run(a: int) -> bool:\n"
            "    d = decide\n    return d(a)\n"
        ),
        "PASS",
        [],
    ),
    "literal importlib load": (
        (
            "import importlib\n\n\ndef run():\n"
            "    return importlib.import_module('app.lib.internal').secret()\n"
        ),
        "FAIL",
        [("app.lib.internal", MISSING)],
    ),
}


@pytest.mark.parametrize("name", IMPORTS)
def test_the_requires_door_is_the_written_import(tmp_path: Path, name: str) -> None:
    main, verdict, failing = IMPORTS[name]
    code, answer = _run(_shop(tmp_path, main, OPERATION), "validate")
    frame = answer["frame"]
    assert frame["rules"]["REQUIRES"][1] == verdict, frame["rules"]
    assert _requires(frame) == failing
    assert code == (0 if verdict == "PASS" else 1)


@pytest.mark.parametrize(
    "main, requires",
    [
        (
            "import importlib\n\n\ndef run(name: str):\n    return importlib.import_module(name)\n",
            "PASS",
        ),
        (
            "import app.lib.impl as m\n\n\ndef run(n: str):\n    return getattr(m, n)(1)\n",
            "UNKNOWN",
        ),
        (
            "import app.lib.impl as m\n\n\ndef use(x):\n    return x.decide2(1)\n\n\n"
            "def run() -> bool:\n    return use(m)\n",
            "UNKNOWN",
        ),
    ],
    ids=["computed-load", "computed-attribute", "module-handed-on"],
)
def test_unbounded_windows_block_both_contract_modes(
    tmp_path: Path, main: str, requires: str
) -> None:
    root = _shop(tmp_path, main, OPERATION)
    code, answer = _run(root, "validate")
    frame = answer["frame"]
    assert frame["rules"]["REQUIRES"][1] == requires
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "UNKNOWN"
    assert (code, frame["status"]) == (3, "UNKNOWN")
    sites = {site["id"] for site in frame["verification"]["windows"] if site["open"]}
    assert sites and sites == set(frame["rule_holds"]["WINDOWS-ACCEPTED"][0]["gap_ids"])

    edit_json(root, ".archkeel.json", lambda doc: doc.pop("contract_mode"))
    code, answer = _run(root, "validate")
    legacy = answer["frame"]
    assert legacy["rules"]["REQUIRES"][1] == requires
    assert legacy["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL"
    assert (code, legacy["status"]) == (1, "FAIL")
    assert {row["window_id"] for row in legacy["details"]["WINDOWS-ACCEPTED"]} == sites


@pytest.mark.parametrize(
    ("signature", "expected"),
    [
        ({"parameters": [{"name": "amount", "type": "integer"}], "returns": "bool"}, "PASS"),
        ({"parameters": [{"name": "amount", "type": "text"}], "returns": "text"}, "FAIL"),
    ],
    ids=["matches the measured signature", "contradicts the measured signature"],
)
def test_a_declared_signature_is_checked_without_an_authored_rule(
    tmp_path: Path, signature: Any, expected: str
) -> None:
    operation = {**OPERATION, "signature": signature}
    code, answer = _run(_shop(tmp_path, GOOD, operation), "validate")
    frame = answer["frame"]
    assert frame["rules"]["REQUIRES"][1] == "PASS"
    assert frame["rules"]["S8-CONFORMITY"] == ["signature_conformity", expected]
    assert (code, frame["status"]) == (0 if expected == "PASS" else 1, expected)
    assert not frame["gaps"]
