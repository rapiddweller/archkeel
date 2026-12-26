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
from init_discovery_store import (
    CORE_MODULE,
    EVAL_MODULE,
    MODULES,
    PROVEN,
    _function,
    _import,
    _repo,
    _snapshot,
)
from test_explorer_identity import _store

from archkeel.cli.init_areas import NothingToDraft
from archkeel.cli.init_cargo import _rust_layout
from archkeel.cli.init_discovery import (
    NODE,
    SIDECAR,
    SnapshotRefused,
    derive,
    skeleton,
    write_sidecar,
)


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


@pytest.mark.parametrize("target", ['[lib]\npath = "top.rs"\n', ""])
def test_python_area_survives_an_unsupported_root_cargo_layout(tmp_path: Path, target: str) -> None:
    (tmp_path / "Cargo.toml").write_text(
        f'[package]\nname = "top"\nversion = "0.1.0"\n{target}[workspace]\nmembers = ["one"]\n'
    )
    (tmp_path / "one").mkdir()
    (tmp_path / "one/Cargo.toml").write_text('[package]\nname = "one"\nversion = "0.1.0"\n')
    if target:
        (tmp_path / "src").mkdir()
    (tmp_path / "pkg").mkdir()
    (tmp_path / "pkg/__init__.py").write_text("")
    (tmp_path / "pkg/a").mkdir()
    (tmp_path / "pkg/a/__init__.py").write_text("")
    reason = "outside src" if target else "no regular src folder"
    with pytest.raises(NothingToDraft, match=reason + ".*write the contract by hand"):
        _rust_layout(tmp_path, tmp_path)
    plan = skeleton(tmp_path, "pkg")
    assert 'language = "python"' in plan.config
    assert plan.components == [("pkg/a", "a")]
    with pytest.raises(NothingToDraft):
        skeleton(tmp_path, "one")


def test_unsupported_root_workspace_does_not_draft_a_member(tmp_path: Path) -> None:
    (tmp_path / "Cargo.toml").write_text(
        '[package]\nname = "top"\nversion = "0.1.0"\n'
        '[lib]\npath = "top.rs"\n[workspace]\nmembers = ["one"]\n'
    )
    (tmp_path / "src").mkdir()
    (tmp_path / "one/src").mkdir(parents=True)
    (tmp_path / "one/Cargo.toml").write_text('[package]\nname = "one"\nversion = "0.1.0"\n')
    (tmp_path / "one/src/lib.rs").write_text("pub fn one() {}\n")
    for args in ((), ("--area", "one")):
        code, text = run("init", "--root", str(tmp_path), *args)
        assert code == 2
        assert "outside src" in text["refusal"]["message"]
        assert not (tmp_path / ".archkeel.json").exists()
        assert not (tmp_path / "archkeel.toml").exists()


def test_single_workspace_member_keeps_its_refusal(tmp_path: Path) -> None:
    (tmp_path / "Cargo.toml").write_text('[workspace]\nmembers = ["one"]\n')
    (tmp_path / "one/src").mkdir(parents=True)
    (tmp_path / "one/Cargo.toml").write_text('[package]\nname = "one"\nversion = "0.1.0"\n')
    (tmp_path / "one/src/lib.rs").write_text("pub fn one() {}\n")
    with pytest.raises(NothingToDraft, match="fewer than two crates"):
        _rust_layout(tmp_path, tmp_path)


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
    from archkeel.explorer.draft import write as draft_write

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
    monkeypatch.setattr(draft_write, "run_edit", fake_run_edit)

    rollback = draft_write._rollback_created
    rollback_calls = 0

    def track_rollback(root: Path, created: list[str], existing: set[Path]) -> list[str]:
        nonlocal rollback_calls
        rollback_calls += 1
        return rollback(root, created, existing)

    monkeypatch.setattr(draft_write, "_rollback_created", track_rollback)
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
    head = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=repo, text=True).strip()
    assert sidecar["snapshot"]["revision"] == head
    assert "measured" in sidecar["snapshot"]
    assert {item["status"] for item in sidecar["proposed_grants"]} == {"proposed"}
    assert not list(out.rglob(NODE))


# --- the snapshot is refused by name -------------------------------------------------------------


