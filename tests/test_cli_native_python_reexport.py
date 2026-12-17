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
from contract_projects import project as contract_project
from contract_projects import rule
from contract_tree import node, provides
from corpus_support import commit_tree
from python_reexport_plants import CLIENT, Plant
from python_setattr_plants import ALL as PLANTS
from test_cli_native_python_imports import (
    RULE,
    covered_bindings,
    project,
    rows,
    session_project,
    verdict,
)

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
# The client imports the submodule `app.pkg.sub`. A window holds the rule only if it can change
# what the rule reads.
# `truth` is what CPython does. The negative control of each plant is the same tree with
# `import app.service` added to the client: the rule must give FAIL (`test_the_rule_still_bites`).
NO_WINDOW = {
    # `tuple` is rebound by a `def` of the package; no site reads or writes `sub`.
    "builtin-name-rebound-stays-an-escape",
    # `FACTORY = make()` is a plain call of a written function; nothing touches `sub`.
    "call-result-of-the-package-stays-an-escape",
    # `BASE` is deleted and imported again; the writer stores on `BASE`, never on `sub`.
    "inert-name-deleted-in-the-package",
    # `COPY = BASE` under a flag binds a value; nothing touches `sub`.
    "inert-name-with-a-conditional-origin",
}
# These writes affect `app.service`, outside the source of FORBID.
UNLINKED_WRITE = {
    "inert-name-whose-origin-is-rebound-to-a-module",
    "name-of-a-module-of-the-scan-stays-an-escape",
}
WRITE_WINDOW = UNLINKED_WRITE | {
    # `setattr` or `delattr` on a receiver that the scan cannot read: a copy, a global, a call
    # result, an attribute of a parameter, a `getmodule` result, a path patch.
    "setattr-on-a-copied-local",
    "setattr-on-a-deepcopy-of-the-copy-module",
    "setattr-on-a-global-name",
    "setattr-on-a-call-result",
    "delattr-on-an-attribute-of-a-parameter",
    "monkeypatch-setattr-with-a-path-in-a-local",
    "setattr-on-a-copy-with-a-copy-hook",
    "setattr-on-the-module-from-getmodule",
    "setattr-on-a-local-that-holds-the-getmodule-result",
}
DOOR_ONLY = NO_WINDOW | WRITE_WINDOW
# An open window that can change the rule gives UNKNOWN. WINDOWS-ACCEPTED gives FAIL.
OPEN_WINDOW = {
    "frame-globals-write-at-import",
    "globals-builtins-key",
    "globals-computed-key",
    "globals-copied-into-a-name-written-twice",
    "globals-given-to-eval",
    "globals-in-a-local-passed-to-a-lookup",
    "globals-items",
    "globals-passed-to-a-function-that-iterates",
    "globals-passed-to-an-external-call",
    "globals-passed-to-an-unknown-callee",
    "globals-read-with-a-literal-key",
    "globals-returned",
    "globals-written",
    "init-writes-globals",
    "literal-getattr-of-a-door",
    "the-door-module-itself",
    "comprehension-variable-does-not-bind-outside",
    "computed-getattr-of-a-module",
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


# The plants whose hold moved from the rule to the window (AD-2260 rule 9): `FORBID` reads PASS over
# its written doors, and `WINDOWS-ACCEPTED` FAILs at the site that can rewrite the module. The
# effect is never silent: the run reads FAIL (checked in `test_the_core_row_is_the_pinned_row`).
MOVED_TO_WINDOW = {
    "comprehension-variable-does-not-bind-outside",
    "frame-globals-write-at-import",
    "computed-getattr-of-a-module",
    "delattr-on-an-attribute-of-a-parameter",
    "globals-builtins-key",
    "globals-computed-key",
    "globals-copied-into-a-name-written-twice",
    "globals-given-to-eval",
    "globals-in-a-local-passed-to-a-lookup",
    "globals-items",
    "globals-passed-to-a-function-that-iterates",
    "globals-passed-to-an-external-call",
    "globals-passed-to-an-unknown-callee",
    "globals-read-with-a-literal-key",
    "globals-returned",
    "globals-written",
    "init-writes-globals",
    "literal-getattr-of-a-door",
    "monkeypatch-setattr-with-a-path-in-a-local",
    "setattr-on-a-call-result",
    "setattr-on-a-copied-local",
    "setattr-on-a-copy-with-a-copy-hook",
    "setattr-on-a-deepcopy-of-the-copy-module",
    "setattr-on-a-global-name",
    "setattr-on-a-local-that-holds-the-getmodule-result",
    "setattr-on-the-module-from-getmodule",
    "the-door-module-itself",
}


def row(name: str) -> str:
    if name in NO_WINDOW | UNLINKED_WRITE | MOVED_TO_WINDOW:
        return "PASS"
    if name in WRITE_WINDOW | OPEN_WINDOW:
        return "UNKNOWN"
    return PLANTS[name].after


@pytest.mark.parametrize("name", sorted(PLANTS))
def test_the_core_row_is_the_pinned_row(release_core: Path, tmp_path: Path, name: str) -> None:
    plant = PLANTS[name]
    frame = verdict(release_core, write(tmp_path, plant))["frame"]
    assert frame["rules"]["FORBID"][1] == row(name)
    if name in MOVED_TO_WINDOW:
        assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL", frame["explained"]
        assert frame["status"] == "FAIL" and frame.get("collection_gaps")
        return
    if name in DOOR_ONLY:
        # Not claimed: `inert-name-deleted-in-the-package` has no window. It has one now (FAIL),
        # the stricter direction, at the write of the package that deletes and imports `BASE`.
        window = "FAIL" if name in WRITE_WINDOW | {"inert-name-deleted-in-the-package"} else "PASS"
        assert frame["rules"]["WINDOWS-ACCEPTED"][1] == window
        return
    gaps = [gap["reason"] for gap in frame.get("collection_gaps", [])]
    assert bool(gaps) == (row(name) == "UNKNOWN"), gaps


@pytest.mark.parametrize("name", sorted(WRITE_WINDOW))
def test_a_write_is_a_window_at_its_site(release_core: Path, tmp_path: Path, name: str) -> None:
    frame = verdict(release_core, write(tmp_path, PLANTS[name]))["frame"]
    sites = {
        frame["locations"][evidence]["path"]
        for window in frame["windows"]["WINDOWS-ACCEPTED"]
        for evidence in window["evidence"]
    }
    assert sites & {"src/app/pkg/__init__.py", "src/app/writer/__init__.py"}, frame["windows"]


@pytest.mark.parametrize("name", sorted(DOOR_ONLY))
def test_the_rule_still_bites(release_core: Path, tmp_path: Path, name: str) -> None:
    plant = PLANTS[name]
    files = {**plant.files, CLIENT: plant.files[CLIENT] + "import app.service\n"}
    frame = verdict(release_core, write(tmp_path, plant._replace(files=files)))["frame"]
    assert frame["rules"]["FORBID"][1] == "FAIL"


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
    listed = MOVED | NO_WINDOW | UNLINKED_WRITE | MOVED_TO_WINDOW
    assert moved == {name for name in listed if PLANTS[name].before == "UNKNOWN"}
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
            " A namespace package receives no portion from outside the configured import roots."
            " No code outside the scan roots rewrites a scanned source file."
            " Written annotations are type contracts. Scanned code does not modify standard library"
            " or third-party library objects at runtime."
        )
        assert result["frame"]["premise"] == premise


