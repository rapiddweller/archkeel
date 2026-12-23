# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co. Ltd.
# SPDX-License-Identifier: MIT
"""Check that the Explorer frame crosses a system boundary only with source evidence."""

import json
import shutil
from contextlib import ExitStack
from pathlib import Path
from typing import Any, Literal

import pytest
from rustc_dev_support import use_worker_facts_cache

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.exchange.native_scan import exchange
from archkeel.explorer.code.operations import open_code_tools
from archkeel.git.repository import prepare_disposable_git

_MIXED = Path(__file__).resolve().parents[1] / "fixtures/U-mixed"
_PYTHON = "py/src/p/"
_TYPESCRIPT = "ts/src/t/y.ts"
_RUST = "worker/src/main.rs"
_DEPLOYMENT = ".archkeel.connectors.json"


def _write(root: Path, files: dict[str, str]) -> None:
    for name, text in files.items():
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")


def _frame(root: Path, core: Path) -> dict[str, Any]:
    request = {
        "protocol": "archkeel-core-scan-2",
        "mode": "verification",
        "root": str(root),
        "config": _PYTHON + "archkeel.toml",
        "system": True,
        "explorer": True,
    }
    output, _ = exchange(str(core), "scan", json.dumps(request).encode())
    frame: dict[str, Any] = json.loads(output)["frame"]
    assert frame["outcome"] == "completed", frame
    return frame


def _connector(frame: dict[str, Any], kind: str) -> dict[str, Any]:
    (row,) = [row for row in frame.get("connectors", []) if row["kind"] == kind]
    return row


def _callers(
    root: Path, core: Path, endpoint: str, *, seed_kind: Literal["binding", "function"]
) -> list[dict[str, Any]]:
    with ExitStack() as lease:
        project = ProjectRoot.of(root, _PYTHON + "archkeel.toml")
        tools = open_code_tools(project, core, True, None, lease)
        seeds = tools.code_search(endpoint, wait=True)
        assert seeds["truncated"] is False
        assert seeds["next_cursor"] is None
        assert len(seeds["items"]) == seeds["total_returned_by_scan"]
        (seed,) = [
            row
            for row in seeds["items"]
            if row["name"].endswith(endpoint) and row["kind"] == seed_kind
        ]
        traced = tools.call_paths(seed["id"], seeds["snapshot"])
        assert traced["next_cursor"] is None
        assert len(traced["items"]) == traced["total_returned_by_scan"]
        incomplete = {"depth_limit", "path_budget", "missing_path_evidence", "missing_caller"}
        assert incomplete.isdisjoint(traced["gaps"])
        start, *callers = traced["items"]
        assert start["role"] == "seed" and start["symbol"]["id"] == seed["id"]
        return callers


def _assert_test_path(
    callers: list[dict[str, Any]], expected_test: str, kind: str, sites: list[str]
) -> None:
    (path,) = [row for row in callers if row["symbol"]["name"].endswith(expected_test)]
    assert path["symbol"]["is_test"] is True
    first, connector = path["calls"]
    assert connector["connector"]["kind"] == kind
    assert [step["locations"][0]["path"] for step in (first, connector)] == sites


def _assert_changed_endpoint(root: Path, core: Path, endpoint: str, kind: str, test: str) -> None:
    with ExitStack() as lease:
        project = ProjectRoot.of(root, _PYTHON + "archkeel.toml")
        tools = open_code_tools(project, core, True, None, lease)
        answer = tools.change_impact(changed_file=endpoint, tests_only=True)
        assert [row["side"] for row in answer["items"]] == ["before", "after"], answer
        for row in answer["items"]:
            assert answer[row["side"]]["affected_tests"] == 1
            assert row["symbol"]["location"]["path"] == test
            assert row["changed_definition"]["location"]["path"] == endpoint
            first, connector = row["calls"]
            assert first["callee"] == connector["caller"]
            assert connector["callee"] == row["seed"]
            assert connector["connector"]["kind"] == kind


