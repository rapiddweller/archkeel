# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""`archkeel contract edit` and the MCP tool on the real entry: named classes, no authority."""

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
from archkeel.cli.core_contract import (
    AfterWrite,
    AnswerUnreadable,
    EditTooLarge,
    Outcome,
    Refusal,
    RevisionReason,
    RevisionUnavailable,
)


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
    operation = {"name": "decide", "binding": "archkeel_eval:decide"}
    eval_node = _node("eval", provides=[{"id": "verdicts", "operations": [operation]}])
    (root / "eval" / ".archkeel.json").write_text(json.dumps(eval_node), encoding="utf-8")
    (root / "archkeel.toml").write_text('[scan]\nlanguage = "rust"\nroots = ["."]\n', "utf-8")
    subprocess.run(["git", "init", "-q"], cwd=root, check=True)
    return root


def _files(root: Path) -> dict[str, bytes]:
    """Every file of the working tree, the lock file (there is none) included."""
    return {
        str(path.relative_to(root)): path.read_bytes()
        for path in sorted(root.rglob("*"))
        if path.is_file() and ".git" not in path.parts
    }


def _revision(root: Path, capsys: pytest.CaptureFixture[str]) -> str:
    assert core_contract.run(["revision", "--root", str(root)]) == 0
    return str(json.loads(capsys.readouterr().out)["revision"])


def _edit(
    root: Path, capsys: pytest.CaptureFixture[str], revision: str, edit: dict[str, object]
) -> tuple[int, dict[str, object]]:
    argv = [
        "edit",
        "--root",
        str(root),
        "--expected-revision",
        revision,
        "--edit",
        json.dumps(edit),
    ]
    code = core_contract.run(argv)
    return code, json.loads(capsys.readouterr().out)


