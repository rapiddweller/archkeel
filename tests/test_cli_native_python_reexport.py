# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-530: a re-export that nothing can rewrite, and a read that imports nothing.

Each plant (`python_reexport_plants.py`) is a tiny tree through the release core and the default
shell. The rule `FORBID` forbids `app.client` to import `app.service`; `client.py` never does, so
the row is PASS unless a gap holds the rule. Release 4.0.1 gives PASS for each plant. The core
gives PASS where its proof holds and UNKNOWN with a named gap where it does not. A core PASS is
always a PASS of 4.0.1 too, and CPython confirms the truth of each tree.
"""

from __future__ import annotations

import os
import subprocess
import sys
from pathlib import Path

import pytest
from core_support import runtime_status
from python_reexport_plants import Plant
from python_setattr_plants import ALL as PLANTS
from test_cli_native_python_imports import RULE, project, verdict

FORBID = [
    {
        **RULE,
        "id": "FORBID",
        "kind": "forbidden_dependency",
        "source": "app.client",
        "target": "app.service",
        "include_type_checking": True,
    }
]
# The plants whose row moves from UNKNOWN to PASS with AD-530. Each one is a PASS of 4.0.1 too.
MOVED = {
    "constant-of-the-package-is-no-escape",
    "tuple-of-the-package-is-no-escape",
    "name-of-an-external-origin-is-no-escape",
    "parameter-named-like-a-door-module",
    "literal-getattr-of-a-module-attribute",
}
# AD-2260 rules 6 and 10: the scan no longer guesses what an imported name may denote, so these
# rows are PASS (the door verdict) and CPython agrees on `truth`.
NOW_PASS = {
    "builtin-name-rebound-stays-an-escape",
    "call-result-of-the-package-stays-an-escape",
    "delattr-on-an-attribute-of-a-parameter",
    "inert-name-deleted-in-the-package",
    "inert-name-with-a-conditional-origin",
    "monkeypatch-setattr-with-a-path-in-a-local",
    "setattr-on-a-call-result",
    "setattr-on-a-copied-local",
    "setattr-on-a-deepcopy-of-the-copy-module",
    "setattr-on-a-global-name",
}
# Open limit: a literal-name write on a receiver that the scan cannot read is no window yet, and
# CPython shows `type:int` for `sub`. Each is a strict xfail and a row in `docs/known-limits.md`.
OPEN_WRITE = {
    "setattr-on-a-copy-with-a-copy-hook",
    "setattr-on-the-module-from-getmodule",
    "setattr-on-a-local-that-holds-the-getmodule-result",
}
# The plants where the core is stricter than main was: a frame namespace is a door now.
STRICTER = {
    "setattr-on-a-copied-local",
    "setattr-on-a-deepcopy-of-the-copy-module",
    "frame-globals-write-at-import",
    # AD-762 (#1520): a runner of `code` on the name `code` is a gap whatever binds the name.
    "comprehension-variable-does-not-bind-outside",
}


# How CPython runs an inert read: the call, and the modules that it imports (none).
CALLS = {
    "globals-read-with-a-literal-key": "c.f(c.f)",
    "globals-in-a-local-passed-to-a-lookup": "c.f(c.f)",
    "globals-passed-to-an-external-call": "c.f(c.f)",
    "parameter-named-like-a-door-module": "c.f(1)",
}


def write(root: Path, plant: Plant) -> Path:
    return project(root, plant.files, contract_rules=FORBID)


def run_python(root: Path, code: str) -> str:
    env = {**os.environ, "PYTHONPATH": str(root / "src")}
    done = subprocess.run(
        [sys.executable, "-c", code], cwd=root, env=env, capture_output=True, text=True, check=False
    )
    assert done.returncode == 0, done.stderr
    return done.stdout


def truth(root: Path, plant: Plant) -> str:
    """What `sub` is in `app.client`, for each import order of the two modules."""
    found = set()
    for order in (["app.client", "app.writer"], ["app.writer", "app.client"]):
        code = (
            "import importlib, sys\n"
            f"for name in {order!r}:\n"
            "    try:\n        importlib.import_module(name)\n"
            "    except ModuleNotFoundError:\n        pass\n"
            "client = sys.modules.get('app.client')\n"
            "sub = getattr(client, 'sub', None)\n"
            "kind = type(sub).__name__\n"
            "print('-' if sub is None else sub.__name__ if kind == 'module' else 'type:' + kind)\n"
        )
        found.add(run_python(root, code).strip().splitlines()[-1])
    return "|".join(sorted(found))


def row(name: str) -> str:
    return "PASS" if name in NOW_PASS else PLANTS[name].after


@pytest.mark.parametrize(
    "name",
    [
        pytest.param(n, marks=pytest.mark.xfail(strict=True, reason="no window at the write"))
        if n in OPEN_WRITE
        else n
        for n in sorted(PLANTS)
    ],
)
def test_the_core_row_is_the_pinned_row(release_core: Path, tmp_path: Path, name: str) -> None:
    plant = PLANTS[name]
    result = verdict(release_core, write(tmp_path, plant))
    assert runtime_status(result["frame"], "FORBID") == row(name)
    gaps = [gap["reason"] for gap in result["frame"].get("collection_gaps", [])]
    assert bool(gaps) == (row(name) == "UNKNOWN"), gaps


@pytest.mark.parametrize(
    "name",
    [
        "globals-read-with-a-literal-key",
        "globals-in-a-local-passed-to-a-lookup",
        "globals-passed-to-an-external-call",
    ],
)
def test_globals_read_keeps_its_site(release_core: Path, tmp_path: Path, name: str) -> None:
    result = verdict(release_core, write(tmp_path, PLANTS[name]))
    assert any(
        gap["reason"] == "dynamic_import: __globals__" and gap["evidence"]
        for gap in result["frame"]["collection_gaps"]
    )


@pytest.mark.parametrize("name", sorted(PLANTS))
def test_the_core_is_never_weaker_than_the_release_and_cpython_agrees(
    tmp_path: Path, name: str
) -> None:
    plant = PLANTS[name]
    # A core PASS needs a release PASS; UNKNOWN is the stricter row.
    assert plant.after == plant.release or plant.after == "UNKNOWN", name
    root = write(tmp_path, plant)
    assert truth(root, plant) == plant.truth


def test_each_row_that_moves_toward_pass_is_listed_and_is_a_release_pass() -> None:
    moved = {n for n in PLANTS if (PLANTS[n].before, row(n)) == ("UNKNOWN", "PASS")}
    assert moved == MOVED | NOW_PASS
    assert all(PLANTS[name].release == "PASS" for name in moved)
    # No plant gets worse than before, and none moves from FAIL.
    assert all(p.after in {p.before, "PASS"} or n in STRICTER for n, p in PLANTS.items())


@pytest.mark.parametrize("name", sorted(CALLS))
def test_an_inert_read_of_the_globals_imports_no_module(tmp_path: Path, name: str) -> None:
    root = write(tmp_path, PLANTS[name])
    code = (
        "import sys\nimport app.client as c\nbefore = set(sys.modules)\n"
        f"{CALLS[name]}\nprint(sorted(set(sys.modules) - before))\n"
    )
    assert run_python(root, code).strip() == "[]"


def test_a_python_verdict_states_its_assumption(release_core: Path, tmp_path: Path) -> None:
    """The proofs rest on one premise, and the frame says it with the verdict (AD-530)."""
    for name in ("plain-submodule", "init-rebinds-after-the-import"):
        result = verdict(release_core, write(tmp_path / name, PLANTS[name]))
        premise = (
            "Code outside the scan roots, including test code, hands in no module object of the"
            " scan and writes no binding of a module or class of the scan."
        )
        assert result["frame"]["premise"] == premise
