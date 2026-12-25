# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Python `archkeel init` skeleton and `--from-snapshot` end-to-end tests."""

from __future__ import annotations

import contextlib
import io
import json
import subprocess
from pathlib import Path
from typing import Any

import pytest

from archkeel.cli import core_explorer, core_only, init_discovery
from archkeel.cli.init_areas import NothingToDraft
from archkeel.cli.init_discovery import NODE, SIDECAR, create_contract, skeleton
from archkeel.exchange import core_contract
from archkeel.exchange.core_binding import ProjectRoot
from archkeel.exchange.core_json import CoreError
from archkeel.explorer.draft import write as draft_write

GIT = ["git", "-c", "user.email=t@example.invalid", "-c", "user.name=Test"]


def _commit(repo: Path) -> Path:
    for step in (["init", "-q"], ["add", "-A"], ["commit", "-qm", "init"]):
        subprocess.run(
            ["git", *step] if step[0] != "commit" else [*GIT, *step],
            cwd=repo,
            check=True,
        )
    return repo


def _write(root: Path, files: dict[str, str]) -> Path:
    for rel, text in files.items():
        target = root / rel
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(text, encoding="utf-8")
    return root


def _cli(binary: Path, monkeypatch: pytest.MonkeyPatch, *argv: str) -> tuple[int, dict[str, Any]]:
    monkeypatch.setattr(core_only, "locate_core", lambda: binary)
    monkeypatch.setattr(init_discovery, "locate_core", lambda: binary)
    out = io.StringIO()
    with contextlib.redirect_stdout(out), contextlib.redirect_stderr(io.StringIO()):
        code = core_only.run([*argv, "--json"])
    return code, json.loads(out.getvalue())