@pytest.mark.parametrize(
    ("middle", "expected", "decision"),
    [
        ("from app.io.session import Session", "PASS", "covered"),
        ("from app.io.session import Missing as Session", "UNKNOWN", "undecided"),
        ("from app.io.api import Session", "UNKNOWN", "undecided"),
    ],
)
def test_guarded_import_through_implicit_aliases(
    release_core: Path, tmp_path: Path, middle: str, expected: str, decision: str
) -> None:
    source = (
        "from typing import TYPE_CHECKING\nif TYPE_CHECKING:\n    from app.io.api import Session\n"
    )
    root = session_project(tmp_path, source)
    provider = root / "src/app/io"
    (provider / "api.py").write_text("from app.io.mid import Session\n")
    (provider / "mid.py").write_text(middle + "\n")
    commit_tree(root)
    result = verdict(release_core, root)
    assert rows(result)["REQUIRES"] == expected
    [entry] = result["frame"]["verification"]["access_conformance"]["items"]
    assert entry["observed_binding"] == "app.io.api:Session"
    assert entry["verdict"] == decision
    assert entry["evidence"]


@pytest.mark.parametrize("spelling", ["api.Session", "Session"])
@pytest.mark.parametrize(
    ("mutation", "expected"),
    [
        ("", "covered"),
        ("api.Session = Replacement", "undecided"),
        ("setattr(api, 'Session', Replacement)", "undecided"),
    ],
)
def test_mutated_module_does_not_prove_a_receiver(
    release_core: Path, tmp_path: Path, spelling: str, mutation: str, expected: str
) -> None:
    source = (
        "import app.io.api as api\n"
        "class Replacement:\n    def create_tables(self): return 99\n"
        f"{mutation}\n"
        "from app.io.api import Session\n"
        f"def f(session: {spelling}):\n    return session.create_tables()\n"
    )
    root = session_project(tmp_path, source)
    frame = verdict(release_core, root)["frame"]
    [site] = [
        row
        for row in frame["verification"]["access_conformance"]["items"]
        if any(frame["locations"][ev]["line"] == 7 for ev in row["evidence"])
    ]
    assert site["verdict"] == expected, site


