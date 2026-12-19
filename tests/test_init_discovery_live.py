# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""End-to-end CLI and live-core tests for `archkeel init` drafts and sidecars."""

from __future__ import annotations

import contextlib
import io
import json
import subprocess
from pathlib import Path
from typing import Any

import pytest
from core_support import release_core, run  # noqa: F401  (release_core is a session fixture)
from init_discovery_store import EVAL_MODULE, MODULES, _function, _import, _repo, _snapshot

from archkeel.cli import core_only
from archkeel.cli.init_discovery import NODE, SIDECAR
from archkeel.exchange.native_scan import SCAN_PROTOCOL
from archkeel.explorer.publish.current_store import publish_rust_store
from archkeel.explorer.snapshot.store import open_snapshot


def test_the_two_steps_write_the_skeleton_and_then_the_sidecar(tmp_path: Path) -> None:
    repo, out = _repo(tmp_path / "repo"), tmp_path / "draft"
    code, document = run("init", "--root", str(repo), "--out", str(out))
    assert code == 0
    assert sorted(document["files"]) == sorted(
        ["archkeel.toml", NODE, *(f"native/{n}/{NODE}" for n in ("core", "eval", "orphan"))]
    )
    snapshot = _snapshot(
        repo, [_function("decide_system", EVAL_MODULE)], [_import("decide_system")]
    )
    arguments = ("--root", str(repo), "--from-snapshot", str(snapshot), "--out", str(out))
    code, document = run("init", *arguments)
    assert code == 0 and document["files"] == [SIDECAR]
    assert document["proposed_grants"] == 1 and document["gaps"]["orphan"]
    # The negative control: a second run finds the sidecar and replaces nothing.
    before = {p.name: p.read_text() for p in out.rglob("*") if p.is_file()}
    assert run("init", *arguments)[0] == 2
    assert before == {p.name: p.read_text() for p in out.rglob("*") if p.is_file()}


def test_the_marker_6_reader_accepts_the_skeleton(tmp_path: Path, release_core: Path) -> None:  # noqa: F811
    repo, out = _repo(tmp_path / "repo"), tmp_path / "draft"
    assert run("init", "--root", str(repo), "--out", str(out))[0] == 0
    snap, _, _ = publish_rust_store(
        out.resolve(),
        release_core,
        {
            "protocol": SCAN_PROTOCOL,
            "mode": "contract_v2",
            "root": str(out.resolve()),
            "config": "archkeel.toml",
        },
        cache=tmp_path / "cache",
    )
    with open_snapshot(snap) as db:
        comp_ids = {
            str(r[0]).removeprefix("component:")
            for r in db.execute("SELECT id FROM element WHERE kind='component'")
        }
        req_count = db.execute("SELECT count(*) FROM relation WHERE kind='requires'").fetchone()[0]
        hold_count = db.execute("SELECT count(*) FROM declared_hold").fetchone()[0]
    assert comp_ids >= {"archkeel-core", "archkeel-eval"}
    # The documents grant nothing: the Core reads no requires and no hold from the draft.
    assert req_count == 0 and hold_count == 0


# --- the draft as the contract of a real run -----------------------------------------------------


def _live_repo(tmp_path: Path) -> Path:
    """A real two-crate Rust workspace where `core` imports `eval`."""
    repo = _repo(tmp_path / "repo", crates=("core", "eval"))
    for path, _ in MODULES.values():
        if path.startswith("native/") and not path.endswith("lib.rs"):
            (repo / path).unlink(missing_ok=True)
    manifest = repo / "native/core/Cargo.toml"
    manifest.write_text(
        manifest.read_text() + '\n[dependencies]\narchkeel-eval = { path = "../eval" }\n'
    )
    (repo / "native/eval/src/lib.rs").write_text("pub fn decide_system() -> bool { true }\n")
    (repo / "native/core/src/lib.rs").write_text(
        "use archkeel_eval::decide_system;\npub fn run() -> bool { decide_system() }\n"
    )
    subprocess.run(["cargo", "generate-lockfile", "--offline"], cwd=repo / "native", check=True)
    (repo / "docs").mkdir()
    (repo / "docs/why.md").write_text("A grant is a human decision.\n")
    return repo


def _commit(repo: Path) -> None:
    for command in (
        ["add", "."],
        ["-c", "user.name=t", "-c", "user.email=t@e.x", "commit", "-qm", "d"],
    ):
        subprocess.run(["git", *command], cwd=repo, check=True)


