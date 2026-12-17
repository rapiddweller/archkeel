# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A Python import-system window needs approval of its exact expression."""

import json
import subprocess
import sys
from pathlib import Path

import pytest
from contract_projects import CONTRACT, approve, project, rule
from core_support import run
from corpus_support import commit_tree
from jsonschema import Draft202012Validator

from archkeel.cli import core_only


@pytest.mark.parametrize(
    ("kind", "witness"),
    [
        ("python_import_system", {"python_operation": {"operation": "sys.path", "statement": "x"}}),
        ("typescript_outside_script", {"global_names": ["written"]}),
    ],
)
def test_window_pattern_schema_rejects_retired_forms(kind: str, witness: dict) -> None:
    root = Path(__file__).resolve().parents[1]
    schema = json.loads((root / "schema/archkeel-contract-6.schema.json").read_text())
    validator = Draft202012Validator(
        {"$ref": "#/$defs/NodeDocumentWindowPattern", "$defs": schema["$defs"]}
    )
    pattern = {
        "id": "P",
        "premise_id": "P-1",
        "window_kind": kind,
        "site": {"path": "tools/run.py", "caller": "", "witness": witness},
        "decided_by": "agent",
        "authored_by": "agent",
        "approved_by": "fixture reviewer",
        "rationale": "Review this operation.",
        "entry_digest": "0" * 64,
    }
    assert not validator.is_valid(pattern)
    pattern["site"]["witness"] = {"exact_operation": {"anchor": "1" * 64, "digest": "2" * 64}}
    assert validator.is_valid(pattern)
    pattern["site"]["count"] = 1
    assert not validator.is_valid(pattern)
    del pattern["site"]["count"]
    pattern["site"]["witness"] = "1" * 64
    assert not validator.is_valid(pattern)


def _refused(release_core: Path, root: Path, monkeypatch: pytest.MonkeyPatch) -> str:
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    code, result = run("validate", "--root", str(root))
    assert code == 2, result
    assert "frame" not in result, result
    return json.dumps(result)


FILES = {"src/app/__init__.py": "", "src/app/a.py": "value = 1\n"}
PATTERN = {
    "id": "P1",
    "premise_id": "P1",
    "window_kind": "dynamic_import",
    "site": {"path": "src/app/a.py", "caller": "run", "witness": 2},
    "decided_by": "agent",
    "authored_by": "agent",
    "approved_by": "fixture reviewer",
    "rationale": "Review this operation.",
    "entry_digest": "0" * 64,
}


@pytest.mark.parametrize(
    ("key", "entries", "message"),
    [
        ("trojan_horse_reach", [{"path": "a"}], "trojan_horse_reach approvals are retired"),
        ("window_approvals", [{"path": "outside/boot.js"}], "window_approvals are retired"),
    ],
)
def test_a_retired_approval_form_is_refused_by_name(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    key: str,
    entries: list,
    message: str,
) -> None:
    root = project(tmp_path, "python", FILES, declarations={key: entries})
    assert message in _refused(release_core, root, monkeypatch)
    # Mutation: the same tree without the retired key gives a verdict.
    clean = project(tmp_path / "clean", "python", FILES)
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    assert run("validate", "--root", str(clean))[1]["frame"]


@pytest.mark.parametrize(
    ("kind", "message"),
    [
        ("dynamic_import", "invalid type"),
        ("python_runtime", "invalid type"),
        ("typescript_runtime", "invalid type"),
        ("dart_mirror", "invalid type"),
        ("dart_isolate", "invalid type"),
        ("rust_dispatch", "unknown variant `rust_dispatch`"),
    ],
)
def test_window_pattern_without_an_exact_witness_is_refused(
    kind: str, message: str, tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    pattern = {**PATTERN, "window_kind": kind}
    if kind == "rust_dispatch":
        pattern["site"] = {
            "path": "src/app/a.py",
            "caller": "app::run",
            "witness": {
                "rust_dispatch": {"operations": [{"kind": "fn_pointer", "signature": "fn()"}]}
            },
        }
    root = project(tmp_path, "python", FILES, declarations={"window_patterns": [pattern]})
    assert message in _refused(release_core, root, monkeypatch)


def test_python_import_system_approval_is_exact(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    script = tmp_path / "src/app/start.py"
    original = "import sys\nsys.path.append('one')\n"
    assert subprocess.run([sys.executable, "-I", "-c", original], check=False).returncode == 0
    files = {
        "src/app/__init__.py": "",
        "src/app/lib/__init__.py": "",
        "src/app/start.py": original,
    }
    assign = rule("ASSIGN", "complete_assignment", source="app")
    root = project(tmp_path, "python", files, rules=[assign])
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)

    def frame() -> dict:
        return run("validate", "--root", str(root))[1]["frame"]

    before = frame()
    windows = before["windows"]["WINDOWS-ACCEPTED"]
    assert before["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL"
    assert len(windows) == 1, windows
    site = windows[0]["runtime_site"]
    assert site["path"] == "src/app/start.py"
    assert "exact_operation" in site["witness"]

    approve(root, "python_import_system", [site])
    approved = frame()
    assert approved["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL", approved
    assert approved["status"] == "FAIL", approved
    assert approved["windows"]["WINDOWS-ACCEPTED"][0]["rejected_approvals"][0]["reason"] == (
        "human_authorization_missing"
    )

    script.write_text("import sys\n# Unrelated comment.\nsys.path.append( 'one' )\n")
    commit_tree(root)
    assert frame()["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL"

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
    assert unread["status"] == "FAIL", unread
    assert unread["collection_gaps"], unread
    script.write_text("import sys\nsys.path.append('two')\n")
    commit_tree(root)
    failed = frame()
    assert failed["status"] == "FAIL", failed
    assert failed["collection_gaps"], failed

    script.write_text(original)
    broken.write_text("")
    (root / "src/app/client.py").write_text("import app.lib\n")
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
    document = json.loads((root / CONTRACT).read_text())
    no_lib = rule(
        "NO-LIB", "forbidden_dependency", source="app.client", target="app.lib",
        include_type_checking=True,
    )  # fmt: skip
    document["rules"] = [no_lib]
    (root / CONTRACT).write_text(json.dumps(document))
    commit_tree(root)
    violation = frame()
    assert violation["rules"]["NO-LIB"][1] == "FAIL", violation
    assert violation["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL", violation
    assert violation["status"] == "FAIL", violation
