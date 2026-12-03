# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A Python import-system window needs approval of its exact expression."""

import hashlib
import json
import shutil
import subprocess
import sys
from pathlib import Path

import pytest
from core_support import run
from corpus_support import commit_tree
from jsonschema import Draft202012Validator
from python_interface_plants import Plant, build

from archkeel.cli import core_only


@pytest.mark.parametrize("version", ["3.25", "3.26"])
@pytest.mark.parametrize(
    ("kind", "witness"),
    [
        ("python_import_system", {"python_operation": {"operation": "sys.path", "statement": "x"}}),
        ("typescript_outside_script", {"global_names": ["written"]}),
    ],
)
def test_window_pattern_schema_rejects_retired_forms(
    version: str, kind: str, witness: dict
) -> None:
    root = Path(__file__).resolve().parents[1]
    schema = json.loads((root / f"schema/architecture-contract-{version}.schema.json").read_text())
    validator = Draft202012Validator({"$ref": "#/$defs/windowPattern", "$defs": schema["$defs"]})
    pattern = {
        "id": "P",
        "premise_id": "P-1",
        "window_kind": kind,
        "bound": {"paths": ["tools/run.py"]},
        "members": [{"path": "tools/run.py", "caller": "", "witness": witness, "count": 1}],
        "decided_by": "agent",
        "authored_by": "agent",
        "approved_by": "fixture reviewer",
        "rationale": "Review this group.",
        "entry_digest": "0" * 64,
    }
    assert validator.is_valid(pattern)
    pattern["window_kind"] = (
        "typescript_outside_script" if kind == "python_import_system" else "python_import_system"
    )
    assert not validator.is_valid(pattern)
    pattern["window_kind"] = "rust_dispatch"
    assert not validator.is_valid(pattern)
    pattern["window_kind"] = kind
    pattern["members"][0]["witness"] = "1" * 64
    assert not validator.is_valid(pattern)


def test_legacy_partial_approval_fixture_executes_both_imports() -> None:
    root = (
        Path(__file__).resolve().parents[1] / "native/contract/tests/fixtures/py-partial-approval"
    )
    code = (
        "import runpy, sys; "
        "sys.path.insert(0, 'src'); "
        "site = runpy.run_path('src/app/a.py'); "
        "assert site['first']('math').sqrt(4) == 2; "
        "assert site['second']('app.b').b.VALUE == 2"
    )
    subprocess.run([sys.executable, "-I", "-B", "-c", code], cwd=root, check=True)