def _explore_snapshot(
    repo: Path, binary: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> Path:
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    monkeypatch.setattr(core_only, "locate_core", lambda: binary)
    captured: list[Path] = []

    def capture(
        _options: object,
        _mode: object,
        _project: ProjectRoot,
        _binary: Path,
        _snapshot: object,
        path: Path,
        _rescan: object,
        _reasons: object,
    ) -> int:
        captured.append(path)
        print(json.dumps({"outcome": "completed", "snapshot": str(path)}))
        return 0

    monkeypatch.setattr(core_explorer, "_launch_snapshot", capture)
    out = io.StringIO()
    with contextlib.redirect_stdout(out), contextlib.redirect_stderr(io.StringIO()):
        code = core_only.run(["explore", "--root", str(repo), "--no-open", "--port", "0", "--json"])
    assert code == 0, out.getvalue()
    assert len(captured) == 1
    return captured[0]


def _assert_draft_only(root: Path, expected_ids: set[str]) -> None:
    for path in root.rglob(NODE):
        doc = json.loads(path.read_text(encoding="utf-8"))
        assert doc["schema"] == "archkeel-contract-6"
        assert doc["responsibilities"] == ["TODO"]
        assert "decided_by" not in doc
        assert "requires" not in doc
        assert "provides" not in doc
    actual_ids = {json.loads(path.read_text(encoding="utf-8"))["id"] for path in root.rglob(NODE)}
    assert actual_ids == expected_ids


def test_python_flat_package_and_text_recommendation(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    repo = _write(
        tmp_path / "flat",
        {
            "pyproject.toml": '[project]\nname = "shop_app"\nrequires-python = ">=3.11"\n',
            "shop/__init__.py": "",
            "shop/api/__init__.py": "",
            "shop/api/routes.py": "from shop.core import calc\n",
            "shop/core/__init__.py": "",
            "shop/core/calc.py": "def run() -> int:\n    return 1\n",
        },
    )
    _commit(repo)
    monkeypatch.setattr(init_discovery, "locate_core", lambda: release_core)
    code = core_only.run(["init", "--root", str(repo), "--text"])
    stdout = capsys.readouterr().out
    assert code == 0, stdout
    assert "archkeel init --from-snapshot <SNAPSHOT> --out <FOLDER>" in stdout
    toml = (repo / "archkeel.toml").read_text(encoding="utf-8")
    assert 'language = "python"' in toml and 'namespace = "shop"' in toml
    assert 'roots = ["shop"]' in toml
    assert (repo / NODE).is_file()
    assert (repo / "shop/api" / NODE).is_file() and (repo / "shop/core" / NODE).is_file()
    assert not (repo / "shop/root" / NODE).exists()
    _assert_draft_only(repo, {"shop", "api", "core"})


def test_python_src_layout_explore_and_from_snapshot(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    repo = _write(
        tmp_path / "src_repo",
        {
            "pyproject.toml": '[project]\nname = "shop"\nrequires-python = ">=3.11"\n',
            "src/shop/__init__.py": "",
            "src/shop/cli/__init__.py": "",
            "src/shop/cli/main.py": "from shop.lib.calc import total\n",
            "src/shop/lib/__init__.py": "",
            "src/shop/lib/calc.py": "def total() -> int:\n    return 1\n",
        },
    )
    _commit(repo)
    code, doc = _cli(release_core, monkeypatch, "init", "--root", str(repo))
    assert code == 0, doc
    assert sorted(doc["files"]) == sorted(
        ["archkeel.toml", NODE, f"src/shop/cli/{NODE}", f"src/shop/lib/{NODE}"]
    )
    tree = core_contract.read_tree(repo.resolve(), release_core)
    documents = tree["documents"]
    assert isinstance(documents, dict) and tree["issues"] == []
    assert {doc["id"] for doc in documents.values()} == {"shop", "cli", "lib"}
    assert all(not doc.get("requires") and not doc.get("holds") for doc in documents.values())

    _commit(repo)
    snap = _explore_snapshot(repo, release_core, tmp_path, monkeypatch)
    out_dir = tmp_path / "proposals"
    code, sidecar_doc = _cli(
        release_core,
        monkeypatch,
        "init",
        "--root",
        str(repo),
        "--from-snapshot",
        str(snap),
        "--out",
        str(out_dir),
    )
    assert code == 0, sidecar_doc
    assert sidecar_doc["files"] == [SIDECAR]
    assert sidecar_doc["proposed_grants"] == 1
    payload = json.loads((out_dir / SIDECAR).read_text(encoding="utf-8"))
    assert payload["proposed_grants"][0]["consumer"] == "cli"
    assert payload["proposed_grants"][0]["provider"] == "lib"


def test_python_multi_package_layout_and_from_snapshot(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    repo = _write(
        tmp_path / "multi_pkg",
        {
            "pyproject.toml": '[project]\nname = "acme_suite"\nrequires-python = ">=3.11"\n',
            "src/alpha/__init__.py": "",
            "src/alpha/app.py": "from beta import service\n",
            "src/beta/__init__.py": "",
            "src/beta/service.py": "def serve() -> int:\n    return 2\n",
        },
    )
    _commit(repo)
    code, doc = _cli(release_core, monkeypatch, "init", "--root", str(repo))
    assert code == 0, doc
    assert sorted(doc["files"]) == sorted(
        ["archkeel.toml", NODE, f"src/alpha/{NODE}", f"src/beta/{NODE}"]
    )
    config = (repo / "archkeel.toml").read_text(encoding="utf-8")
    assert 'namespace = ""' in config and 'roots = ["src"]' in config
    assert "import_roots_ambiguous" not in config
    _assert_draft_only(repo, {"acme-suite", "alpha", "beta"})

    _commit(repo)
    snap = _explore_snapshot(repo, release_core, tmp_path, monkeypatch)
    out_dir = tmp_path / "out_multi"
    code, sidecar_doc = _cli(
        release_core,
        monkeypatch,
        "init",
        "--root",
        str(repo),
        "--from-snapshot",
        str(snap),
        "--out",
        str(out_dir),
    )
    assert code == 0, sidecar_doc
    assert sidecar_doc["proposed_grants"] == 1


@pytest.mark.parametrize(
    ("extra_toml", "files", "expected_roots", "expected_ns", "expected_ids"),
    [
        (
            '[tool.setuptools.packages.find]\nwhere = ["."]\ninclude = ["pkg_ce*"]\n'
            'exclude = ["tests_ce"]\nnamespaces = true\n',
            {
                "pkg_ce/__init__.py": "",
                "pkg_ce/randomness.py": "SEED = 1\n",
                "pkg_ce/authoring/__init__.py": "",
                "pkg_ce/authoring/model.py": "x = 1\n",
                "pkg_ce/engine/__init__.py": "",
                "pkg_ce/engine/run.py": "y = 2\n",
                "tests_ce/helper.py": "z = 3\n",
                "benchmarks/bench.py": "b = 4\n",
            },
            'roots = ["pkg_ce"]',
            'namespace = "pkg_ce"',
            {"pkg-ce", "authoring", "engine"},
        ),
        (
            '[tool.setuptools.packages.find]\nwhere = ["."]\nnamespaces = true\n',
            {
                "acme/billing/invoice.py": "x = 1\n",
                "acme/orders/cart.py": "y = 2\n",
            },
            'roots = ["acme"]',
            'namespace = "acme"',
            {"acme", "billing", "orders"},
        ),
        (
            '[tool.setuptools.packages.find]\nwhere = ["."]\ninclude = ["acme.billing*"]\n'
            "namespaces = true\n",
            {
                "acme/billing/__init__.py": "",
                "acme/billing/mod.py": "x = 1\n",
                "acme/legacy/__init__.py": "",
                "acme/legacy/old.py": "y = 2\n",
            },
            'roots = ["acme"]',
            'namespace = "acme"',
            {"acme", "billing"},
        ),
        (
            '[tool.setuptools]\npackage-dir = {"" = "lib"}\n'
            '[tool.setuptools.packages.find]\nwhere = ["lib"]\n',
            {
                "lib/alpha/__init__.py": "",
                "lib/alpha/a.py": "x = 1\n",
                "lib/beta/__init__.py": "",
                "lib/beta/b.py": "y = 2\n",
            },
            'roots = ["lib"]',
            'namespace = ""',
            {"demo-proj", "alpha", "beta"},
        ),
        (
            '[tool.setuptools.packages.find]\nwhere = ["src"]\nnamespaces = false\n',
            {
                "src/core_pkg/__init__.py": "",
                "src/core_pkg/sub/__init__.py": "",
                "src/core_pkg/sub/a.py": "x = 1\n",
                "src/core_pkg/ns_only/b.py": "y = 2\n",
            },
            'roots = ["src/core_pkg"]',
            'namespace = "core_pkg"',
            {"core-pkg", "sub"},
        ),
    ],
)
def test_python_setuptools_find_and_namespace_layouts(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    extra_toml: str,
    files: dict[str, str],
    expected_roots: str,
    expected_ns: str,
    expected_ids: set[str],
) -> None:
    repo = _write(
        tmp_path / "proj",
        {
            "pyproject.toml": (
                '[project]\nname = "demo_proj"\nrequires-python = ">=3.11"\n\n' + extra_toml
            ),
            **files,
        },
    )
    _commit(repo)
    code, doc = _cli(release_core, monkeypatch, "init", "--root", str(repo))
    assert code == 0, doc
    config = (repo / "archkeel.toml").read_text(encoding="utf-8")
    assert expected_roots in config and expected_ns in config
    assert "import_roots_ambiguous" not in config
    _assert_draft_only(repo, expected_ids)
    # Core reads the drafted contract without errors.
    read_back = core_contract.read_tree(repo.resolve(), release_core)["documents"]
    assert isinstance(read_back, dict)
    assert {c["id"] for c in read_back.values()} == expected_ids


def test_python_existing_scan_config_drafts_into_out(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    repo = _write(
        tmp_path / "configured",
        {
            "archkeel.toml": (
                '[scan]\nlanguage = "python"\nnamespace = "custom"\nroots = ["app/custom"]\n'
            ),
            "app/custom/__init__.py": "",
            "app/custom/one/__init__.py": "",
            "app/custom/one/m.py": "x = 1\n",
            "app/custom/two/__init__.py": "",
            "app/custom/two/n.py": "y = 2\n",
        },
    )
    _commit(repo)
    out = tmp_path / "draft"
    code, doc = _cli(release_core, monkeypatch, "init", "--root", str(repo), "--out", str(out))
    assert code == 0, doc
    assert sorted(doc["files"]) == sorted(
        ["archkeel.toml", NODE, f"app/custom/one/{NODE}", f"app/custom/two/{NODE}"]
    )
    _assert_draft_only(out, {"custom", "one", "two"})


def test_negative_controls_existing_files_unsupported_and_writer_rollback(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    # 1. Existing file refusal without overwriting anything.
    py_repo = _write(
        tmp_path / "existing",
        {
            "pyproject.toml": '[project]\nname = "shop"\nrequires-python = ">=3.11"\n',
            "src/shop/__init__.py": "",
            "src/shop/core/__init__.py": "",
            "src/shop/core/a.py": "x = 1\n",
            f"src/shop/core/{NODE}": '{"keep": true}\n',
        },
    )
    _commit(py_repo)
    code, doc = _cli(release_core, monkeypatch, "init", "--root", str(py_repo))
    assert code == 2 and doc["refusal"]["kind"] == "io_error"
    assert "already" in str(doc["refusal"]["message"])
    assert not (py_repo / "archkeel.toml").exists()
    assert not (py_repo / NODE).exists()
    assert (py_repo / f"src/shop/core/{NODE}").read_text(encoding="utf-8") == '{"keep": true}\n'

    # 2. Unsupported TypeScript and Dart layouts remain refused cleanly.
    ts_repo = _write(
        tmp_path / "ts",
        {
            "package.json": '{"name": "mono", "workspaces": ["packages/*"]}',
            "tsconfig.json": '{"compilerOptions": {}}',
            "packages/a/package.json": '{"name": "@m/a"}',
            "packages/a/index.ts": "export const a = 1;\n",
            "packages/b/package.json": '{"name": "@m/b"}',
            "packages/b/index.ts": "export const b = 2;\n",
        },
    )
    code, doc = _cli(release_core, monkeypatch, "init", "--root", str(ts_repo))
    # A scan measures the folders of these layouts, and it needs a commit.
    assert code == 2 and "Git work tree with a commit" in str(doc["refusal"]["message"])
    assert not (ts_repo / "archkeel.toml").exists()

    dart_repo = _write(
        tmp_path / "dart",
        {"pubspec.yaml": "name: dart_app\n", "lib/core/a.dart": "void a() {}\n"},
    )
    code, doc = _cli(release_core, monkeypatch, "init", "--root", str(dart_repo))
    assert code == 2 and "Git work tree with a commit" in str(doc["refusal"]["message"])
    assert not (dart_repo / "archkeel.toml").exists()

    # 3. With --area, a single-crate Rust layout is still refused cleanly.
    rust_single = _write(
        tmp_path / "rust_single",
        {
            "Cargo.toml": '[package]\nname = "solo"\nversion = "0.1.0"\n',
            "src/lib.rs": "pub fn x() {}\n",
        },
    )
    code, doc = _cli(release_core, monkeypatch, "init", "--area", ".", "--root", str(rust_single))
    assert code == 2 and "Cargo workspace" in str(doc["refusal"]["message"])

    # 4. Writer failure mid-sequence rolls back all created Python files cleanly.
    py_ok = _write(
        tmp_path / "rollback",
        {
            "pyproject.toml": '[project]\nname = "shop"\nrequires-python = ">=3.11"\n',
            "src/shop/__init__.py": "",
            "src/shop/a/__init__.py": "",
            "src/shop/a/x.py": "x = 1\n",
        },
    )
    out_rb = tmp_path / "out_rb"
    plan = skeleton(py_ok, None)
    monkeypatch.setattr(init_discovery, "locate_core", lambda: tmp_path / "fake-core")
    monkeypatch.setattr(
        draft_write,
        "run_edit",
        lambda *_args: core_contract.EditResult(
            core_contract.REFUSED, core_contract.Cause.INVALID, None, (), "writer refused"
        ),
    )
    with pytest.raises(CoreError, match="rolled back partial files"):
        create_contract(out_rb, plan)
    assert not out_rb.exists() or list(out_rb.rglob("*")) == []


def test_rust_workspace_non_regression(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    ws = _write(
        tmp_path / "ws",
        {
            "Cargo.toml": '[workspace]\nmembers = ["crates/a", "crates/b"]\n',
            "crates/a/Cargo.toml": '[package]\nname = "crate-a"\nversion = "0.1.0"\n',
            "crates/a/src/lib.rs": "pub fn a() {}\n",
            "crates/b/Cargo.toml": '[package]\nname = "crate-b"\nversion = "0.1.0"\n',
            "crates/b/src/lib.rs": "pub fn b() {}\n",
        },
    )
    _commit(ws)
    code, doc = _cli(release_core, monkeypatch, "init", "--root", str(ws))
    assert code == 0, doc
    assert sorted(doc["files"]) == sorted(
        ["archkeel.toml", NODE, f"crates/a/{NODE}", f"crates/b/{NODE}"]
    )
    _assert_draft_only(ws, {"ws", "crate-a", "crate-b"})


def test_python_escaping_where_and_malformed_manifests_refused(tmp_path: Path) -> None:
    escaped = _write(
        tmp_path / "escaped",
        {
            "pyproject.toml": '[tool.setuptools.packages.find]\nwhere = ["../outside"]\n',
            "pkg/__init__.py": "",
        },
    )
    with pytest.raises(NothingToDraft, match="leaves the project"):
        skeleton(escaped, None)
    broken = _write(tmp_path / "broken", {"pyproject.toml": "[project\nname = 'oops'\n"})
    with pytest.raises(NothingToDraft):
        skeleton(broken, None)
    # Malformed archkeel.toml must refuse explicitly rather than falling back to pyproject.toml.
    broken_toml = _write(
        tmp_path / "broken_toml",
        {
            "archkeel.toml": '[scan\nroots = ["src"]\n',
            "pyproject.toml": '[project]\nname = "shop"\nrequires-python = ">=3.11"\n',
            "src/shop/__init__.py": "",
            "src/shop/a/__init__.py": "",
        },
    )
    with pytest.raises(NothingToDraft):
        skeleton(broken_toml, None)


def test_python_pep508_dotted_project_name_slugifies_cleanly(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    repo = _write(
        tmp_path / "dotted",
        {
            "pyproject.toml": '[project]\nname = "my.package"\nrequires-python = ">=3.11"\n',
            "src/alpha/__init__.py": "",
            "src/alpha/a.py": "x = 1\n",
            "src/beta/__init__.py": "",
            "src/beta/b.py": "y = 2\n",
        },
    )
    _commit(repo)
    code, doc = _cli(release_core, monkeypatch, "init", "--root", str(repo))
    assert code == 0, doc
    _assert_draft_only(repo, {"my-package", "alpha", "beta"})


@pytest.mark.parametrize(
    ("required", "pinned"),
    [
        (">=3.10", True),
        (">=3.9,<4", True),
        (">=3.11", False),
        (">=3.9,<3.11", False),
        (">=3.10,!=3.11.0", False),
        ("==3.10.*", False),
    ],
)
def test_the_draft_pins_python_3_11_only_when_the_range_holds_it(
    tmp_path: Path, required: str, pinned: bool
) -> None:
    repo = _write(
        tmp_path / "pin",
        {
            "pyproject.toml": f'[project]\nname = "shop"\nrequires-python = "{required}"\n',
            "shop/__init__.py": "",
        },
    )
    config = skeleton(repo, None).config
    assert (
        f'# {required} allows 3.11; ArchKeel supports 3.11 to 3.14.\npython = "3.11"\n' in config
    ) is pinned
    assert ("python = " in config) is pinned


def test_a_draft_for_python_3_10_reaches_a_verdict(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    repo = _write(
        tmp_path / "old",
        {
            "pyproject.toml": '[project]\nname = "shop"\nrequires-python = ">=3.10"\n',
            "shop/__init__.py": "VALUE = 1\n",
        },
    )
    _commit(repo)
    code, doc = _cli(release_core, monkeypatch, "init", "--root", str(repo))
    assert code == 0, doc
    code, doc = _cli(release_core, monkeypatch, "validate", "--root", str(repo))
    assert doc["outcome"] == "verdict", doc
    assert doc["contract_state"] == "Contract: uncommitted draft, not authorized"