def test_a_valid_edit_changes_exactly_one_file_and_moves_the_revision(
    repository: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    first = _revision(repository, capsys)
    before = _files(repository)
    edit = {"op": "add_responsibility", "component": "eval", "text": "Fold the results."}
    code, done = _edit(repository, capsys, first, edit)
    assert code == 0, done
    assert done["outcome"] == "applied" and done["kind"] is None
    assert done["files"] == ["eval/.archkeel.json"]
    assert done["revision"] != first and done["revision"] == _revision(repository, capsys)
    after = _files(repository)
    assert set(after) == set(before), "no file is created: there is no lock file"
    assert {name for name in after if after[name] != before[name]} == {"eval/.archkeel.json"}
    assert done["authorized"] is False, "an edit authorizes nothing"


def test_a_refusal_means_that_nothing_was_written_and_stale_gives_the_current_revision(
    repository: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    first = _revision(repository, capsys)
    one = {"op": "add_responsibility", "component": "eval", "text": "One."}
    _edit(repository, capsys, first, one)
    moved = _files(repository)
    current = _revision(repository, capsys)
    two = {"op": "add_responsibility", "component": "eval", "text": "Two."}
    code, stale = _edit(repository, capsys, first, two)
    assert (code, stale["outcome"], stale["kind"]) == (1, "refused", "stale"), stale
    assert stale["revision"] == current, "the revision field holds a revision"
    assert stale["files"] == []
    ghost = {"component": "eval", "rationale": "Ask.", "through": ["verdicts.ghost"]}
    invalid = {"op": "add_grant", "component": "app", "grant": ghost}
    code, refused = _edit(repository, capsys, current, invalid)
    assert (code, refused["outcome"], refused["kind"]) == (1, "refused", "invalid"), refused
    escape = {"op": "add_component", "directory": "../outside", "id": "x", "responsibilities": []}
    code, refused = _edit(repository, capsys, current, escape)
    assert (code, refused["outcome"], refused["kind"]) == (1, "refused", "unsafe"), refused
    assert refused["authorized"] is False
    assert _files(repository) == moved


def test_two_edits_from_one_revision_apply_exactly_once(
    repository: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    revision = _revision(repository, capsys)
    barrier = threading.Barrier(2)

    def send(text: str) -> int:
        barrier.wait()
        edit = {"op": "add_responsibility", "component": "eval", "text": text}
        argv = ["edit", "--root", str(repository), "--expected-revision", revision]
        return core_contract.run([*argv, "--edit", json.dumps(edit)])

    with ThreadPoolExecutor(2) as pool:
        codes = list(pool.map(send, ["Writer one.", "Writer two."]))
    answers = [json.loads(line) for line in capsys.readouterr().out.splitlines()]
    assert sorted(codes) == [0, 1], answers
    assert sorted(answer["outcome"] for answer in answers) == ["applied", "refused"], answers
    assert [a["kind"] for a in answers if a["outcome"] == "refused"] == ["stale"]
    written = (repository / "eval" / ".archkeel.json").read_text(encoding="utf-8")
    assert written.count("Writer ") == 1


def _answer(**fields: object) -> bytes:
    return json.dumps({"schema_version": "archkeel-core-edit-1", **fields}).encode()


def _canned(monkeypatch: pytest.MonkeyPatch, raw: bytes, status: int = 0) -> None:
    """Feed the shell parser a canned answer of the Core: these tests cover the shell only."""
    monkeypatch.setattr(core_contract, "confirm", lambda _: None)
    monkeypatch.setattr(core_contract, "exchange", lambda *_a, **_k: (raw, status))


def test_refusal_classes_and_write_classes_map_to_distinct_outcomes_and_exit_codes(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    for kind in Refusal:
        raw = _answer(outcome="refused", kind=kind.value, files=[], message="text")
        _canned(monkeypatch, raw)
        result = core_contract.apply_edit(tmp_path, Path("core"), "r", {"op": "x"})
        assert (result.outcome, result.kind, result.exit_code()) == (Outcome.REFUSED, kind, 1)
    for kind in AfterWrite:
        raw = _answer(
            outcome="failed_after_write", kind=kind.value, files=["a/.archkeel.json"], message="m"
        )
        _canned(monkeypatch, raw)
        result = core_contract.apply_edit(tmp_path, Path("core"), "r", {"op": "x"})
        assert result.outcome is Outcome.FAILED_AFTER_WRITE and result.kind is kind
        assert result.files == ("a/.archkeel.json",) and result.exit_code() == 3
        assert result.as_json()["authorized"] is False


MALFORMED = {
    "missing field": _answer(outcome="refused", files=[]),
    "unknown class": _answer(outcome="refused", kind="allowed", files=[], message="m"),
    "refusal class on a write failure": _answer(
        outcome="failed_after_write", kind="stale", files=[]
    ),
    "applied without a revision": _answer(outcome="applied", files=["a"]),
    "unknown field": _answer(outcome="applied", revision="r", files=["a"], extra=1),
    "not json": b"{not json",
    "deep json": b"[" * 100000 + b"]" * 100000,
    "another version": json.dumps({"schema_version": "x", "outcome": "applied"}).encode(),
}


@pytest.mark.parametrize("name", sorted(MALFORMED))
def test_a_malformed_answer_says_that_a_write_may_have_happened(
    name: str,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    _canned(monkeypatch, MALFORMED[name])
    with pytest.raises(AnswerUnreadable):
        core_contract.apply_edit(tmp_path, Path("core"), "r", {"op": "x"})
    monkeypatch.setattr(core_contract, "locate_core", lambda: Path("core"))
    argv = ["edit", "--root", str(tmp_path), "--expected-revision", "r", "--edit", '{"op": "x"}']
    code = core_contract.run(argv)
    shown = json.loads(capsys.readouterr().out)
    assert code == 3, "a write may have happened: not exit 2"
    assert shown["outcome"] == "could_not_read_answer"
    assert "a write may have happened" in shown["message"]


def test_a_request_that_ends_without_an_answer_is_exit_3_and_input_errors_are_exit_2(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    _canned(monkeypatch, b"", status=1)
    monkeypatch.setattr(core_contract, "locate_core", lambda: Path("core"))
    base = ["edit", "--root", str(tmp_path), "--expected-revision", "r"]
    assert core_contract.run([*base, "--edit", '{"op": "x"}']) == 3
    assert json.loads(capsys.readouterr().out)["outcome"] == "could_not_read_answer"
    assert core_contract.run([*base, "--edit", "{not json"]) == 2
    assert json.loads(capsys.readouterr().out)["outcome"] == "could_not_run"
    big = tmp_path / "edit.json"
    big.write_text(
        json.dumps({"op": "add_responsibility", "text": "x" * (core_contract.MAX_EDIT_BYTES)})
    )
    assert core_contract.run([*base, "--edit-file", str(big)]) == 2
    shown = json.loads(capsys.readouterr().out)
    assert shown["outcome"] == "could_not_run" and "over" in shown["message"]
    with pytest.raises(EditTooLarge):
        core_contract.apply_edit(
            tmp_path, Path("core"), "r", {"text": "x" * core_contract.MAX_EDIT_BYTES}
        )


def test_the_revision_read_names_why_it_failed(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    def read(document: dict[str, object]) -> str:
        _canned(monkeypatch, json.dumps(document).encode())
        return core_contract.read_revision(tmp_path, Path("core"))

    with pytest.raises(RevisionUnavailable) as refused:
        read({"outcome": "refused", "issues": [{"kind": "missing_root"}]})
    assert refused.value.reason is RevisionReason.CORE_REFUSED_THE_CONTRACT
    with pytest.raises(RevisionUnavailable) as other:
        read({"outcome": "completed", "contract_schema": "archkeel-contract-5"})
    assert other.value.reason is RevisionReason.NOT_MARKER_6
    with pytest.raises(RevisionUnavailable) as none:
        read({"outcome": "completed", "contract_schema": "archkeel-contract-6"})
    assert none.value.reason is RevisionReason.NO_DOCUMENT_REVISION
    assert (
        read(
            {
                "outcome": "completed",
                "contract_schema": "archkeel-contract-6",
                "document_revision": "r",
            }
        )
        == "r"
    )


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
    description = " ".join((server.tools["contract_edit"].__doc__ or "").split())
    assert (
        "writes DRAFT intent; authorization is the protected Git review of the revision"
        in description
    )
    assert "failed_after_write" in description and "not refreshed" in description
    revision = server.tools["contract_revision"]()["revision"]  # type: ignore[index, operator]
    edit = {"op": "add_responsibility", "component": "eval", "text": "By an agent."}
    answer = server.tools["contract_edit"](revision, edit)  # type: ignore[operator]
    assert answer["outcome"] == "applied" and answer["authorized"] is False  # type: ignore[index]
    assert answer["pinned_snapshot_refreshed"] is False  # type: ignore[index]
    assert "protected Git review" in str(answer["authorization"])  # type: ignore[index]
    with pytest.raises(EditTooLarge):
        server.tools["contract_edit"](revision, {"text": "x" * core_contract.MAX_EDIT_BYTES})  # type: ignore[operator]
