# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-512: a run without a UML target has no need, so the frame does not change.

Each case runs one marker-6 tree twice through the default CLI and the release core: once without
a UML target and once with a UML declaration in the root node. The two frames are equal in every
key except these (the measured difference, asserted exactly):

1. the UML rule row, its hold, its linked gaps and its audit rows (they exist only with the target);
2. the overall `status`;
3. the identity of the edited node: its entry in `contract_files`, and `contract_digest` (which
   the windows repeat in `component`), because the edited node is the root;
4. the commit head of the snapshot, because the edit is a commit.

The negative case edits a node without a UML declaration, after the target exists: the UML row id,
its verdict and its rows stay equal, and only the digest of that node moves.
"""

from __future__ import annotations

import json
import re
import shutil
import subprocess
import tomllib
from pathlib import Path
from typing import Any

import pytest
from core_support import run

from archkeel.cli import core_only

FIXTURES = Path(__file__).resolve().parents[1] / "fixtures"
UML = "UML-TARGET-"
# Fixtures of the three source languages of the core. H-typescript has a UML target of its own.
NAMES = [
    "H-typescript",
    "L-nest-realworld",
    "I-flutter-shop",
    "K-python-realworld",
    "M-review-workflow",
    "J-compass",
]
GIT = ["git", "-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"]


@pytest.fixture(autouse=True)
def release(release_core: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)


def _commit(root: Path, message: str) -> None:
    for command in (["add", "-A"], ["commit", "-q", "-m", message]):
        subprocess.run([*GIT, *command], cwd=root, check=True, capture_output=True)


def _contracts(root: Path) -> list[Path]:
    """The root document and the mounted documents: a marker-6 tree or a flat contract."""
    if (root / ".archkeel.json").is_file():
        return [root / ".archkeel.json"]
    return [root / "architecture-contract.json", *sorted((root / "contracts").glob("*.json"))]


def _copy(tmp_path: Path, name: str) -> Path:
    """A clean repository of the fixture without a UML target in any of its contracts."""
    root = tmp_path / name
    shutil.copytree(FIXTURES / name, root)
    for path in _contracts(root):
        contract = json.loads(path.read_text(encoding="utf-8"))
        declarations = contract.get("declarations", {})
        declarations.pop("uml", None)
        if not declarations:
            contract.pop("declarations", None)
        path.write_text(json.dumps(contract, indent=2), encoding="utf-8")
    subprocess.run([*GIT, "init", "-q"], cwd=root, check=True, capture_output=True)
    _commit(root, "fixture")
    return root


def _declare(root: Path) -> None:
    """Add a UML target with one module entity: the run now has the need of the UML target."""
    scan = tomllib.loads((root / "archkeel.toml").read_text(encoding="utf-8"))["scan"]
    path = _contracts(root)[0]
    contract = json.loads(path.read_text(encoding="utf-8"))
    provenance = (
        contract["components"][0]["provenance"]
        if "components" in contract
        else contract["rules"][0]["provenance"]
    )
    module = {
        "id": "m",
        "kind": "module",
        "qualified_name": f"{scan['namespace']}.nothing",
        "language": scan.get("language", "python"),
        "presence": "planned",
        "provenance": provenance,
        "responsibilities": ["Hold it."],
    }
    uml = {"schema_version": "1.1.0", "entities": [module], "relationships": [], "scopes": []}
    contract.setdefault("declarations", {})["uml"] = uml
    path.write_text(json.dumps(contract, indent=2), encoding="utf-8")
    _commit(root, "uml")


def _frame(root: Path) -> dict[str, Any]:
    _, envelope = run("validate", "--root", str(root))
    frame = envelope["frame"]
    assert isinstance(frame, dict)
    return frame


Frame = dict[str, Any]


def _flat(value: Any, path: str = "") -> dict[str, Any]:
    """Every leaf of a frame under its path; a list index is part of the path.

    The `verification` block lists its rows in rule order. A row that appears shifts every index
    after it, so there a row is addressed by its own id: the shift is no change of the other rows.
    """
    if isinstance(value, dict):
        return {
            k: v for key, item in value.items() for k, v in _flat(item, f"{path}/{key}").items()
        }
    if isinstance(value, list):
        if path.startswith("/verification/gaps[") and path.endswith("/affected_rules"):
            assert value == sorted(set(value))
            return {f"{path}[{rule}]": rule for rule in value}
        keyed = path.startswith("/verification") and _row_keys(value)
        return {
            k: v
            for i, item in enumerate(value)
            for k, v in _flat(item, f"{path}[{keyed[i] if keyed else i}]").items()
        }
    return {path: value}


def _row_keys(rows: list[Any]) -> list[str]:
    """The ids of a list of rows, or nothing when the rows have no unique `id` or `rule`."""
    keys = [str(row.get("id", row.get("rule"))) for row in rows if isinstance(row, dict)]
    return keys if len(keys) == len(rows) and len(set(keys)) == len(keys) else []


def _moved(before: Frame, after: Frame) -> set[str]:
    """The paths that differ between two frames, in either direction."""
    one, two = _flat(before), _flat(after)
    return {
        path for path in one.keys() | two.keys() if one.get(path, _ABSENT) != two.get(path, _ABSENT)
    }


_ABSENT = object()
# The snapshot binds the commit that carries the edit, so the UML edit moves the head: it is the
# commit identity, not a verdict. Three exact JSON pointers hold it.
COMMIT = frozenset(
    {
        "/coverage[0]/snapshot/git_head",
        "/self_test/collect/request/snapshot/git_head",
        "/verification/revision/git_head",
    }
)
NODE_DIGEST = re.compile(r"^/windows/[^/]+\[\d+\]/component/contract_digest$")


def _is_uml(path: str) -> bool:
    return UML in path or path.startswith(("/explain/audit", "/rule_holds", "/explained"))


def _is_overall(path: str) -> bool:
    """The overall verdict and its counts move with the UML row (class 2)."""
    return path in {
        "/status",
        "/verification/status",
        "/verification/declared_rules_count",
        "/verification/evaluated_rules_count",
    } or path.startswith("/verification/counts/")


def _is_identity(path: str, node: str) -> bool:
    return (
        path
        in {
            "/contract_digest",
            "/contract_revision",
            "/verification/revision/contract_revision",
        }
        or path == f"/self_test/collect/contract_files/{node}"
        or bool(NODE_DIGEST.match(path))
    )


def _unexplained(moved: set[str], node: str) -> set[str]:
    """What moved outside the four classes: a Core defect, never a reason to loosen the test."""
    return {
        path
        for path in moved
        if not (_is_uml(path) or _is_overall(path) or _is_identity(path, node) or path in COMMIT)
    }


@pytest.mark.parametrize("name", NAMES)
@pytest.mark.usefixtures("typescript_compiler")
def test_a_uml_target_changes_only_its_rows_and_the_identity_of_its_node(
    tmp_path: Path, name: str
) -> None:
    root = _copy(tmp_path, name)
    plain = _frame(root)
    assert not [rule for rule in plain["rules"] if rule.startswith(UML)]
    _declare(root)
    needed = _frame(root)
    [row] = [rule for rule in needed["rules"] if rule.startswith(UML)]
    # The new rule can link existing collection gaps only through its own evidence.
    referenced = set(needed.get("rule_windows", {}).get(row, {}).get("ids", []))
    for hold in needed.get("rule_holds", {}).get(row, []):
        referenced.update(hold["gap_ids"])
    gaps = needed["verification"]["gaps"]
    assert {g["id"] for g in gaps if row in g.get("affected_rules", [])} == referenced.intersection(
        g["id"] for g in gaps if g["source"] == "collection"
    )
    moved = _moved(plain, needed)
    assert _unexplained(moved, ".archkeel.json") == set(), name
    # The measured difference is present, so the test is no vacuous equality.
    assert any(path.startswith(f"/rules/{row}") for path in moved)
    assert any(path.startswith("/explain/audit") for path in moved)
    assert (
        "/contract_digest" in moved and "/self_test/collect/contract_files/.archkeel.json" in moved
    )
    files = _flat(needed)
    for path, digest in files.items():
        if path.startswith("/self_test/collect/contract_files/") and not path.endswith(
            ".archkeel.json"
        ):
            assert digest == _flat(plain)[path], path


@pytest.mark.parametrize("name", NAMES)
@pytest.mark.usefixtures("typescript_compiler")
def test_an_edit_of_a_node_without_a_target_leaves_the_uml_row_and_the_other_nodes_alone(
    tmp_path: Path, name: str
) -> None:
    root = _copy(tmp_path, name)
    _declare(root)
    before = _frame(root)
    [row] = [rule for rule in before["rules"] if rule.startswith(UML)]
    node = sorted(path for path in _node_files(root) if path != ".archkeel.json")[0]
    path = root / node
    document = json.loads(path.read_text(encoding="utf-8"))
    document["responsibilities"] = [*document["responsibilities"], "Stay small."]
    path.write_text(json.dumps(document, indent=2), encoding="utf-8")
    _commit(root, "edit")
    after = _frame(root)
    assert after["rules"][row] == before["rules"][row]
    assert after["explained"].get(row) == before["explained"].get(row)
    moved = _moved(before, after)
    assert _unexplained(moved, node) == set(), (name, sorted(moved)[:5])
    assert not any(_is_uml(p) and not _is_identity(p, node) and p not in COMMIT for p in moved)
    assert f"/self_test/collect/contract_files/{node}" in moved


def _node_files(root: Path) -> list[str]:
    return [p.relative_to(root).as_posix() for p in root.rglob(".archkeel.json")]