def test_http_needs_an_exact_service_and_route(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    root = tmp_path / "repo"
    shutil.copytree(_MIXED, root)
    # The verification frame needs the exported caller as well as the import.
    config = root / "ts/src/t/archkeel.toml"
    config.write_text(config.read_text() + "typescript_declarations = true\n")
    service = _PYTHON + "x.py"
    other = _PYTHON + "other.py"
    route = (
        "from fastapi import FastAPI\n"
        "app = FastAPI()\n"
        '@app.get("/status")\n'
        "def status():\n"
        "    return {'ok': True}\n"
    )
    declaration = {"origin": "http://service.test", "part": "py", "file": service, "app": "app"}
    source = (
        'import { get } from "node:http";\n'
        'export function request_status() { return get("http://service.test/status"); }\n'
    )
    test = "ts/src/t/y.test.ts"
    _write(
        root,
        {
            service: route,
            test: (
                'import { test } from "node:test";\n'
                'import { request_status } from "./y";\n'
                'test("test_status", () => request_status());\n'
            ),
            other: route,
            _TYPESCRIPT: source,
            _DEPLOYMENT: json.dumps({"http": [declaration]}),
        },
    )
    prepare_disposable_git(root)
    frame = _frame(root, release_core)
    connector = _connector(frame, "http")
    assert connector["state"] == "measured", connector
    assert connector["source_part"] == "web"
    assert connector["method"] == "GET"
    assert connector["binding"] == declaration
    locations = frame["locations"]
    assert locations[connector["call_evidence"]]["path"] == _TYPESCRIPT
    assert locations[connector["call_evidence"]]["line"] == 2
    assert locations[connector["target"]["route_evidence"]]["line"] == 3
    assert locations[connector["target"]["definition_evidence"]]["path"] == service
    callers = _callers(root, release_core, "p.x.status", seed_kind="binding")
    _assert_test_path(callers, ".test_status", "http", [test, _TYPESCRIPT])
    # The decorator registers the binding. The same-named body only identifies the caller.
    assert _callers(root, release_core, "p.x.status", seed_kind="function") == []

    _write(root, {_DEPLOYMENT: "{}"})
    with ExitStack() as lease:
        project = ProjectRoot.of(root, _PYTHON + "archkeel.toml")
        tools = open_code_tools(project, release_core, True, None, lease)
        delta = tools.change_impact(changed_file=_DEPLOYMENT, tests_only=True)
        assert delta["before"]["affected_tests"] == 1
        assert delta["after"]["affected_tests"] == 0
        (removed,) = delta["items"]
        assert removed["side"] == "before"
        assert removed["symbol"]["location"]["path"] == test
        assert removed["changed_binding"] == removed["calls"][-1]["relation"]
        assert removed["calls"][-1]["connector"]["binding"] == declaration
        _write(root, {_DEPLOYMENT: json.dumps({"http": [declaration]}, indent=2)})
        assert tools.change_impact(changed_file=_DEPLOYMENT, tests_only=True)["items"] == []
    _write(root, {service: route.replace("True", "False")})
    _assert_changed_endpoint(root, release_core, service, "http", test)
    _write(root, {_DEPLOYMENT: json.dumps({"http": [declaration, declaration | {"file": other}]})})
    ambiguous = _connector(_frame(root, release_core), "http")
    assert ambiguous["state"] == "gap"
    assert ambiguous["reason"] == "ambiguous_deployment_binding"
    assert "target" not in ambiguous
    assert _callers(root, release_core, "p.x.status", seed_kind="binding") == []

    _write(
        root,
        {_DEPLOYMENT: "{}", _TYPESCRIPT: source.replace('"http://service.test/status"', "url")},
    )
    dynamic = _connector(_frame(root, release_core), "http")
    assert dynamic["state"] == "window" and "target" not in dynamic


@pytest.mark.skipif(shutil.which("cargo") is None, reason="Rust entry evidence requires Cargo")
def test_process_needs_one_declared_program_and_entry_point(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    use_worker_facts_cache(tmp_path, monkeypatch)
    root = tmp_path / "repo"
    shutil.copytree(_MIXED, root)
    declaration = {
        "executable": "/opt/archkeel/worker",
        "part": "worker",
        "manifest": "worker/Cargo.toml",
        "bin": "worker",
    }
    test = _PYTHON + "test_x.py"
    _write(
        root,
        {
            test: "from p.x import start_worker\ndef test_worker():\n    return start_worker()\n",
            _PYTHON + "x.py": (
                "from subprocess import run\n"
                "def start_worker():\n"
                '    return run(["/opt/archkeel/worker"])\n'
            ),
            "worker/.archkeel.json": json.dumps(
                {
                    "schema": "archkeel-contract-6",
                    "id": "worker",
                    "responsibilities": ["Own the worker binary."],
                    "scan": {"language": "rust", "roots": ["worker"], "namespace": "worker"},
                }
            ),
            "worker/Cargo.toml": (
                '[package]\nname = "worker"\nversion = "0.1.0"\nedition = "2021"\n'
                '[[bin]]\nname = "worker"\npath = "src/main.rs"\n'
            ),
            "worker/Cargo.lock": 'version = 3\n\n[[package]]\nname = "worker"\nversion = "0.1.0"\n',
            _RUST: "fn main() {}\n",
            _DEPLOYMENT: json.dumps({"processes": [declaration]}),
        },
    )
    prepare_disposable_git(root)
    frame = _frame(root, release_core)
    connector = _connector(frame, "process")
    assert connector["state"] == "measured", connector
    assert connector["source_part"] == "py"
    assert connector["binding"] == declaration
    locations = frame["locations"]
    assert locations[connector["call_evidence"]]["path"] == _PYTHON + "x.py"
    assert locations[connector["call_evidence"]]["line"] == 3
    assert locations[connector["target"]["definition_evidence"]]["path"] == _RUST
    assert connector["target"]["manifest_evidence"]["path"] == "worker/Cargo.toml"
    callers = _callers(root, release_core, ".main", seed_kind="function")
    _assert_test_path(callers, ".test_worker", "process", [test, _PYTHON + "x.py"])

    _write(root, {_RUST: "fn main() { let _result = 1; }\n"})
    _assert_changed_endpoint(root, release_core, _RUST, "process", test)
    duplicate = declaration | {"bin": "other"}
    _write(root, {_DEPLOYMENT: json.dumps({"processes": [declaration, duplicate]})})
    ambiguous = _connector(_frame(root, release_core), "process")
    assert ambiguous["state"] == "gap"
    assert ambiguous["reason"] == "ambiguous_deployment_binding"
    assert "target" not in ambiguous


@pytest.mark.parametrize("at_root", [True, False])
def test_system_index_with_separate_typescript_and_python_parts(
    tmp_path: Path, release_core: Path, at_root: bool
) -> None:
    root = tmp_path / "repo"
    if at_root:
        shutil.copytree(_MIXED / "py", root / "py")
        _write(
            root,
            {
                ".archkeel.json": (_MIXED / ".archkeel.json").read_text(),
                "tsconfig.json": '{"include":["src","shared"]}',
                "src/index.ts": "export function topLevel() {}",
                "shared/item.ts": "export function sharedItem() {}",
            },
        )
        expected = {"src/index.ts", "shared/item.ts"}
    else:
        shutil.copytree(_MIXED, root)
        expected = {_TYPESCRIPT}
    prepare_disposable_git(root)
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, True, None, lease)
        hits = api.code_search("", wait=True)["items"]
        assert len({item["part"] for item in hits}) == 2
        assert expected | {_PYTHON + "x.py"} <= {item["path"] for item in hits}
