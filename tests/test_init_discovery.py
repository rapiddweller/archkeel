# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""`init --from-snapshot` derives a draft contract from the facts of a Discovery snapshot.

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
from archkeel.cli.core_json import CoreError
from archkeel.cli.core_schema import check_node6
from archkeel.cli.init_areas import NothingToDraft
from archkeel.cli.init_discovery import (
    NODE,
    SIDECAR,
    SnapshotRefused,
    _layout_of,
    derive,
    write_draft,
)
from archkeel.explorer_queries import populate
from archkeel.explorer_store import SnapshotIdentity, publish_snapshot

ROOT = Path(__file__).parents[1]
CORE_MODULE = "native.archkeel_core.scan"
EVAL_MODULE = "native.archkeel_eval.run"
MODULES = {
    CORE_MODULE: "native/core/src/scan.rs",
    "native.archkeel_core": "native/core/src/lib.rs",
    EVAL_MODULE: "native/eval/src/run.rs",
    "native.archkeel_eval": "native/eval/src/lib.rs",
    "native.archkeel_eval.other": "native/eval/src/other.rs",
    "other.package.mod": "elsewhere/mod.rs",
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
    for path in MODULES.values():
        if path.startswith("native/") and path.split("/")[1] in crates:
            (root / path).write_text(f"// {path}\n")
    (root / "native/core/src/lib.rs").write_text("pub fn f() {}\n")
    return root


def _snapshot(repo: Path, symbols: list[dict[str, Any]], imports: list[dict[str, Any]]) -> Path:
    topology = {
        "version": 1,
        "components": [],
        "modules": [],
        "edges": [],
        "locations": {key: {"path": "native/core/src/lib.rs", "line": 7} for key in ("C-1",)},
        "explorer": [
            {
                "language": "rust",
                "files": [
                    {"id": f"F{index}", "module": name, "path": path, "evidence_id": "C-1"}
                    for index, (name, path) in enumerate(MODULES.items())
                ],
                "symbols": symbols,
                "imports": imports,
            }
        ],
    }
    path = repo.parent / "discovery.sqlite3"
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


def test_the_documents_are_the_intent_skeleton_and_hold_no_grant(tmp_path: Path) -> None:
    imports = [_import("decide_system", chain=[PROVEN], complete=True)]
    derived = _derived(tmp_path, [_function("decide_system", EVAL_MODULE)], imports)
    assert set(derived.nodes) == {NODE, *(f"native/{n}/{NODE}" for n in ("core", "eval", "orphan"))}
    for path, node in derived.nodes.items():
        assert set(node) <= {"schema", "id", "responsibilities", "scan"}, path
        assert node["responsibilities"] == ["TODO"]
        check_node6(node, root=path == NODE)
    assert derived.nodes["native/eval/" + NODE]["id"] == "archkeel-eval"


def test_an_import_across_the_boundary_is_a_proposal_in_the_sidecar_only(tmp_path: Path) -> None:
    imports = [_import("decide_system", chain=[PROVEN], complete=True)]
    derived = _derived(tmp_path, [_function("decide_system", EVAL_MODULE)], imports)
    assert [(e.consumer, e.provider, e.evidence) for e in derived.edges] == [
        ("archkeel-core", "archkeel-eval", ("native/core/src/lib.rs:7",))
    ]
    assert [(o.provider, o.binding, o.consumers) for o in derived.operations] == [
        ("archkeel-eval", f"{EVAL_MODULE}:decide_system", ("archkeel-core",))
    ]


def test_a_name_match_without_a_complete_route_is_a_gap(tmp_path: Path) -> None:
    imports = [_import("decide_system")]
    derived = _derived(tmp_path, [_function("decide_system", EVAL_MODULE)], imports)
    assert derived.operations == []
    assert [(g.component, g.subject) for g in _causes(derived, "route_not_proven")] == [
        ("archkeel-core", "archkeel-eval:decide_system")
    ]
    assert len(derived.edges) == 1


@pytest.mark.parametrize(
    "case",
    ["private", "class", "other_component", "unknown_last_hop"],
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
    derived = _derived(tmp_path, symbols, [_import("decide_system", chain=chain, complete=True)])
    assert derived.operations == []
    assert _causes(derived, "route_not_proven")


def test_no_import_inside_or_outside_the_workspace_proposes_a_grant(tmp_path: Path) -> None:
    imports = [
        _import("helper", target="native.archkeel_core"),
        _import("serde", resolution="external", target="serde"),
        _import("fmt", resolution="builtin", target="std"),
    ]
    derived = _derived(tmp_path, [_function("helper", CORE_MODULE)], imports)
    assert derived.edges == [] and derived.operations == [] and derived.gaps != []
    assert not _causes(derived, "unresolved_import")


def test_a_module_import_is_a_grant_without_an_operation(tmp_path: Path) -> None:
    derived = _derived(tmp_path, [], [_import(None)])
    assert len(derived.edges) == 1 and derived.operations == []


def test_an_unresolved_import_is_no_grant_and_a_named_gap(tmp_path: Path) -> None:
    derived = _derived(tmp_path, [], [_import("x", resolution="unknown")])
    assert derived.edges == []
    assert [g.component for g in _causes(derived, "unresolved_import")] == ["archkeel-core"]


def test_a_resolved_import_with_no_owner_is_a_named_gap_not_a_drop(tmp_path: Path) -> None:
    outside = _import("x", target="other.package.mod")
    from_nowhere = _import("y", source="other.package.mod")
    derived = _derived(tmp_path, [], [outside, from_nowhere])
    assert derived.edges == []
    subjects = {(g.component, g.cause, g.subject) for g in derived.gaps}
    assert ("archkeel-core", "unowned_module", "other.package.mod") in subjects
    assert ("(no owner)", "unowned_module", "other.package.mod") in subjects


def test_a_component_without_source_evidence_is_a_gap(tmp_path: Path) -> None:
    derived = _derived(tmp_path, [], [])
    assert [(g.component, g.cause) for g in derived.gaps] == [
        ("archkeel-orphan", "no_source_evidence")
    ]


def test_gaps_are_grouped_for_each_component_and_not_repeated(tmp_path: Path) -> None:
    imports = [
        _import("a", source=CORE_MODULE),
        _import("a", source="native.archkeel_core"),
        _import("b", source=CORE_MODULE),
    ]
    derived = _derived(tmp_path, [], imports)
    assert derived.gap_counts()["archkeel-core"] == {"route_not_proven": 2}
    assert len(derived.gaps) == len(set(derived.gaps))


def test_the_sidecar_is_a_proposal_with_the_identity_of_the_snapshot(tmp_path: Path) -> None:
    repo = _repo(tmp_path / "repo")
    path = _snapshot(repo, [], [_import("a")])
    out = tmp_path / "draft"
    derived = derive(path, repo)
    write_draft(out, derived)
    sidecar = json.loads((out / SIDECAR).read_text())
    assert sidecar["snapshot"]["id"] == path.stem
    assert sidecar["snapshot"]["revision"] == "revision"
    assert "measured" in sidecar["snapshot"]
    assert {item["status"] for item in sidecar["proposed_grants"]} == {"proposed"}
    assert "requires" not in json.dumps([json.loads(p.read_text()) for p in out.rglob(NODE)])


def test_the_draft_validates_against_the_frozen_schema_without_the_core(tmp_path: Path) -> None:
    repo = _repo(tmp_path / "repo")
    out = tmp_path / "draft"
    write_draft(out, derive(_snapshot(repo, [], [_import("a")]), repo))
    for file in out.rglob(NODE):
        check_node6(json.loads(file.read_text()), root=file.parent == out)


def test_init_refuses_to_write_an_invalid_draft(tmp_path: Path) -> None:
    repo = _repo(tmp_path / "repo")
    derived = derive(_snapshot(repo, [], []), repo)
    derived.nodes["native/core/" + NODE]["requires"] = [{"component": "x", "rationale": "y"}]
    out = tmp_path / "draft"
    with pytest.raises(CoreError, match="marker-6 schema"):
        write_draft(out, derived)
    assert not out.exists()


def test_the_schema_of_the_wheel_is_the_frozen_schema_of_the_reader() -> None:
    frozen = ROOT / "native/contract/src/node6_frozen.schema.json"
    assert (ROOT / "schema/archkeel-contract-6.schema.json").read_bytes() == frozen.read_bytes()


def test_a_snapshot_that_does_not_match_the_tree_is_refused_by_name(tmp_path: Path) -> None:
    repo = _repo(tmp_path / "repo")
    path = _snapshot(repo, [], [])
    (repo / "native/eval/src/run.rs").write_text("// changed\n")
    with pytest.raises(SnapshotRefused, match="does not match the tree"):
        derive(path, repo)


def test_an_unreadable_or_incomplete_snapshot_is_refused_by_name(tmp_path: Path) -> None:
    repo = _repo(tmp_path / "repo")
    empty = tmp_path / "empty.sqlite3"
    sqlite3.connect(empty).close()
    with pytest.raises(SnapshotRefused):
        derive(empty, repo)
    with pytest.raises(SnapshotRefused):
        derive(tmp_path / "missing.sqlite3", repo)


def test_a_snapshot_whose_modules_lie_in_no_crate_folder_is_refused(tmp_path: Path) -> None:
    repo = _repo(tmp_path / "repo")
    with pytest.raises(NothingToDraft, match="matches 0 Cargo workspaces"):
        _layout_of(repo, {"elsewhere/mod.rs"})


def _run(*arguments: str) -> tuple[int, dict[str, Any]]:
    return run("init", *arguments)


def test_init_writes_the_draft_and_never_replaces_a_document(tmp_path: Path) -> None:
    repo, out = _repo(tmp_path / "repo"), tmp_path / "draft"
    snapshot = _snapshot(
        repo, [_function("decide_system", EVAL_MODULE)], [_import("decide_system")]
    )
    arguments = ("--root", str(repo), "--from-snapshot", str(snapshot), "--out", str(out))
    code, document = _run(*arguments)
    assert code == 0
    assert sorted(document["files"]) == sorted(
        [NODE, SIDECAR, *(f"native/{n}/{NODE}" for n in ("core", "eval", "orphan"))]
    )
    assert document["proposed_grants"] == 1 and document["gaps"]["archkeel-orphan"]
    # The negative control: a second run finds the documents and replaces none.
    before = {path.name: path.read_text() for path in out.rglob("*") if path.is_file()}
    assert _run(*arguments)[0] == 2
    assert before == {path.name: path.read_text() for path in out.rglob("*") if path.is_file()}


def test_a_document_that_exists_stops_the_whole_draft(tmp_path: Path) -> None:
    repo, out = _repo(tmp_path / "repo"), tmp_path / "draft"
    snapshot = _snapshot(repo, [], [])
    out.mkdir()
    (out / NODE).write_text("the contract of the user\n")
    arguments = ("--root", str(repo), "--from-snapshot", str(snapshot), "--out", str(out))
    assert _run(*arguments)[0] == 2
    assert [path.name for path in out.rglob("*") if path.is_file()] == [NODE]
    assert (out / NODE).read_text() == "the contract of the user\n"


def test_the_marker_6_reader_accepts_the_draft(tmp_path: Path, release_core: Path) -> None:  # noqa: F811
    repo, out = _repo(tmp_path / "repo"), tmp_path / "draft"
    snapshot = _snapshot(
        repo, [_function("decide_system", EVAL_MODULE)], [_import("decide_system")]
    )
    arguments = ("--root", str(repo), "--from-snapshot", str(snapshot), "--out", str(out))
    assert _run(*arguments)[0] == 0
    result = core_target.read_contract(out.resolve(), release_core)
    assert result.contract_schema == "archkeel-contract-6"
    assert {item["id"] for item in result.components} >= {"archkeel-core", "archkeel-eval"}
    # The documents grant nothing: the Core reads no requires and no hold from the draft.
    assert result.requires == () and result.holds == ()


def _live_repo(tmp_path: Path) -> Path:
    """A real two-crate Rust workspace where `core` imports `eval`."""
    repo = _repo(tmp_path / "repo", crates=("core", "eval"))
    for path in MODULES.values():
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
    (repo / "archkeel.toml").write_text(
        '[scan]\nlanguage = "rust"\nroots = ["native"]\nnamespace = "native"\n'
        'contract = ".archkeel.json"\nexclude_test_sources = true\nrust_type_reach = true\n',
        encoding="utf-8",
    )
    subprocess.run(["cargo", "generate-lockfile", "--offline"], cwd=repo / "native", check=True)
    (repo / "docs").mkdir()
    (repo / "docs/why.md").write_text("A grant is a human decision.\n")
    return repo


def _commit(repo: Path) -> None:
    for command in (
        ["init", "-q"],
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


def test_the_draft_folder_as_the_contract_authorizes_no_import(
    tmp_path: Path,
    release_core: Path,  # noqa: F811
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    monkeypatch.setenv("ARCHKEEL_ALLOW_BUILD", "1")
    repo = _live_repo(tmp_path)
    snapshot = _snapshot(repo, [], [_import("decide_system")])
    assert _run("--root", str(repo), "--from-snapshot", str(snapshot), "--out", str(repo))[0] == 0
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
    root["declarations"] = {
        "premises": [
            {
                "id": "PREMISE-RUST-TYPE-REACH",
                "name": "rust_type_reach",
                "rationale": "The tiny workspace is trusted and has no downstream crate.",
                "provenance": ["docs/why.md"],
            }
        ]
    }
    (repo / NODE).write_text(json.dumps(root))
    sidecar = (repo / SIDECAR).read_text()
    (repo / SIDECAR).unlink()
    _commit(repo)
    without = _verdict(repo, release_core, monkeypatch)
    # No grant is active: the import of core into eval is a violation of the rule.
    assert without["status"] == "FAIL", without
    assert without["frame"]["violations"] == {"REQ": 1}
    # The same folder plus the sidecar gives the same verdict.
    (repo / SIDECAR).write_text(sidecar)
    with_sidecar = _verdict(repo, release_core, monkeypatch)
    assert _without_git(with_sidecar) == _without_git(without)
