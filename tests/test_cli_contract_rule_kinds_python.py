# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The rule kinds `unused_public`, `interface_boundary`, `forbidden_construct` over marker-6 trees.

The Contract owner's `eval/tests/unit/rule_kind_tests.rs` covers 11 of the 13 kinds over a frozen
TypeScript reply. That reply gives no construct, usage or publication facts. These three kinds
need a collector that states them, so each runs here through the real `archkeel validate` with the
Python collector and a marker-6 tree (a root node and two component nodes). Each kind has a PASS,
a FAIL and an UNKNOWN case. The verdict of the rule under test (`R`) is asserted alone: the rule
`NOISE` (`app.cli` must not import `app.lib`) fails in every case and must not change it. Each
verdict has a mutation: the same check on a changed tree must raise. No flat contract and no
helper of the flat contract is used.
"""

from __future__ import annotations

import contextlib
import io
import json
import os
import subprocess
from collections.abc import Callable
from pathlib import Path
from typing import Any

import pytest

from archkeel.cli import core_only

GIT = {
    **os.environ,
    "GIT_AUTHOR_NAME": "t",
    "GIT_AUTHOR_EMAIL": "t@t",
    "GIT_COMMITTER_NAME": "t",
    "GIT_COMMITTER_EMAIL": "t@t",
}
Result = dict[str, Any]
Check = Callable[[Result], None]


def node(identifier: str, **fields: Any) -> dict[str, Any]:
    return {
        "schema": "archkeel-contract-6",
        "id": identifier,
        "responsibilities": ["Own its directory."],
        **fields,
    }


def rule(identifier: str, kind: str, **fields: Any) -> dict[str, Any]:
    return {
        "id": identifier,
        "kind": kind,
        "rationale": "Keep it.",
        "provenance": ["docs/a.md"],
        "decided_by": "architect",
        **fields,
    }


# Fails in every case: the component `cli` imports the component `lib` in each tree.
NOISE = rule(
    "NOISE", "forbidden_dependency", source="app.cli", target="app.lib", include_type_checking=True
)


def provides(*names: str) -> dict[str, Any]:
    ops = [{"name": name, "binding": f"app.lib.impl:{name}"} for name in names]
    return {"provides": [{"id": "api", "operations": ops}]}


def requires(*through: str) -> dict[str, Any]:
    grant = {"component": "lib", "rationale": "Use it.", "through": list(through)}
    return {"requires": [grant]}


def judge(
    binary: Path,
    root: Path,
    files: dict[str, str],
    rule_under_test: dict[str, Any],
    lib: dict[str, Any] | None = None,
    cli: dict[str, Any] | None = None,
    exclude: tuple[str, ...] = (),
) -> Result:
    """Run `archkeel validate --json` on a marker-6 Python tree and return the result document."""
    files = {
        "src/app/__init__.py": "",
        "src/app/lib/__init__.py": "",
        "src/app/cli/__init__.py": "",
        "docs/a.md": "# a\n",
        **files,
    }
    for name, text in files.items():
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
    (root / "archkeel.toml").write_text(
        '[scan]\nlanguage = "python"\nroots = ["src"]\nnamespace = "app"\npython = "3.12"\n'
    )
    (root / "pyproject.toml").write_text('[project]\nrequires-python = ">=3.11"\n')
    nodes = {
        ".archkeel.json": node(
            "app",
            rules=[rule_under_test, NOISE],
            **({"scan": {"exclude": exclude}} if exclude else {}),
        ),
        "src/app/lib/.archkeel.json": node("lib", **(lib or {})),
        "src/app/cli/.archkeel.json": node("cli", **(cli or {})),
    }
    for name, document in nodes.items():
        (root / name).write_text(json.dumps(document))
    for step in (["init", "-q"], ["add", "-A"], ["commit", "-qm", "tree"]):
        subprocess.run(["git", "-C", str(root), *step], check=True, env=GIT)
    with pytest.MonkeyPatch.context() as patch:
        patch.setattr(core_only, "locate_core", lambda: binary)
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            core_only.run(["validate", "--root", str(root), "--json"])
    return json.loads(output.getvalue())  # type: ignore[no-any-return]


def verdict_of_the_rule_alone(result: Result, expected: str) -> dict[str, Any]:
    """`R` has its own verdict; the failing NOISE rule beside it does not change it."""
    frame = result["frame"]
    rows = {name: row[1] for name, row in frame["rules"].items()}
    assert rows["NOISE"] == "FAIL", rows
    assert rows["R"] == expected, (rows, frame.get("explained"))
    return frame  # type: ignore[no-any-return]


def sites(frame: dict[str, Any]) -> list[tuple[str, int]]:
    places = frame["locations"]
    return [
        (places[evidence]["path"], places[evidence]["line"])
        for detail in frame.get("details", {}).get("R", [])
        for evidence in detail["evidence"]
    ]


def holds(frame: dict[str, Any]) -> list[str]:
    return [hold["reason"] for hold in frame.get("rule_holds", {}).get("R", [])]


def passes(result: Result) -> None:
    frame = verdict_of_the_rule_alone(result, "PASS")
    assert "R" not in frame.get("details", {}) and "R" not in frame.get("rule_holds", {}), frame


def fails_at(path: str, line: int) -> Check:
    def check(result: Result) -> None:
        frame = verdict_of_the_rule_alone(result, "FAIL")
        assert frame["violations"]["R"] == 1 and sites(frame) == [(path, line)], frame
        assert "R" not in frame.get("rule_holds", {}), frame

    return check


def unknown_with(hold: str) -> Check:
    def check(result: Result) -> None:
        frame = verdict_of_the_rule_alone(result, "UNKNOWN")
        assert any(hold in why for why in holds(frame)), holds(frame)
        assert "R" not in frame.get("details", {}), frame

    return check


# ---- forbidden_construct (the Python collector states the written constructs) --------------------

CONSTRUCT = rule("R", "forbidden_construct", source="app", constructs=["any_annotation"])
USER = "from app.lib import impl\n\nX = impl\n"


def construct_tree(binary: Path, root: Path, impl: str) -> Result:
    files = {"src/app/lib/impl.py": impl, "src/app/cli/main.py": USER}
    return judge(binary, root, files, CONSTRUCT)


NO_ANY = "def f(x: int):\n    return x\n"
ANY = "from typing import Any\n\n\ndef f(x: Any):\n    return x\n"
UNREAD = "from app.other import Unknown\n\n\ndef f(x: Unknown):\n    return x\n"
CONSTRUCT_CASES: dict[str, tuple[str, Check, str]] = {
    "PASS": (NO_ANY, passes, ANY),
    "FAIL": (ANY, fails_at("src/app/lib/impl.py", 4), NO_ANY),
    "UNKNOWN": (UNREAD, unknown_with("a written form can hide a site of any_annotation"), NO_ANY),
}


# ---- unused_public (the public items are the operations that the node provides)
# -------------------

UNUSED = rule("R", "unused_public", source="app.lib")
USES_USED = "from app.lib.impl import used\n\nX = used()\n"
ONE = "def used():\n    return 1\n"
TWO = ONE + "\n\ndef unused():\n    return 2\n"
PLUGIN = {
    "symbol": "app.lib.impl:unused",
    "consumer": "a plugin that loads the library",
    "rationale": "The plugin is not in the scan.",
}


def test_an_unrelated_exclusion_cannot_make_a_test_a_production_user(
    release_core: Path, tmp_path: Path
) -> None:
    files = {
        "src/app/lib/impl.py": TWO,
        "src/app/cli/main.py": USES_USED,
        "src/app/cli/tests/test_client.py": "from app.lib.impl import unused\nunused()\n",
    }
    result = judge(
        release_core,
        tmp_path,
        files,
        UNUSED,
        lib=provides("used", "unused"),
        exclude=("generated",),
    )
    fails_at("src/app/lib/impl.py", 5)(result)
    assert "src/app/cli/tests/test_client.py" in result["frame"]["excluded_sources"]


def unused_tree(binary: Path, root: Path, variant: str) -> Result:
    impl = ONE if variant == "all used" else TWO
    names = ("used",) if variant == "all used" else ("used", "unused")
    users = {"external_users": [PLUGIN]} if variant == "unapproved external user" else {}
    files = {"src/app/lib/impl.py": impl, "src/app/cli/main.py": USES_USED}
    return judge(binary, root, files, {**UNUSED, **users}, lib=provides(*names))


UNUSED_CASES: dict[str, tuple[str, Check, str]] = {
    "PASS": ("all used", passes, "one unused"),
    "FAIL": ("one unused", fails_at("src/app/lib/impl.py", 5), "all used"),
    "UNKNOWN": (
        "unapproved external user",
        unknown_with("external_user has no approved decision"),
        "all used",
    ),
}


# ---- interface_boundary (a crossing must reach an interface that the node provides) -------------

BOUNDARY = rule("R", "interface_boundary")
IMPL = "def used():\n    return 1\n\n\ndef hidden():\n    return 2\n"
CROSSINGS = {
    "published": "from app.lib.impl import used\n\nX = used()\n",
    "internal": "from app.lib.impl import hidden\n\nX = hidden()\n",
    "unread": "from app.lib.impl import *\n\nX = used()\n",
}


def boundary_tree(binary: Path, root: Path, crossing: str) -> Result:
    files = {"src/app/lib/impl.py": IMPL, "src/app/cli/main.py": CROSSINGS[crossing]}
    return judge(binary, root, files, BOUNDARY, lib=provides("used"), cli=requires("api.used"))


BOUNDARY_CASES: dict[str, tuple[str, Check, str]] = {
    "PASS": ("published", passes, "internal"),
    "FAIL": ("internal", fails_at("src/app/cli/main.py", 1), "published"),
    "UNKNOWN": ("unread", unknown_with("unread import binding"), "published"),
}

KINDS: dict[str, tuple[Callable[[Path, Path, str], Result], dict[str, tuple[str, Check, str]]]] = {
    "forbidden_construct": (construct_tree, CONSTRUCT_CASES),
    "unused_public": (unused_tree, UNUSED_CASES),
    "interface_boundary": (boundary_tree, BOUNDARY_CASES),
}
CASES = [(kind, word) for kind in KINDS for word in ("PASS", "FAIL", "UNKNOWN")]
IDS = [f"{kind}-{word}" for kind, word in CASES]


@pytest.mark.parametrize(("kind", "word"), CASES, ids=IDS)
def test_the_rule_alone_has_its_verdict_beside_a_failing_rule(
    release_core: Path, tmp_path: Path, kind: str, word: str
) -> None:
    tree, cases = KINDS[kind]
    variant, check, _ = cases[word]
    check(tree(release_core, tmp_path, variant))


@pytest.mark.parametrize(("kind", "word"), CASES, ids=IDS)
def test_mutation_a_changed_tree_does_not_satisfy_the_check(
    release_core: Path, tmp_path: Path, kind: str, word: str
) -> None:
    # PASS is mutated by a violating or unread tree; FAIL and UNKNOWN by a clean tree.
    tree, cases = KINDS[kind]
    _, check, mutated = cases[word]
    with pytest.raises(AssertionError):
        check(tree(release_core, tmp_path, mutated))
