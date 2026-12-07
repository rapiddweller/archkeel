# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""`init --from-snapshot` derives a draft contract from the facts of a Discovery snapshot.

Each guarantee has a valid case and a negative control. The record of `decide_system` is the real
one of the Core -> Eval boundary (see `test_explorer_rust_boundary_controls.py`)."""

import copy
import json
from pathlib import Path
from typing import Any

import pytest
from core_support import release_core, run  # noqa: F401  (release_core is a session fixture)

from archkeel.cli import core_target
from archkeel.cli.init_areas import NothingToDraft
from archkeel.cli.init_discovery import NODE, SIDECAR, derive
from archkeel.explorer_queries import populate
from archkeel.explorer_store import SnapshotIdentity, publish_snapshot

CORE_MODULE = "native.archkeel_core.scan"
EVAL_MODULE = "native.archkeel_eval.run"
PROVEN = {"binding": "builtin", "target": "u32"}


def _function(name: str, module: str, **extra: Any) -> dict[str, Any]:
    return {
        "id": name,
        "module": module,
        "kind": "function",
        "qualified_name": f"{module}.{name}",
        "evidence_ids": [f"D-{name}"],
        "visibility_detail": {"basis": "declared", "kind": "public", "spelling": "pub"},
        "parameters": [
            {
                "name": "count",
                "annotation": "u32",
                "default": None,
                "default_known": True,
                "kind": "positional",
                "shape": {"shape": "primitive", "text": "u32", "name": "u32"},
            }
        ],
        "signature_complete": True,
        "returns": "bool",
        "returns_shape": {"shape": "primitive", "text": "bool", "name": "bool"},
        "language": "rust",
    } | extra


def _import(
    symbol: str | None,
    *,
    resolution: str = "local",
    target: str = "native.archkeel_eval",
    chain: list[str] | None = None,
) -> dict[str, Any]:
    """An import site of the core, as the collector publishes it: the door is the crate root."""
    return {
        "id": f"import-{symbol}-{resolution}",
        "source_module": CORE_MODULE,
        "target_module": target,
        "symbol": symbol,
        "specifier": f"archkeel_eval::{symbol}",
        "reexport_chain": chain if chain is not None else [f"{target}.{symbol}"],
        "route_complete": False,
        "resolution": resolution,
        "evidence_ids": [f"C-{symbol}"],
    }


def _repo(root: Path, crates: tuple[str, ...]) -> None:
    (root / "native").mkdir(parents=True)
    members = ", ".join(f'"{name}"' for name in crates)
    (root / "native/Cargo.toml").write_text(f"[workspace]\nmembers = [{members}]\n")
    for name in crates:
        (root / "native" / name / "src").mkdir(parents=True)
        (root / "native" / name / "Cargo.toml").write_text(
            f'[package]\nname = "archkeel-{name}"\nversion = "0.0.0"\n'
        )
        (root / "native" / name / "src/lib.rs").write_text("pub fn f() {}\n")


def _snapshot(
    root: Path,
    symbols: list[dict[str, Any]],
    imports: list[dict[str, Any]],
    modules: tuple[str, ...] = (CORE_MODULE, EVAL_MODULE),
) -> Path:
    topology = {
        "version": 1,
        "components": [],
        "modules": [],
        "edges": [],
        "locations": {
            key: {"path": "native/core/src/lib.rs", "line": 7}
            for key in ("C-decide_system", "C-helper", "D-decide_system", "D-caller", "D-helper")
        },
        "explorer": [
            {
                "language": "rust",
                "files": [
                    {
                        "id": f"F{index}",
                        "module": name,
                        "path": f"native/{name.split('.')[1].removeprefix('archkeel_')}/src/x.rs",
                        "evidence_id": "D-caller",
                    }
                    for index, name in enumerate(modules)
                ],
                "symbols": symbols,
                "imports": imports,
            }
        ],
    }
    path = root / "discovery.sqlite3"
    publish_snapshot(
        path,
        SnapshotIdentity("revision", "contract", "source"),
        lambda db: populate(db, topology, root),
        "UNKNOWN",
    )
    return path


def _caller() -> dict[str, Any]:
    return _function("caller", CORE_MODULE)


def _draft(tmp_path: Path, symbols: list[dict[str, Any]], imports: list[dict[str, Any]]) -> Any:
    _repo(tmp_path, ("core", "eval", "orphan"))
    return derive(_snapshot(tmp_path, symbols, imports), tmp_path)


def _nodes(tmp_path: Path, symbols: list[dict[str, Any]], imports: list[dict[str, Any]]) -> Any:
    derived, _, _ = _draft(tmp_path, symbols, imports)
    return derived


def _gaps(derived: Any, cause: str) -> list[Any]:
    return [gap for gap in derived.gaps if gap.cause == cause]


def test_an_import_across_the_boundary_is_a_proposed_grant_and_operation(tmp_path: Path) -> None:
    target = _function("decide_system", EVAL_MODULE)
    derived = _nodes(tmp_path, [_caller(), target], [_import("decide_system")])
    consumer = derived.nodes["native/core/" + NODE]
    provider = derived.nodes["native/eval/" + NODE]
    assert consumer["requires"] == [
        {"component": "archkeel-eval", "rationale": "TODO", "through": ["run.decide_system"]}
    ]
    assert provider["provides"] == [
        {
            "id": "run",
            "operations": [
                {
                    "name": "decide_system",
                    "binding": f"{EVAL_MODULE}:decide_system",
                    "signature": {
                        "parameters": [{"name": "count", "type": "integer"}],
                        "returns": "bool",
                    },
                }
            ],
        }
    ]
    assert "decided_by" not in consumer["requires"][0]
    assert consumer["responsibilities"] == ["TODO"]
    assert [edge.evidence for edge in derived.edges] == [("native/core/src/lib.rs:7",)]


def test_no_import_across_the_boundary_gives_no_grant_and_no_interface(tmp_path: Path) -> None:
    derived = _nodes(tmp_path, [_caller(), _function("decide_system", EVAL_MODULE)], [])
    for node in derived.nodes.values():
        assert "requires" not in node
        assert "provides" not in node


def test_an_import_inside_one_component_proposes_nothing(tmp_path: Path) -> None:
    helper = _function("helper", CORE_MODULE)
    inside = _import("helper", target="native.archkeel_core")
    derived = _nodes(tmp_path, [_caller(), helper], [inside])
    assert all("requires" not in node for node in derived.nodes.values())


def test_a_module_import_is_a_type_only_grant(tmp_path: Path) -> None:
    derived = _nodes(tmp_path, [_caller()], [_import(None)])
    assert derived.nodes["native/core/" + NODE]["requires"][0]["through"] == []
    assert all("provides" not in node for node in derived.nodes.values())


def test_a_component_without_source_evidence_is_a_gap_not_an_interface(tmp_path: Path) -> None:
    derived = _nodes(tmp_path, [_caller(), _function("decide_system", EVAL_MODULE)], [])
    causes = {(gap.component, gap.cause) for gap in derived.gaps}
    assert ("archkeel-orphan", "no_source_evidence") in causes
    assert "provides" not in derived.nodes["native/orphan/" + NODE]


def test_an_unproven_type_writes_no_signature_and_names_the_gap(tmp_path: Path) -> None:
    unproven = copy.deepcopy(_function("decide_system", EVAL_MODULE))
    unproven["returns"] = "SystemOutcome<T>"
    unproven["returns_shape"] = {
        "shape": "named",
        "text": "SystemOutcome<T>",
        "binding": {"binding": "unproven", "cause": "missing_compiler_evidence"},
    }
    derived = _nodes(tmp_path, [_caller(), unproven], [_import("decide_system")])
    operation = derived.nodes["native/eval/" + NODE]["provides"][0]["operations"][0]
    assert "signature" not in operation
    assert _gaps(derived, "signature_not_proven")


def test_an_unresolved_import_is_no_grant_and_is_carried_as_a_gap(tmp_path: Path) -> None:
    target = _function("decide_system", EVAL_MODULE)
    derived = _nodes(
        tmp_path, [_caller(), target], [_import("decide_system", resolution="unknown")]
    )
    assert all("requires" not in node for node in derived.nodes.values())
    assert [gap.component for gap in _gaps(derived, "unresolved_imports")] == ["archkeel-core"]


def test_an_external_import_is_no_dependency_between_components(tmp_path: Path) -> None:
    external = _import("serde", resolution="external", target="serde")
    derived = _nodes(tmp_path, [_caller()], [external])
    assert all("requires" not in node for node in derived.nodes.values())
    assert not derived.gaps or not _gaps(derived, "unresolved_imports")


def test_a_private_function_is_no_operation_but_the_dependency_stays(tmp_path: Path) -> None:
    hidden = _function("decide_system", EVAL_MODULE)
    hidden["visibility_detail"] = {"basis": "declared", "kind": "private", "spelling": None}
    derived = _nodes(tmp_path, [_caller(), hidden], [_import("decide_system")])
    assert derived.nodes["native/core/" + NODE]["requires"][0]["through"] == []
    assert "provides" not in derived.nodes["native/eval/" + NODE]
    assert _gaps(derived, "symbol_not_mapped")


def test_a_type_import_is_not_derived_into_an_operation(tmp_path: Path) -> None:
    kind = _function("Conformity", EVAL_MODULE, kind="class")
    derived = _nodes(tmp_path, [_caller(), kind], [_import("Conformity")])
    assert derived.nodes["native/core/" + NODE]["requires"][0]["through"] == []
    assert "provides" not in derived.nodes["native/eval/" + NODE]
    assert _gaps(derived, "member_not_derived")


def test_two_public_items_of_one_name_are_not_guessed(tmp_path: Path) -> None:
    first = _function("decide_system", EVAL_MODULE)
    second = _function("decide_system", "native.archkeel_eval.other", id="decide_system_2")
    derived = _nodes(tmp_path, [_caller(), first, second], [_import("decide_system")])
    assert "provides" not in derived.nodes["native/eval/" + NODE]
    assert "2 public items" in _gaps(derived, "symbol_not_mapped")[0].detail


def test_a_name_that_another_component_defines_is_not_mapped(tmp_path: Path) -> None:
    status = _function("Status", EVAL_MODULE)
    reexport = _import(
        "Status", target="native.archkeel_orphan", chain=["native.archkeel_eval.Status"]
    )
    derived = _nodes(tmp_path, [_caller(), status], [reexport])
    assert "provides" not in derived.nodes["native/eval/" + NODE]
    assert "the route ends in archkeel-eval" in _gaps(derived, "symbol_not_mapped")[0].detail


def test_a_snapshot_that_matches_no_area_is_refused(tmp_path: Path) -> None:
    _repo(tmp_path, ("core", "eval"))
    path = _snapshot(tmp_path, [_caller()], [], modules=("other.package.mod",))
    with pytest.raises(NothingToDraft, match="matches 0 language areas"):
        derive(path, tmp_path)


def _run(*arguments: str) -> tuple[int, dict[str, Any]]:
    return run("init", *arguments)


def test_init_writes_the_draft_and_never_replaces_a_document(tmp_path: Path) -> None:
    repo, out = tmp_path / "repo", tmp_path / "draft"
    _repo(repo, ("core", "eval"))
    snapshot = _snapshot(
        tmp_path,
        [_caller(), _function("decide_system", EVAL_MODULE)],
        [_import("decide_system")],
    )
    arguments = ("--root", str(repo), "--from-snapshot", str(snapshot), "--out", str(out))
    code, document = _run(*arguments)
    assert code == 0
    written = document["files"]
    assert sorted(written) == sorted([NODE, SIDECAR, "native/core/" + NODE, "native/eval/" + NODE])
    sidecar = json.loads((out / SIDECAR).read_text())
    proposals = sidecar["proposed_grants"] + sidecar["proposed_operations"]
    assert len(proposals) == 2
    assert {item["status"] for item in proposals} == {"proposed"}
    assert all(item["evidence"] == ["native/core/src/lib.rs:7"] for item in proposals)
    # The negative control: a second run finds the documents and replaces none.
    before = {path.name: path.read_text() for path in out.rglob("*") if path.is_file()}
    assert _run(*arguments)[0] == 2
    assert before == {path.name: path.read_text() for path in out.rglob("*") if path.is_file()}


def test_a_document_that_exists_stops_the_whole_draft(tmp_path: Path) -> None:
    repo, out = tmp_path / "repo", tmp_path / "draft"
    _repo(repo, ("core", "eval"))
    snapshot = _snapshot(tmp_path, [_caller()], [])
    out.mkdir()
    (out / NODE).write_text("the contract of the user\n")
    arguments = ("--root", str(repo), "--from-snapshot", str(snapshot), "--out", str(out))
    assert _run(*arguments)[0] == 2
    assert [path.name for path in out.rglob("*") if path.is_file()] == [NODE]
    assert (out / NODE).read_text() == "the contract of the user\n"


def test_the_marker_6_reader_accepts_the_draft(tmp_path: Path, release_core: Path) -> None:  # noqa: F811
    repo, out = tmp_path / "repo", tmp_path / "draft"
    _repo(repo, ("core", "eval", "orphan"))
    snapshot = _snapshot(
        tmp_path,
        [_caller(), _function("decide_system", EVAL_MODULE)],
        [_import("decide_system")],
    )
    arguments = ("--root", str(repo), "--from-snapshot", str(snapshot), "--out", str(out))
    assert _run(*arguments)[0] == 0
    result = core_target.read_contract(out.resolve(), release_core)
    assert result.contract_schema == "archkeel-contract-6"
    assert {item["id"] for item in result.components} >= {"archkeel-core", "archkeel-eval"}
    assert [(item["source"], item["target"]) for item in result.requires] == [
        ("archkeel-core", "archkeel-eval")
    ]
    # The Core holds what it cannot check yet: a written signature waits for S8.
    assert [(hold["capability"], hold["item"]) for hold in result.holds] == [
        ("S8 signature conformity", "run.decide_system")
    ]