def test_a_snapshot_that_does_not_match_the_tree_is_refused_by_name(tmp_path: Path) -> None:
    repo = _repo(tmp_path / "repo")
    path = _snapshot(repo, [], [])
    (repo / "native/core/src/lib.rs").write_text("// changed\n")
    with pytest.raises(
        SnapshotRefused, match="does not match the tree.*1 changed path.*native/core/src/lib.rs"
    ):
        derive(path, repo)


def test_a_module_without_a_digest_cannot_prove_freshness(tmp_path: Path) -> None:
    repo = _repo(tmp_path / "repo")
    path = _snapshot(repo, [], [])
    with sqlite3.connect(path) as db:
        db.execute("UPDATE source_file SET digest=NULL WHERE path='native/core/src/lib.rs'")
    (repo / "native/core/src/lib.rs").write_text("// changed\n")
    with pytest.raises(SnapshotRefused, match="native/core/src/lib.rs"):
        derive(path, repo)


def test_a_source_file_added_after_the_snapshot_is_refused_by_name(tmp_path: Path) -> None:
    repo = _repo(tmp_path / "repo")
    path = _snapshot(repo, [], [])
    (repo / "native/core/src/added.rs").write_text("pub fn late() {}\n")
    with pytest.raises(SnapshotRefused, match="1 changed path.*added.rs"):
        derive(path, repo)


def test_a_source_file_in_a_new_folder_after_the_snapshot_is_refused_by_name(
    tmp_path: Path,
) -> None:
    repo = _repo(tmp_path / "repo")
    path = _snapshot(repo, [], [])
    (repo / "native/newcrate/src").mkdir(parents=True)
    (repo / "native/newcrate/src/lib.rs").write_text("pub fn late() {}\n")
    with pytest.raises(SnapshotRefused, match="1 changed path.*newcrate"):
        derive(path, repo)


def test_the_sidecar_itself_is_no_addition_but_a_new_directory_is(tmp_path: Path) -> None:
    repo = _repo(tmp_path / "repo")
    path = _snapshot(repo, [], [])
    (repo / ".archkeel.draft.json").write_text("{}\n")
    assert derive(path, repo).components == ["core", "eval", "orphan"]
    (repo / "native/deeper/newer").mkdir(parents=True)
    (repo / "native/deeper/newer/lib.rs").write_text("pub fn late() {}\n")
    with pytest.raises(SnapshotRefused, match="1 changed path.*deeper/newer/lib.rs"):
        derive(path, repo)


@pytest.mark.parametrize(
    "added", ["native/core/notes.md", "docs/new.rs", "docs/.archkeel.draft.json"]
)
def test_init_refuses_new_repository_inputs_outside_the_scan(tmp_path: Path, added: str) -> None:
    repo = _repo(tmp_path / "repo")
    path = _snapshot(repo, [], [])
    (repo / added).parent.mkdir(exist_ok=True)
    (repo / added).write_text("new input")
    with pytest.raises(SnapshotRefused, match="1 changed path") as error:
        derive(path, repo)
    assert added in str(error.value)


def test_init_ignores_changes_to_ignored_files(tmp_path: Path) -> None:
    repo = _repo(tmp_path / "repo")
    (repo / ".gitignore").write_text("local.log\n")
    (repo / "local.log").write_text("before")
    path = _snapshot(repo, [], [])
    (repo / "local.log").write_text("after")
    assert derive(path, repo).components == ["core", "eval", "orphan"]


def test_init_counts_edits_additions_and_deletions_once(tmp_path: Path) -> None:
    repo = _repo(tmp_path / "repo")
    path = _snapshot(repo, [], [])
    (repo / "native/core/src/lib.rs").write_text("// edit\n")
    (repo / "native/eval/src/run.rs").unlink()
    (repo / "another.txt").write_text("new input")
    with pytest.raises(SnapshotRefused, match="3 changed paths.*another.txt"):
        derive(path, repo)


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
    tmp_path: Path, table: str, native_schema: str
) -> None:
    repo = _repo(tmp_path / "repo")
    path = tmp_path / "target.sqlite3"
    with sqlite3.connect(path) as db:
        _store(db, native_schema, root=repo, kind="target")
        if table == "declared_node":
            db.execute("ALTER TABLE declared_document RENAME TO declared_node")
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
