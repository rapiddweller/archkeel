# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""`init` drafts a marker-6 contract in two steps: the skeleton, then the proposals of a snapshot.

The documents hold the intent skeleton only; every proposal is in the sidecar. Each guarantee has a
valid case and a negative control. The tests of the documents run without the Core."""

import json
import sqlite3
import subprocess
from pathlib import Path
from typing import Any

import pytest
from core_support import run

from archkeel.cli.init_areas import NothingToDraft
from archkeel.cli.init_discovery import (
    NODE,
    SIDECAR,
    SnapshotRefused,
    derive,
    skeleton,
    write_sidecar,
)
from archkeel.explorer.query.dispatch import populate
from archkeel.explorer.records.rows import ContractRevision
from archkeel.explorer.snapshot.store import SnapshotIdentity, publish_snapshot

CORE_MODULE = "native.archkeel_core.scan"
EVAL_MODULE = "native.archkeel_eval.run"
# module name -> (source file, owner as the Core attributes it: the display name of a component)
MODULES: dict[str, tuple[str, str | None]] = {
    CORE_MODULE: ("native/core/src/scan.rs", "core"),
    "native.archkeel_core": ("native/core/src/lib.rs", "core"),
    EVAL_MODULE: ("native/eval/src/run.rs", "eval"),
    "native.archkeel_eval": ("native/eval/src/lib.rs", "eval"),
    "native.archkeel_eval.other": ("native/eval/src/other.rs", "eval"),
    "other.package.mod": ("elsewhere/mod.rs", None),
}
PROVEN = f"{EVAL_MODULE}.decide_system"


def _function(name: str, module: str, **extra: Any) -> dict[str, Any]:
    return {
        "id": f"{module}.{name}",
        "module": module,
        "kind": "function",
        "qualified_name": f"{module}.{name}",
        "evidence_ids": [f"D-{name}"],
        "visibility_detail": {"basis": "declared", "kind": "public", "spelling": "pub"},
        "parameters": [],
        "signature_complete": True,
        "returns": "bool",
        "language": "rust",
    } | extra


def _import(
    symbol: str | None,
    *,
    resolution: str = "local",
    source: str = CORE_MODULE,
    target: str = "native.archkeel_eval",
    chain: list[str] | None = None,
    complete: bool = False,
) -> dict[str, Any]:
    """An import site as the collector publishes it: the door is the crate root."""
    return {
        "id": f"import-{source}-{symbol}-{resolution}-{target}",
        "source_module": source,
        "target_module": target,
        "symbol": symbol,
        "specifier": f"archkeel_eval::{symbol}",
        "reexport_chain": [f"{target}.{symbol}"] if chain is None else chain,
        "route_complete": complete,
        "resolution": resolution,
        "evidence_ids": ["C-1"],
    }


def _repo(root: Path, crates: tuple[str, ...] = ("core", "eval", "orphan")) -> Path:
    root.mkdir(parents=True)
    (root / "native").mkdir()
    members = ", ".join(f'"{name}"' for name in crates)
    (root / "native/Cargo.toml").write_text(f"[workspace]\nmembers = [{members}]\n")
    for name in crates:
        (root / "native" / name / "src").mkdir(parents=True)
        (root / "native" / name / "Cargo.toml").write_text(
            f'[package]\nname = "archkeel-{name}"\nversion = "0.0.0"\nedition = "2021"\n'
        )
    for path, _ in MODULES.values():
        if not path.startswith("native/") or path.split("/")[1] in crates:
            (root / path).parent.mkdir(exist_ok=True)
            (root / path).write_text(f"// {path}\n")
    subprocess.run(["git", "init", "-q"], cwd=root, check=True)
    return root


def _snapshot(
    repo: Path,
    symbols: list[dict[str, Any]],
    imports: list[dict[str, Any]],
    components: tuple[str, ...] = ("core", "eval", "orphan"),
) -> Path:
    """A verification snapshot as the Core publishes it: each module has its owner."""
    topology = {
        "version": 1,
        "components": [{"id": name, "name": name, "parent": None} for name in components],
        "modules": [
            {"name": name, "component": owner, "path": path}
            for name, (path, owner) in MODULES.items()
            if owner is not None
        ],
        "edges": [],
        "locations": {"C-1": {"path": "native/core/src/lib.rs", "line": 7}},
        "explorer": [
            {
                "language": "rust",
                "files": [
                    {"id": f"F{index}", "module": name, "path": path, "evidence_id": "C-1"}
                    for index, (name, (path, _)) in enumerate(MODULES.items())
                ],
                "symbols": symbols,
                "imports": imports,
            }
        ],
    }
    path = repo.parent / "snapshot.sqlite3"
    publish_snapshot(
        path,
        SnapshotIdentity("revision", "contract", "source"),
        lambda db: populate(db, topology, repo),
        "UNKNOWN",
    )
    return path


def _derived(tmp_path: Path, symbols: list[dict[str, Any]], imports: list[dict[str, Any]]) -> Any:
    repo = _repo(tmp_path / "repo")
    return derive(_snapshot(repo, symbols, imports), repo)


def _causes(derived: Any, cause: str) -> list[Any]:
    return [gap for gap in derived.gaps if gap.cause == cause]


# --- the skeleton: step 1 ------------------------------------------------------------------------


def test_the_skeleton_names_the_root_and_one_component_for_each_crate(tmp_path: Path) -> None:
    plan = skeleton(_repo(tmp_path / "repo"), None)
    assert plan.components == [(f"native/{n}", f"archkeel-{n}") for n in ("core", "eval", "orphan")]
    assert plan.root_id == "native"
    # The root holds no `scan` block: the scan roots are the part of `archkeel.toml` alone.
    assert 'roots = ["native"]' in plan.config
    # The key `contract` is removed in 5.0: the tree is found from the root, so init writes none.
    assert "contract" not in plan.config


def test_two_folders_with_one_name_in_different_parents_get_ids_from_their_paths(
    tmp_path: Path,
) -> None:
    repo = tmp_path / "repo"
    for folder in ("a/core", "b/core", "b/util"):
        (repo / folder).mkdir(parents=True)
        (repo / folder / "__init__.py").write_text("")
    (repo / "pyproject.toml").write_text(
        '[project]\nname = "x"\nversion = "0"\n'
        '[tool.setuptools.packages.find]\nwhere = ["a", "b"]\n'
    )
    for step in (["init", "-q"], ["add", "-A"], ["commit", "-qm", "x"]):
        subprocess.run(
            ["git", "-c", "user.email=t@e.invalid", "-c", "user.name=t", *step],
            cwd=repo,
            check=True,
        )
    plan = skeleton(repo, None)
    # A folder with a free name keeps its short id: the ids stay stable.
    assert plan.components == [("a/core", "a-core"), ("b/core", "b-core"), ("b/util", "util")]


def test_a_named_area_that_does_not_exist_is_refused(tmp_path: Path) -> None:
    with pytest.raises(NothingToDraft, match="name one with --area"):
        skeleton(_repo(tmp_path / "repo"), "nowhere")


def test_the_skeleton_never_replaces_a_document(tmp_path: Path) -> None:
    repo, out = _repo(tmp_path / "repo"), tmp_path / "draft"
    out.mkdir()
    (out / NODE).write_text("the contract of the user\n")
    code, _ = run("init", "--root", str(repo), "--out", str(out))
    assert code == 2
    assert [path.name for path in out.rglob("*") if path.is_file()] == [NODE]
    assert (out / NODE).read_text() == "the contract of the user\n"


def test_init_preflights_child_nodes_before_writing_any_file(tmp_path: Path) -> None:
    """DX-01: if a child .archkeel.json exists, init writes zero files (no stranded root/config)."""
    repo, out = _repo(tmp_path / "repo"), tmp_path / "draft"
    existing = out / "native" / "eval" / NODE
    existing.parent.mkdir(parents=True)
    existing.write_text("existing child contract\n", encoding="utf-8")
    code, _ = run("init", "--root", str(repo), "--out", str(out))
    assert code == 2
    assert [path.relative_to(out).as_posix() for path in out.rglob("*") if path.is_file()] == [
        f"native/eval/{NODE}"
    ]
    assert existing.read_text(encoding="utf-8") == "existing child contract\n"


def test_init_rolls_back_all_created_files_on_mid_sequence_writer_failure(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """DX-01: if a mid-sequence add_component fails, all earlier files are removed cleanly."""
    from archkeel.cli import init_discovery
    from archkeel.exchange import core_contract
    from archkeel.exchange.core_json import CoreError

    repo, out = _repo(tmp_path / "repo"), tmp_path / "draft"
    out.mkdir()
    plan = skeleton(repo, None)
    calls = 0

    def fake_run_edit(
        root: Path, binary: Path, revision: str, edit: dict[str, object]
    ) -> core_contract.EditResult:
        nonlocal calls
        calls += 1
        if edit["op"] == "init_contract":
            (root / NODE).write_text('{"schema":"archkeel-contract-6"}\n', encoding="utf-8")
            return core_contract.EditResult(core_contract.APPLIED, None, "rev-1", (NODE,), None)
        if calls == 2:
            rel = f"{edit['directory']}/{NODE}"
            target = root / rel
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_text('{"schema":"archkeel-contract-6"}\n', encoding="utf-8")
            return core_contract.EditResult(core_contract.APPLIED, None, "rev-2", (rel,), None)
        return core_contract.EditResult(
            core_contract.REFUSED, core_contract.Cause.INVALID, None, (), "simulated failure"
        )

    monkeypatch.setattr(init_discovery, "locate_core", lambda: tmp_path / "fake-core")
    monkeypatch.setattr(init_discovery, "run_edit", fake_run_edit)

    rollback = init_discovery._rollback_created
    rollback_calls = 0

    def track_rollback(root: Path, created: list[str], existing: set[Path]) -> list[str]:
        nonlocal rollback_calls
        rollback_calls += 1
        return rollback(root, created, existing)

    monkeypatch.setattr(init_discovery, "_rollback_created", track_rollback)
    with pytest.raises(CoreError, match="rolled back partial files"):
        init_discovery.create_contract(out, plan)
    assert rollback_calls == 1
    assert list(out.rglob("*")) == []


# --- the proposals: step 2 -----------------------------------------------------------------------


def test_an_import_across_the_boundary_is_a_proposal_only(tmp_path: Path) -> None:
    imports = [_import("decide_system", chain=[PROVEN], complete=True)]
    derived = _derived(tmp_path, [_function("decide_system", EVAL_MODULE)], imports)
    assert [(e.consumer, e.provider, e.evidence) for e in derived.edges] == [
        ("core", "eval", ("native/core/src/lib.rs:7",))
    ]
    assert [(o.provider, o.binding, o.consumers) for o in derived.operations] == [
        ("eval", f"{EVAL_MODULE}:decide_system", ("core",))
    ]


def test_a_name_match_without_a_complete_route_is_a_gap(tmp_path: Path) -> None:
    derived = _derived(
        tmp_path, [_function("decide_system", EVAL_MODULE)], [_import("decide_system")]
    )
    assert derived.operations == []
    assert [(g.component, g.subject) for g in _causes(derived, "route_not_proven")] == [
        ("core", "eval:decide_system")
    ]
    assert len(derived.edges) == 1


@pytest.mark.parametrize(
    "case", ["private", "class", "other_component", "unknown_last_hop", "incomplete"]
)
def test_a_complete_route_that_does_not_end_in_a_public_function_is_a_gap(
    tmp_path: Path, case: str
) -> None:
    function = _function("decide_system", EVAL_MODULE)
    chain = [PROVEN]
    if case == "private":
        function["visibility_detail"] = {"basis": "declared", "kind": "private", "spelling": None}
    if case == "class":
        function["kind"] = "class"
    if case == "other_component":
        chain = ["native.archkeel_core.scan.decide_system"]
    if case == "unknown_last_hop":
        chain = [f"{EVAL_MODULE}.missing"]
    symbols = [function, _function("decide_system", CORE_MODULE)]
    complete = case != "incomplete"
    derived = _derived(
        tmp_path, symbols, [_import("decide_system", chain=chain, complete=complete)]
    )
    assert derived.operations == []
    assert _causes(derived, "route_not_proven")


def test_no_import_inside_or_outside_the_workspace_proposes_a_grant(tmp_path: Path) -> None:
    imports = [
        _import("helper", target="native.archkeel_core"),
        _import("serde", resolution="external", target="serde"),
        _import("fmt", resolution="builtin", target="std"),
    ]
    derived = _derived(tmp_path, [_function("helper", CORE_MODULE)], imports)
    assert derived.edges == [] and derived.operations == []
    assert not _causes(derived, "unresolved_import")


def test_a_module_import_is_a_grant_without_an_operation(tmp_path: Path) -> None:
    derived = _derived(tmp_path, [], [_import(None)])
    assert len(derived.edges) == 1 and derived.operations == []


def test_an_unresolved_import_is_no_grant_and_a_named_gap(tmp_path: Path) -> None:
    derived = _derived(tmp_path, [], [_import("x", resolution="unknown")])
    assert derived.edges == []
    assert [g.component for g in _causes(derived, "unresolved_import")] == ["core"]


def test_a_resolved_import_with_no_owner_is_a_named_gap_not_a_drop(tmp_path: Path) -> None:
    outside = _import("x", target="other.package.mod")
    from_nowhere = _import("y", source="other.package.mod")
    derived = _derived(tmp_path, [], [outside, from_nowhere])
    assert derived.edges == []
    subjects = {(g.component, g.cause, g.subject) for g in derived.gaps}
    assert ("core", "unowned_module", "other.package.mod") in subjects
    assert ("(no owner)", "unowned_module", "other.package.mod") in subjects


def test_a_component_without_source_evidence_is_a_gap(tmp_path: Path) -> None:
    derived = _derived(tmp_path, [], [])
    assert [(g.component, g.cause) for g in derived.gaps] == [("orphan", "no_source_evidence")]


def test_gaps_are_grouped_for_each_component_and_not_repeated(tmp_path: Path) -> None:
    imports = [
        _import("a", source=CORE_MODULE),
        _import("a", source="native.archkeel_core"),
        _import("b", source=CORE_MODULE),
    ]
    derived = _derived(tmp_path, [], imports)
    assert derived.gap_counts()["core"] == {"route_not_proven": 2}
    assert len(derived.gaps) == len(set(derived.gaps))


def test_the_owner_comes_from_the_core_rows_not_from_a_rule_of_init(tmp_path: Path) -> None:
    repo = _repo(tmp_path / "repo")
    # The Core attributes the eval crate root to `core`: init follows the rows, not the folder.
    MODULES["native.archkeel_eval"] = ("native/eval/src/lib.rs", "core")
    try:
        derived = derive(_snapshot(repo, [], [_import("a")]), repo)
    finally:
        MODULES["native.archkeel_eval"] = ("native/eval/src/lib.rs", "eval")
    assert derived.edges == []


def test_the_sidecar_is_a_proposal_with_the_identity_of_the_snapshot(tmp_path: Path) -> None:
    repo = _repo(tmp_path / "repo")
    path = _snapshot(repo, [], [_import("a")])
    out = tmp_path / "draft"
    write_sidecar(out, derive(path, repo))
    sidecar = json.loads((out / SIDECAR).read_text())
    assert sidecar["snapshot"]["id"] == path.stem
    assert sidecar["snapshot"]["revision"] == "revision"
    assert "measured" in sidecar["snapshot"]
    assert {item["status"] for item in sidecar["proposed_grants"]} == {"proposed"}
    assert not list(out.rglob(NODE))


# --- the snapshot is refused by name -------------------------------------------------------------


def test_a_snapshot_that_does_not_match_the_tree_is_refused_by_name(tmp_path: Path) -> None:
    repo = _repo(tmp_path / "repo")
    path = _snapshot(repo, [], [])
    (repo / "native/core/src/lib.rs").write_text("// changed\n")
    with pytest.raises(SnapshotRefused, match="does not match the tree.*differ"):
        derive(path, repo)


def test_a_module_without_a_digest_cannot_prove_freshness(tmp_path: Path) -> None:
    repo = _repo(tmp_path / "repo")
    path = _snapshot(repo, [], [])
    with sqlite3.connect(path) as db:
        db.execute("UPDATE location SET digest=NULL WHERE path='native/core/src/lib.rs'")
    (repo / "native/core/src/lib.rs").write_text("// changed\n")
    with pytest.raises(SnapshotRefused, match="native/core/src/lib.rs"):
        derive(path, repo)


def test_a_source_file_added_after_the_snapshot_is_refused_by_name(tmp_path: Path) -> None:
    repo = _repo(tmp_path / "repo")
    path = _snapshot(repo, [], [])
    (repo / "native/core/src/added.rs").write_text("pub fn late() {}\n")
    with pytest.raises(SnapshotRefused, match="source files are not in it.*added.rs"):
        derive(path, repo)


def test_a_source_file_in_a_new_folder_after_the_snapshot_is_refused_by_name(
    tmp_path: Path,
) -> None:
    repo = _repo(tmp_path / "repo")
    path = _snapshot(repo, [], [])
    (repo / "native/newcrate/src").mkdir(parents=True)
    (repo / "native/newcrate/src/lib.rs").write_text("pub fn late() {}\n")
    with pytest.raises(SnapshotRefused, match="source files are not in it.*newcrate"):
        derive(path, repo)


def test_the_sidecar_itself_is_no_addition_but_a_new_directory_is(tmp_path: Path) -> None:
    repo = _repo(tmp_path / "repo")
    path = _snapshot(repo, [], [])
    (repo / ".archkeel.draft.json").write_text("{}\n")
    assert derive(path, repo).components == ["core", "eval", "orphan"]
    (repo / "native/deeper/newer").mkdir(parents=True)
    (repo / "native/deeper/newer/lib.rs").write_text("pub fn late() {}\n")
    with pytest.raises(SnapshotRefused, match="source files are not in it.*deeper/newer/lib.rs"):
        derive(path, repo)


def test_a_new_file_of_another_language_or_outside_the_scan_is_no_addition(tmp_path: Path) -> None:
    repo = _repo(tmp_path / "repo")
    path = _snapshot(repo, [], [])
    (repo / "native/core/notes.md").write_text("notes\n")
    (repo / "docs").mkdir()
    (repo / "docs/new.rs").write_text("// outside the scanned folder\n")
    assert derive(path, repo).components == ["core", "eval", "orphan"]


def test_an_unreadable_or_incomplete_snapshot_is_refused_by_name(tmp_path: Path) -> None:
    repo = _repo(tmp_path / "repo")
    empty = tmp_path / "empty.sqlite3"
    sqlite3.connect(empty).close()
    with pytest.raises(SnapshotRefused):
        derive(empty, repo)
    with pytest.raises(SnapshotRefused):
        derive(tmp_path / "missing.sqlite3", repo)


@pytest.mark.parametrize("table", ["declared_document", "declared_node"])
def test_a_target_snapshot_is_refused_by_its_artifact_kind_whatever_its_documents_table(
    tmp_path: Path, table: str
) -> None:
    repo = _repo(tmp_path / "repo")
    path = tmp_path / "target.sqlite3"
    topology = {"version": 1, "components": [], "modules": [], "edges": []}

    def build(db: sqlite3.Connection) -> None:
        populate(db, topology, repo, contract_revision=ContractRevision("d", {}))
        db.execute(f"CREATE TABLE {table}(path TEXT PRIMARY KEY,body TEXT NOT NULL)")

    publish_snapshot(path, SnapshotIdentity("r", "c", "s"), build, "UNKNOWN")
    with pytest.raises(SnapshotRefused, match="target snapshot"):
        derive(path, repo)


def test_a_snapshot_of_another_repository_is_refused_by_name(tmp_path: Path) -> None:
    repo = _repo(tmp_path / "repo")
    other = _repo(tmp_path / "other")
    with pytest.raises(SnapshotRefused, match="another repository"):
        derive(_snapshot(repo, [], []), other)


def test_a_discovery_snapshot_has_no_owner_and_is_refused_by_name(tmp_path: Path) -> None:
    repo = _repo(tmp_path / "repo")
    with pytest.raises(SnapshotRefused, match="no Core-attributed owner"):
        derive(_snapshot(repo, [], [], components=()), repo)
