# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""`init` drafts a marker-6 contract in two steps: the skeleton, then the proposals of a snapshot.

The documents hold the intent skeleton only; every proposal is in the sidecar. Each guarantee has a
valid case and a negative control. The tests of the documents run without the Core."""

import contextlib
import io
import json
import sqlite3
import subprocess
from pathlib import Path
from typing import Any

import pytest
from core_support import release_core, run  # noqa: F401  (release_core is a session fixture)

from archkeel.cli import core_only, core_target
from archkeel.cli.init_areas import NothingToDraft
from archkeel.cli.init_discovery import (
    NODE,
    SIDECAR,
    SnapshotRefused,
    derive,
    skeleton,
    write_sidecar,
)
from archkeel.explorer_queries import populate
from archkeel.explorer_records import ContractRevision
from archkeel.explorer_store import SnapshotIdentity, publish_snapshot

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
        if path.startswith("native/") and path.split("/")[1] in crates:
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


# --- the command ---------------------------------------------------------------------------------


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
    result = core_target.read_contract(out.resolve(), release_core)
    assert result.contract_schema == "archkeel-contract-6"
    assert {item["id"] for item in result.components} >= {"archkeel-core", "archkeel-eval"}
    # The documents grant nothing: the Core reads no requires and no hold from the draft.
    assert result.requires == () and result.holds == ()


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