def test_legacy_partial_approval_is_refused(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    fixture = (
        Path(__file__).resolve().parents[1] / "native/contract/tests/fixtures/py-partial-approval"
    )
    root = tmp_path / "repo"
    shutil.copytree(fixture, root)
    commit_tree(root)
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    code, result = run("validate", "--root", str(root))
    assert code == 2, result
    assert "trojan_horse_reach approvals are retired" in json.dumps(result), result
    assert "window_patterns" in json.dumps(result), result


@pytest.mark.parametrize(
    ("kind", "message"),
    [
        ("dynamic_import", "legacy window pattern witnesses are retired"),
        ("python_runtime", "legacy window pattern witnesses are retired"),
        ("typescript_runtime", "legacy window pattern witnesses are retired"),
        ("dart_mirror", "legacy window pattern witnesses are retired"),
        ("dart_isolate", "legacy window pattern witnesses are retired"),
        ("rust_dispatch", "closed, unique facts"),
    ],
)
def test_window_pattern_without_an_exact_witness_is_refused(
    kind: str, message: str, tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    fixture = (
        Path(__file__).resolve().parents[1] / "native/contract/tests/fixtures/py-partial-approval"
    )
    root = tmp_path / "repo"
    shutil.copytree(fixture, root)
    path = root / "architecture-contract.json"
    contract = json.loads(path.read_text())
    contract["schema_version"] = "3.25.0"
    contract["declarations"] = {
        "window_patterns": [
            {
                "id": "P1",
                "premise_id": "P1",
                "window_kind": kind,
                "bound": {"modules": ["app.a"]},
                "members": [
                    {
                        "module": "app.a",
                        "path": "src/app/a.py",
                        "anchor": "1" * 64,
                        "witness": "2" * 64,
                    }
                ],
                "decided_by": "agent",
                "authored_by": "agent",
                "approved_by": "fixture reviewer",
                "rationale": "Review this operation.",
                "entry_digest": "0" * 64,
            }
        ]
    }
    if kind == "rust_dispatch":
        member = contract["declarations"]["window_patterns"][0]["members"][0]
        member.pop("anchor")
        member["caller"] = "app::run"
        member["count"] = 1
        member["witness"] = {
            "rust_dispatch": {"operations": [{"kind": "fn_pointer", "signature": "fn()"}]}
        }
    path.write_text(json.dumps(contract))
    commit_tree(root)
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    code, result = run("validate", "--root", str(root))
    assert code == 2, result
    assert message in json.dumps(result), result


def test_legacy_file_approval_is_refused(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    fixture = (
        Path(__file__).resolve().parents[1] / "native/contract/tests/fixtures/py-partial-approval"
    )
    root = tmp_path / "repo"
    shutil.copytree(fixture, root)
    path = root / "architecture-contract.json"
    contract = json.loads(path.read_text())
    contract["declarations"] = {"window_approvals": [{"path": "outside/boot.js"}]}
    path.write_text(json.dumps(contract))
    commit_tree(root)
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    code, result = run("validate", "--root", str(root))
    assert code == 2, result
    assert "window_approvals are retired" in json.dumps(result), result


def test_python_import_system_approval_is_exact(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "repo"
    root.mkdir()
    script = root / "src/app/start.py"
    original = "import sys\nsys.path.append('one')\n"
    assert subprocess.run([sys.executable, "-I", "-c", original], check=False).returncode == 0
    build(
        root,
        Plant(
            "outside",
            "",
            ("app.lib",),
            {
                "src/app/lib/__init__.py": "",
                "src/app/start.py": original,
            },
        ),
    )
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    contract_path = root / "architecture-contract.json"
    contract = json.loads(contract_path.read_text())
    component = contract["components"][0]
    component["packages"] = ["app"]
    component["exact_modules"] = []
    contract["components"] = [component]
    contract["rules"] = [
        {
            "id": "ASSIGN",
            "kind": "complete_assignment",
            "source": "app",
            "rationale": "Assign the modules.",
            "provenance": ["docs/target.md"],
            "decided_by": "architect",
        }
    ]
    contract_path.write_text(json.dumps(contract))
    commit_tree(root)

    def frame() -> dict:
        return run("validate", "--root", str(root))[1]["frame"]

    before = frame()
    windows = before["windows"]["WINDOWS-ACCEPTED"]
    assert before["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL"
    assert len(windows) == 1, windows
    site = windows[0]["runtime_site"]
    assert site["path"] == "src/app/start.py"
    assert "python_operation" in site["witness"]

    contract = json.loads(contract_path.read_text())
    contract["schema_version"] = "3.25.0"
    pattern = {
        "id": "OUTSIDE-REVIEW",
        "premise_id": "P-OUTSIDE",
        "window_kind": "python_import_system",
        "bound": {"paths": [site["path"]]},
        "members": [{**site, "count": 1}],
        "decided_by": "agent",
        "authored_by": "agent",
        "approved_by": "fixture reviewer",
        "rationale": "Review this exact expression.",
    }
    pattern["entry_digest"] = hashlib.sha256(
        json.dumps(pattern, sort_keys=True, separators=(",", ":")).encode()
    ).hexdigest()
    contract.setdefault("declarations", {})["window_patterns"] = [pattern]
    contract_path.write_text(json.dumps(contract))
    commit_tree(root)
    approved = frame()
    assert approved["rules"]["WINDOWS-ACCEPTED"][1] == "CONDITIONAL_PASS", approved
    assert approved["status"] == "CONDITIONAL_PASS", approved
    assert approved["scope_holds"]["WINDOWS-ACCEPTED"]["count"] == 0, approved

    script.write_text(
        "import sys\n# This comment does not change the operation.\nsys.path.append('one')\n"
    )
    commit_tree(root)
    assert frame()["rules"]["WINDOWS-ACCEPTED"][1] == "CONDITIONAL_PASS"

    for changed in [
        "import sys\nsys.path.append('one'); sys.path.append('two')\n",
        "import sys\nsys.path.append('one'); sys.path.append('one')\n",
        "import sys\nsys.path.append('two')\n",
    ]:
        assert subprocess.run([sys.executable, "-I", "-c", changed], check=False).returncode == 0
        script.write_text(changed)
        commit_tree(root)
        result = frame()
        assert result["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL", result

    script.write_text(original)
    broken = root / "src/app/broken.py"
    broken.write_text("def broken(:\n")
    commit_tree(root)
    unread = frame()
    assert unread["status"] == "UNKNOWN", unread
    assert unread["collection_gaps"], unread
    script.write_text("import sys\nsys.path.append('two')\n")
    commit_tree(root)
    failed = frame()
    assert failed["status"] == "FAIL", failed
    assert failed["collection_gaps"], failed

    script.write_text(original)
    broken.write_text("")
    client = root / "src/app/client.py"
    client.write_text("import app.lib\n")
    subprocess.run(
        [
            sys.executable,
            "-I",
            "-B",
            "-c",
            "import sys; sys.path.insert(0, 'src'); import app.client",
        ],
        cwd=root,
        check=True,
    )
    contract = json.loads(contract_path.read_text())
    contract["rules"] = [
        {
            "id": "NO-LIB",
            "kind": "forbidden_dependency",
            "source": "app.client",
            "target": "app.lib",
            "include_type_checking": True,
            "rationale": "Keep the boundary.",
            "provenance": ["docs/target.md"],
            "decided_by": "architect",
        }
    ]
    contract_path.write_text(json.dumps(contract))
    commit_tree(root)
    violation = frame()
    assert violation["rules"]["NO-LIB"][1] == "FAIL", violation
    assert violation["rules"]["WINDOWS-ACCEPTED"][1] == "CONDITIONAL_PASS", violation
    assert violation["status"] == "FAIL", violation
