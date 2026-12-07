# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""`archkeel contract edit` and the MCP tool on the real entry: named refusals, no authority."""

from __future__ import annotations

import json
import subprocess
import threading
from collections.abc import Callable
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import pytest

from archkeel import explorer_mcp
from archkeel.cli import core_contract
from archkeel.cli.core_json import CoreError


def _node(identifier: str, **fields: object) -> dict[str, object]:
    return {
        "schema": "archkeel-contract-6",
        "id": identifier,
        "responsibilities": ["Own its directory."],
        **fields,
    }


@pytest.fixture
def repository(tmp_path: Path, core_binary: Path, monkeypatch: pytest.MonkeyPatch) -> Path:
    monkeypatch.setattr(core_contract, "locate_core", lambda: core_binary)
    root = tmp_path / "repo"
    (root / "eval").mkdir(parents=True)
    (root / ".archkeel.json").write_text(json.dumps(_node("app")), encoding="utf-8")
    eval_node = _node(
        "eval",
        provides=[
            {
                "id": "verdicts",
                "operations": [{"name": "decide", "binding": "archkeel_eval:decide"}],
            }
        ],
    )
    (root / "eval" / ".archkeel.json").write_text(json.dumps(eval_node), encoding="utf-8")
    (root / "archkeel.toml").write_text(
        '[scan]\nlanguage = "rust"\nroots = ["."]\n', encoding="utf-8"
    )
    subprocess.run(["git", "init", "-q"], cwd=root, check=True)
    return root


def _files(root: Path) -> dict[str, bytes]:
    return {
        str(path.relative_to(root)): path.read_bytes()
        for path in sorted(root.rglob("*"))
        if path.is_file() and ".git" not in path.parts and path.name != ".archkeel.lock"
    }


def _run(
    root: Path, capsys: pytest.CaptureFixture[str], *argv: str
) -> tuple[int, dict[str, object]]:
    code = core_contract.run([*argv, "--root", str(root)] if argv[0] == "revision" else argv)
    return code, json.loads(capsys.readouterr().out)


def _edit(
    root: Path, capsys: pytest.CaptureFixture[str], revision: str, edit: dict[str, object]
) -> tuple[int, dict[str, object]]:
    return _run(
        root,
        capsys,
        "edit",
        "--root",
        str(root),
        "--expected-revision",
        revision,
        "--edit",
        json.dumps(edit),
    )