def _verdict(repo: Path, binary: Path, monkeypatch: pytest.MonkeyPatch) -> dict[str, Any]:
    monkeypatch.setattr(core_only, "locate_core", lambda: binary)
    output = io.StringIO()
    with contextlib.redirect_stdout(output):
        core_only.run(["validate", "--root", str(repo), "--json"])
    frame = json.loads(output.getvalue())
    assert isinstance(frame, dict)
    return frame


def _without_git(value: object) -> object:
    """The frame minus the Git state of the test commit and the wall-clock time."""
    if isinstance(value, dict):
        return {
            k: _without_git(v)
            for k, v in value.items()
            if k not in {"dirty", "git_head", "milliseconds"}
        }
    if isinstance(value, list):
        return [_without_git(item) for item in value]
    return value


def test_the_draft_as_the_contract_authorizes_no_import(
    tmp_path: Path,
    release_core: Path,  # noqa: F811
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    monkeypatch.setenv("ARCHKEEL_ALLOW_BUILD", "1")
    repo = _live_repo(tmp_path)
    assert run("init", "--root", str(repo), "--out", str(repo))[0] == 0
    # The person decides one rule: an import across components needs a written grant.
    root = json.loads((repo / NODE).read_text())
    root["rules"] = [
        {
            "id": "REQ",
            "kind": "complete_requires",
            "rationale": "A dependency needs a written grant.",
            "provenance": ["docs/why.md"],
            "decided_by": "architect",
        }
    ]
    (repo / NODE).write_text(json.dumps(root))
    _commit(repo)
    without = _verdict(repo, release_core, monkeypatch)
    # No grant is active: the import of core into eval is a violation of the rule.
    assert without["status"] == "FAIL", without
    assert without["frame"]["violations"] == {"REQ": 1}
    # The same folder with a sidecar that proposes the grant gives the same verdict.
    sidecar = {
        "schema": "archkeel-draft-1",
        "proposed_grants": [{"consumer": "core", "provider": "eval"}],
    }
    (repo / SIDECAR).write_text(json.dumps(sidecar))
    with_sidecar = _verdict(repo, release_core, monkeypatch)
    assert _without_git(with_sidecar) == _without_git(without)


# --- the draft never reads its own outputs --------------------------------------------------------


def _scan_files(root: Path, binary: Path, monkeypatch: pytest.MonkeyPatch) -> tuple[str, int]:
    """The status of the run and the number of files that the scan read."""
    monkeypatch.setattr(core_only, "locate_core", lambda: binary)
    monkeypatch.setenv("ARCHKEEL_ALLOW_BUILD", "1")
    output = io.StringIO()
    with contextlib.redirect_stdout(output):
        core_only.run(["validate", "--root", str(root), "--json"])
    result = json.loads(output.getvalue())
    return result["status"], result["frame"]["self_test"]["reply"]["files"]


def test_the_outputs_of_init_are_never_scanned(
    tmp_path: Path,
    release_core: Path,  # noqa: F811
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """Integrity: a draft that scanned `archkeel.toml` or the sidecar would change its own evidence.
    The scan reads the sources of the layout only: the outputs inside a scanned root change neither
    the files that it reads nor the verdict. (A `.archkeel.json` is a node of the contract: read as
    contract, never as source; a copy of the root would be a duplicate id.)"""
    from archkeel.cli import init_discovery
    from tests.test_cli_auto_init import cargo_workspace

    monkeypatch.setattr(init_discovery, "locate_core", lambda: release_core)
    root = cargo_workspace(tmp_path / "ws")
    assert core_only.run(["init", "--root", str(root), "--json"]) == 0
    _commit(root)
    status, files = _scan_files(root, release_core, monkeypatch)
    assert files > 0
    # A second init finds the files and replaces none.
    assert core_only.run(["init", "--root", str(root), "--json"]) == 2
    # Plant: the other outputs of init inside a scanned root, as a copy of the real one.
    source_dir = root / "crates/core-a/src"
    (source_dir / "archkeel.toml").write_text((root / "archkeel.toml").read_text())
    sidecar = '{"schema": "archkeel-draft-1", "proposed_grants": []}'
    (source_dir / SIDECAR).write_text(sidecar)
    _commit(root)
    assert _scan_files(root, release_core, monkeypatch) == (status, files)
    # Mutation: a source module in the same folder IS read, so the count above is sensitive.
    (source_dir / "extra.rs").write_text("pub fn extra() {}\n")
    lib = source_dir / "lib.rs"
    lib.write_text("mod extra;\n" + lib.read_text())
    _commit(root)
    assert _scan_files(root, release_core, monkeypatch)[1] == files + 1