@pytest.mark.parametrize(
    ("source", "expected"),
    [
        ("def use(s: str): return s.create_tables()", "PASS"),
        ("def use(s: str): return s.internal_reset()", "FAIL"),
        ("def get() -> str: ...\ndef use(): return get().internal_reset()", "FAIL"),
        ("def use(s: 'str'): return s.internal_reset()", "UNKNOWN"),
        ("def use(s: str | None): return s.create_tables()", "UNKNOWN"),
        (
            "def use(other):\n    str = other\n    x: str = other\n    return x.create_tables()",
            "UNKNOWN",
        ),
        (
            "def use(other):\n    str = other\n    x: 'str' = other\n    return x.create_tables()",
            "UNKNOWN",
        ),
        (
            "class Box:\n    item: 'str'\nBox.item = other\n"
            "def use(b: Box): return b.item.create_tables()",
            "UNKNOWN",
        ),
        ("def use(*s: str): return s.create_tables()", "UNKNOWN"),
        ("def use(**s: str): return s.internal_reset()", "UNKNOWN"),
        ("str = other\ndef use(s: str): return s.create_tables()", "UNKNOWN"),
    ],
)
def test_receiver_binding_precedes_builtin_spelling(
    release_core: Path, tmp_path: Path, source: str, expected: str
) -> None:
    root = session_project(tmp_path, f"from app.io.api import Session as str\n{source}\n")
    result = verdict(release_core, root)
    assert rows(result)["REQUIRES"] == expected
    if expected == "PASS":
        assert "app.io.session:Session.create_tables" in covered_bindings(result)
    elif expected == "FAIL":
        [violation] = result["frame"]["details"]["REQUIRES"]
        assert violation["target"] == "app.io.session:uses:Session.internal_reset"
        assert violation["evidence"]
    else:
        assert any(
            row["verdict"] == "undecided"
            and row["reason"].startswith("unresolved call target cannot verify grant.uses: ")
            and row["evidence"]
            for row in result["frame"]["verification"]["access_conformance"]["items"]
        )


SINGLE = "@overload\ndef select(value: str) -> str: ...\n"
OVERLOAD_DECLARATIONS = SINGLE + "@overload\ndef select(value: None) -> None: ...\n"
OVERLOAD_IMPLEMENTATION = "def select(value: str | None) -> str | None:\n    return value\n"
QUALIFIED = OVERLOAD_DECLARATIONS.replace("@overload", "@t.overload") + OVERLOAD_IMPLEMENTATION
REPLACED = "t.overload = lambda f: f\n" + QUALIFIED
REASSIGNED = OVERLOAD_DECLARATIONS + OVERLOAD_IMPLEMENTATION + "select = other\n"
LOCAL = "class Other: pass\ndef helper(): t = Other(); t.overload = None\n"
GLOBAL = "def helper(): global t; t.overload = None\nhelper()\n"
ANNOTATED = "t.overload: object\n" + QUALIFIED
SHADOWED = "overload = other\n" + OVERLOAD_DECLARATIONS + OVERLOAD_IMPLEMENTATION
SEPARATED = OVERLOAD_DECLARATIONS + "marker = 0\n" + OVERLOAD_IMPLEMENTATION