def test_a_valid_edit_changes_one_file_and_moves_the_revision(
    repository: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    _, first = _run(repository, capsys, "revision")
    before = _files(repository)
    code, done = _edit(
        repository,
        capsys,
        str(first["revision"]),
        {"op": "add_responsibility", "component": "eval", "text": "Fold the results."},
    )
    assert code == 0, done
    assert done["outcome"] == "applied" and done["refusal"] is None
    assert done["files"] == ["eval/.archkeel.json"]
    assert done["revision"] != first["revision"]
    changed = {name for name, data in _files(repository).items() if data != before.get(name)}
    assert changed == {"eval/.archkeel.json"}
    _, again = _run(repository, capsys, "revision")
    assert again["revision"] == done["revision"]
    assert done["authorized"] is False, "an edit authorizes nothing"


def test_a_stale_an_invalid_and_an_unsafe_edit_are_refused_by_class_and_change_nothing(
    repository: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    _, first = _run(repository, capsys, "revision")
    revision = str(first["revision"])
    _edit(
        repository,
        capsys,
        revision,
        {"op": "add_responsibility", "component": "eval", "text": "One."},
    )
    moved = _files(repository)
    cases = {
        "stale": {"op": "add_responsibility", "component": "eval", "text": "Two."},
    }
    code, stale = _edit(repository, capsys, revision, cases["stale"])
    assert (code, stale["refusal"]) == (1, "stale"), stale
    _, current = _run(repository, capsys, "revision")
    now = str(current["revision"])
    invalid = {
        "op": "add_grant",
        "component": "app",
        "grant": {"component": "eval", "rationale": "Ask.", "through": ["verdicts.ghost"]},
    }
    code, refused = _edit(repository, capsys, now, invalid)
    assert (code, refused["refusal"]) == (1, "invalid"), refused
    unsafe = {"op": "add_component", "directory": "../outside", "id": "x", "responsibilities": []}
    code, refused = _edit(repository, capsys, now, unsafe)
    assert (code, refused["refusal"]) == (1, "unsafe"), refused
    assert refused["authorized"] is False
    assert _files(repository) == moved


def test_two_edits_from_one_revision_apply_exactly_once(
    repository: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    _, first = _run(repository, capsys, "revision")
    revision = str(first["revision"])
    barrier = threading.Barrier(2)

    def send(text: str) -> tuple[int, str]:
        barrier.wait()
        edit = {"op": "add_responsibility", "component": "eval", "text": text}
        code = core_contract.run(
            [
                "edit",
                "--root",
                str(repository),
                "--expected-revision",
                revision,
                "--edit",
                json.dumps(edit),
            ]
        )
        return code, text

    with ThreadPoolExecutor(2) as pool:
        results = list(pool.map(send, ["Writer one.", "Writer two."]))
    answers = [json.loads(line) for line in capsys.readouterr().out.splitlines()]
    assert sorted(code for code, _ in results) == [0, 1], answers
    assert sorted(answer["outcome"] for answer in answers) == ["applied", "refused"], answers
    assert [a["refusal"] for a in answers if a["outcome"] == "refused"] == ["stale"]
    written = (repository / "eval" / ".archkeel.json").read_text(encoding="utf-8")
    assert written.count("Writer ") == 1


def _answer(**fields: object) -> bytes:
    return json.dumps({"schema_version": "archkeel-core-edit-1", **fields}).encode()


def test_every_refusal_class_of_the_core_is_named_and_an_unknown_one_is_an_error(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr(core_contract, "confirm", lambda _: None)
    for kind in ("stale", "invalid", "unsafe", "store", "unsafe_after_write"):
        monkeypatch.setattr(
            core_contract,
            "exchange",
            lambda *_a, _kind=kind, **_k: (
                _answer(outcome="refused", kind=_kind, files=[], message=f"{_kind}: text"),
                0,
            ),
        )
        result = core_contract.apply_edit(tmp_path, Path("core"), "r", {"op": "x"})
        assert not result.applied and result.refusal == core_contract.Refusal(kind)
        assert result.message == f"{kind}: text"
        assert result.as_json()["authorized"] is False
    monkeypatch.setattr(
        core_contract,
        "exchange",
        lambda *_a, **_k: (_answer(outcome="refused", kind="allowed", files=[], message="m"), 0),
    )
    with pytest.raises(CoreError):
        core_contract.apply_edit(tmp_path, Path("core"), "r", {"op": "x"})


class _Server:
    def __init__(self) -> None:
        self.tools: dict[str, Callable[..., object]] = {}

    def tool(self, function: Callable[..., object]) -> None:
        self.tools[function.__name__] = function


def test_an_agent_edit_through_mcp_is_never_reported_as_authorized(
    repository: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    from archkeel.cli import core_binary as binary_module

    monkeypatch.setattr(binary_module, "locate_core", core_contract.locate_core)
    server = _Server()
    explorer_mcp._contract_tools(server, repository)  # type: ignore[arg-type]
    description = server.tools["contract_edit"].__doc__ or ""
    assert (
        "writes DRAFT intent; authorization is the protected Git review of the revision"
        in " ".join(description.split())
    )
    revision = server.tools["contract_revision"]()["revision"]  # type: ignore[index, operator]
    answer = server.tools["contract_edit"](  # type: ignore[operator]
        revision, {"op": "add_responsibility", "component": "eval", "text": "By an agent."}
    )
    assert answer["outcome"] == "applied"  # type: ignore[index]
    assert answer["authorized"] is False  # type: ignore[index]
    assert "protected Git review" in str(answer["authorization"])  # type: ignore[index]