@pytest.mark.parametrize(
    ("source", "facade", "grant", "status"),
    [
        (OVERLOAD_IMPLEMENTATION, False, True, "PASS"),
        (OVERLOAD_DECLARATIONS + OVERLOAD_IMPLEMENTATION, False, True, "PASS"),
        (OVERLOAD_DECLARATIONS + OVERLOAD_IMPLEMENTATION, True, True, "PASS"),
        (OVERLOAD_DECLARATIONS + OVERLOAD_IMPLEMENTATION, False, False, "FAIL"),
        (OVERLOAD_DECLARATIONS + OVERLOAD_IMPLEMENTATION, True, False, "FAIL"),
        (OVERLOAD_DECLARATIONS + OVERLOAD_IMPLEMENTATION * 2, True, True, "UNKNOWN"),
        (REASSIGNED, True, True, "UNKNOWN"),
        (SINGLE, False, True, "UNKNOWN"),
        (SINGLE + "t.overload = t.overload\n", False, True, "UNKNOWN"),
        (SINGLE + "t.overload = t.overload\n", True, True, "UNKNOWN"),
        (OVERLOAD_DECLARATIONS, False, True, "UNKNOWN"),
        (OVERLOAD_DECLARATIONS, True, True, "UNKNOWN"),
        ("@overload\n@staticmethod\ndef select(value: str) -> str: ...\n", False, True, "UNKNOWN"),
        (QUALIFIED, False, True, "PASS"),
        (REPLACED, False, True, "UNKNOWN"),
        (REPLACED, True, True, "UNKNOWN"),
        (ANNOTATED, False, True, "PASS"),
        (ANNOTATED, True, True, "PASS"),
        ("t.overload: object = f\n" + QUALIFIED, False, True, "UNKNOWN"),
        (LOCAL + QUALIFIED, False, True, "PASS"),
        (LOCAL + QUALIFIED, True, True, "PASS"),
        (GLOBAL + QUALIFIED, False, True, "UNKNOWN"),
        (GLOBAL + QUALIFIED, True, True, "UNKNOWN"),
        (GLOBAL.replace("global t; ", "") + QUALIFIED, False, True, "UNKNOWN"),
        ("setattr(t, 'overload', f)\n" + QUALIFIED, False, True, "UNKNOWN"),
        ("import typing as u\nu.overload = f\n" + QUALIFIED, False, True, "UNKNOWN"),
        ("del t.overload\n" + QUALIFIED, False, True, "UNKNOWN"),
        ("t = other\n" + QUALIFIED, False, True, "UNKNOWN"),
        ("other.overload = f\n" + QUALIFIED, False, True, "PASS"),
        (SHADOWED, False, True, "UNKNOWN"),
        (REASSIGNED, False, True, "UNKNOWN"),
        (OVERLOAD_DECLARATIONS + OVERLOAD_IMPLEMENTATION * 2, False, True, "UNKNOWN"),
        (SEPARATED, False, True, "UNKNOWN"),
    ],
)
def test_overloaded_operation_import_uses_written_binding(
    release_core: Path,
    tmp_path: Path,
    source: str,
    facade: bool,
    grant: bool,
    status: str,
) -> None:
    target = "app.lib.api" if facade else "app.lib.data"
    files = {
        "src/app/__init__.py": "",
        "src/app/lib/__init__.py": "",
        "src/app/lib/data.py": "import typing as t\nfrom typing import overload\n" + source,
        "src/app/cli/use.py": f"from {target} import select\n",
    }
    if facade:
        files["src/app/lib/api.py"] = "from app.lib.data import select\n__all__ = ['select']\n"
    lib = node("lib", provides=provides({"select": f"{target}:select"}))
    requirements = (
        [{"component": "lib", "through": ["api.select"], "rationale": "Read the selection."}]
        if grant
        else []
    )
    cli = node("cli", requires=requirements)
    result = verdict(
        release_core,
        contract_project(
            tmp_path,
            "python",
            files,
            rules=[rule("DEP", "complete_requires")],
            nodes={"src/app/lib": lib, "src/app/cli": cli},
        ),
    )
    assert rows(result)["DEP"] == status
    if status == "FAIL":
        return
    [entry] = [
        item
        for item in result["frame"]["verification"]["access_conformance"]["items"]
        if item["rule"] == "DEP" and item["source_component"] == "cli"
    ]
    assert entry["verdict"] == ("covered" if status == "PASS" else "undecided")
    assert entry["observed_binding"] == f"{target}:select"
    assert entry["evidence"]
    if status == "UNKNOWN":
        assert entry["reason"] == "the import has no proven unique binding or origin"
