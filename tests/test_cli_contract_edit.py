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

from archkeel.cli import contract
from archkeel.exchange import core_contract
from archkeel.exchange.core_contract import (
    APPLIED,
    COULD_NOT_RUN,
    FAILED_AFTER_WRITE,
    OUTCOMES,
    REFUSED,
    UNKNOWN_OUTCOME,
    AnswerUnreadable,
    Cause,
    EditTooLarge,
    RevisionReason,
    RevisionUnavailable,
)
from archkeel.explorer.mcp import server as explorer_mcp


def _node(identifier: str, **fields: object) -> dict[str, object]:
    return {
        "schema": "archkeel-contract-6",
        "id": identifier,
        "responsibilities": ["Own its directory."],
        **fields,
    }


@pytest.fixture
def repository(tmp_path: Path, core_binary: Path, monkeypatch: pytest.MonkeyPatch) -> Path:
    monkeypatch.setattr(contract, "locate_core", lambda: core_binary)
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
    assert contract.run(["revision", "--root", str(root)]) == 0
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
    code = contract.run(argv)
    return code, json.loads(capsys.readouterr().out)


def test_a_valid_edit_changes_exactly_one_file_and_moves_the_revision(
    repository: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    first = _revision(repository, capsys)
    before = _files(repository)
    edit = {"op": "add_responsibility", "component": "eval", "text": "Fold the results."}
    code, done = _edit(repository, capsys, first, edit)
    assert code == 0, done
    assert done["outcome"] == "applied" and done["cause"] is None
    assert done["files"] == ["eval/.archkeel.json"]
    assert done["revision"] != first and done["revision"] == _revision(repository, capsys)
    after = _files(repository)
    assert set(after) == set(before), "no file is created: there is no lock file"
    assert {name for name in after if after[name] != before[name]} == {"eval/.archkeel.json"}
    assert done["authorized"] is False, "an edit authorizes nothing"


def test_writer_grants_one_published_constant(
    repository: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    provider = repository / "eval/.archkeel.json"
    node = json.loads(provider.read_text(encoding="utf-8"))
    node["constants"] = [{"name": "LIMIT", "type": "integer", "binding": "archkeel_eval:LIMIT"}]
    provider.write_text(json.dumps(node), encoding="utf-8")
    grant = {
        "component": "eval",
        "rationale": "Read the limit.",
        "through": [],
        "constants": ["LIMIT"],
    }
    edit = {"op": "add_grant", "component": "app", "grant": grant}
    code, answer = _edit(repository, capsys, _revision(repository, capsys), edit)
    assert code == 0 and answer["outcome"] == "applied", answer
    assert answer["files"] == [".archkeel.json"] and answer["authorized"] is False
    root = json.loads((repository / ".archkeel.json").read_text(encoding="utf-8"))
    assert root["requires"] == [grant]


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
    assert (code, stale["outcome"], stale["cause"]) == (1, "refused", "stale"), stale
    assert stale["revision"] == current, "the revision field holds a revision"
    assert stale["files"] == []
    ghost = {"component": "eval", "rationale": "Ask.", "through": ["verdicts.ghost"]}
    invalid = {"op": "add_grant", "component": "app", "grant": ghost}
    code, refused = _edit(repository, capsys, current, invalid)
    assert (code, refused["outcome"], refused["cause"]) == (1, "refused", "invalid"), refused
    escape = {"op": "add_component", "directory": "../outside", "id": "x", "responsibilities": []}
    code, refused = _edit(repository, capsys, current, escape)
    assert (code, refused["outcome"], refused["cause"]) == (1, "refused", "unsafe"), refused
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
        return contract.run([*argv, "--edit", json.dumps(edit)])

    with ThreadPoolExecutor(2) as pool:
        codes = list(pool.map(send, ["Writer one.", "Writer two."]))
    answers = [json.loads(line) for line in capsys.readouterr().out.splitlines()]
    assert sorted(codes) == [0, 1], answers
    assert sorted(answer["outcome"] for answer in answers) == ["applied", "refused"], answers
    assert [a["cause"] for a in answers if a["outcome"] == "refused"] == ["stale"]
    written = (repository / "eval" / ".archkeel.json").read_text(encoding="utf-8")
    assert written.count("Writer ") == 1


def _answer(**fields: object) -> bytes:
    known = OUTCOMES.get(str(fields.get("outcome")))
    code = {"exit_code": known.exit_code} if known else {}
    return json.dumps({"schema_version": "archkeel-core-edit-2", **code, **fields}).encode()


def _canned(monkeypatch: pytest.MonkeyPatch, raw: bytes, status: int = 0) -> None:
    """Feed the shell parser a canned answer of the Core: these tests cover the shell only."""
    monkeypatch.setattr(core_contract, "confirm", lambda _: None)
    monkeypatch.setattr(core_contract, "exchange", lambda *_a, **_k: (raw, status))


def test_each_outcome_has_one_exit_code_and_a_cause_is_a_separate_field(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    for cause in Cause:
        raw = _answer(outcome="refused", cause=cause.value, files=[], message="text")
        _canned(monkeypatch, raw)
        result = core_contract.apply_edit(tmp_path, Path("core"), "r", {"op": "x"})
        assert (result.outcome, result.cause, result.exit_code()) == (REFUSED, cause, 1)
        assert result.as_json()["read_revision_before_retry"] is False
    for cause in (Cause.UNSAFE, Cause.STORE):
        raw = _answer(
            outcome="failed_after_write", cause=cause.value, files=["a/.archkeel.json"], message="m"
        )
        _canned(monkeypatch, raw)
        result = core_contract.apply_edit(tmp_path, Path("core"), "r", {"op": "x"})
        assert (result.outcome, result.cause) == (FAILED_AFTER_WRITE, cause)
        assert result.files == ("a/.archkeel.json",) and result.exit_code() == 3
        assert result.as_json()["read_revision_before_retry"] is True
        assert result.as_json()["authorized"] is False
    raw = _answer(outcome="could_not_run", cause="invalid", files=[], message="m")
    _canned(monkeypatch, raw)
    assert core_contract.apply_edit(tmp_path, Path("core"), "r", {}).exit_code() == 2
    assert UNKNOWN_OUTCOME.exit_code == 3 and UNKNOWN_OUTCOME.caller_side


MALFORMED = {
    "missing field": _answer(outcome="refused", files=[]),
    "files is required": _answer(outcome="refused", cause="stale"),
    "unknown cause": _answer(outcome="refused", cause="allowed", files=[], message="m"),
    "a refusal that names a file": _answer(outcome="refused", cause="stale", files=["a"]),
    "a refusal cause on a write failure": _answer(
        outcome="failed_after_write", cause="stale", files=["a"]
    ),
    "a failed write with no file": _answer(outcome="failed_after_write", cause="store", files=[]),
    "applied without a revision": _answer(outcome="applied", files=["a"]),
    "applied with a cause": _answer(outcome="applied", cause="stale", revision="r", files=["a"]),
    "the Core sends unknown_outcome": _answer(outcome="unknown_outcome", cause="store", files=[]),
    "exit_code true": b'{"schema_version": "archkeel-core-edit-2", "outcome": "refused", '
    b'"exit_code": true, "cause": "stale", "files": []}',
    "exit_code 1.0": b'{"schema_version": "archkeel-core-edit-2", "outcome": "refused", '
    b'"exit_code": 1.0, "cause": "stale", "files": []}',
    "unknown field": _answer(outcome="applied", revision="r", files=["a"], extra=1),
    "not json": b"{not json",
    "deep json": b"[" * 100000 + b"]" * 100000,
    "another version": json.dumps({"schema_version": "x", "outcome": "applied"}).encode(),
}


@pytest.mark.parametrize("name", sorted(MALFORMED))
def test_a_malformed_answer_is_an_unknown_outcome_with_exit_3(
    name: str,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    _canned(monkeypatch, MALFORMED[name])
    with pytest.raises(AnswerUnreadable):
        core_contract.apply_edit(tmp_path, Path("core"), "r", {"op": "x"})
    monkeypatch.setattr(contract, "locate_core", lambda: Path("core"))
    argv = ["edit", "--root", str(tmp_path), "--expected-revision", "r", "--edit", '{"op": "x"}']
    code = contract.run(argv)
    shown = json.loads(capsys.readouterr().out)
    assert code == 3, "a write may have happened: not exit 2"
    assert shown["outcome"] == "unknown_outcome"
    assert shown["read_revision_before_retry"] is True
    assert "a write may have happened" in shown["message"]


def test_a_request_that_ends_without_an_answer_is_exit_3_and_input_errors_are_exit_2(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    _canned(monkeypatch, b"", status=1)
    monkeypatch.setattr(contract, "locate_core", lambda: Path("core"))
    base = ["edit", "--root", str(tmp_path), "--expected-revision", "r"]
    assert contract.run([*base, "--edit", '{"op": "x"}']) == 3
    assert json.loads(capsys.readouterr().out)["outcome"] == "unknown_outcome"
    assert contract.run([*base, "--edit", "{not json"]) == 2
    assert json.loads(capsys.readouterr().out)["outcome"] == "could_not_run"
    big = tmp_path / "edit.json"
    big.write_text(json.dumps({"op": "x", "text": "x" * core_contract.MAX_EDIT_BYTES}))
    assert contract.run([*base, "--edit-file", str(big)]) == 2
    shown = json.loads(capsys.readouterr().out)
    assert shown["outcome"] == "could_not_run" and "over" in shown["message"]
    with pytest.raises(EditTooLarge):
        core_contract.apply_edit(
            tmp_path, Path("core"), "r", {"t": "x" * core_contract.MAX_EDIT_BYTES}
        )


def test_the_revision_read_names_why_it_failed_and_holds_no_grammar_knowledge(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    def read(document: dict[str, object]) -> str:
        _canned(monkeypatch, json.dumps(document).encode())
        revision = core_contract.read_tree(tmp_path, Path("core"))["revision"]
        assert isinstance(revision, str)
        return revision

    with pytest.raises(RevisionUnavailable) as refused:
        read({"outcome": "refused", "issues": [{"kind": "missing_root"}]})
    assert refused.value.reason is RevisionReason.CORE_REFUSED_THE_CONTRACT
    assert refused.value.issues == [{"kind": "missing_root"}]
    with pytest.raises(RevisionUnavailable) as none:
        read({"outcome": "completed", "contract_schema": "some-generation"})
    assert none.value.reason is RevisionReason.NO_DOCUMENT_REVISION
    assert "'some-generation'" in str(none.value), "the generation is the Core's word, not Python's"
    with pytest.raises(RevisionUnavailable) as cause:
        read({"outcome": "completed", "document_revision_error": "StoreAfterRead"})
    assert "StoreAfterRead" in str(cause.value), "the cause of the failed read is named"
    assert read({"outcome": "completed", "document_revision": "r"}) == "r"


def test_init_contract_creates_the_root_and_never_overwrites_or_writes_the_scan_configuration(
    tmp_path: Path,
    core_binary: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    monkeypatch.setattr(contract, "locate_core", lambda: core_binary)
    root = tmp_path / "fresh"
    root.mkdir()
    init = {"op": "init_contract", "id": "system", "responsibilities": ["Own the system."]}
    code, done = _edit(root, capsys, core_contract.INITIAL_REVISION, init)
    assert code == 0, done
    assert done["files"] == [".archkeel.json"]
    assert sorted(path.name for path in root.iterdir()) == [".archkeel.json"], "no archkeel.toml"
    assert json.loads((root / ".archkeel.json").read_text())["contract_mode"] == "structural"
    before = _files(root)
    code, again = _edit(root, capsys, core_contract.INITIAL_REVISION, init)
    assert (code, again["outcome"], again["cause"]) == (1, "refused", "exists"), again
    assert _files(root) == before


class _Server:
    def __init__(self) -> None:
        self.tools: dict[str, Callable[..., object]] = {}

    def tool(self, function: Callable[..., object]) -> None:
        self.tools[function.__name__] = function


def test_mcp_returns_the_typed_answer_for_every_outcome_and_never_authorizes(
    repository: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    from archkeel.exchange import core_binary as binary_module

    monkeypatch.setattr(binary_module, "locate_core", contract.locate_core)
    server = _Server()
    explorer_mcp._contract_tools(server, repository, mode="live_part")  # type: ignore[arg-type]
    description = " ".join((server.tools["contract_edit"].__doc__ or "").split())
    assert (
        "writes DRAFT intent; authorization is the protected Git review of the revision"
        in description
    )
    for word in (
        "failed_after_write",
        "unknown_outcome",
        "could_not_run",
        "not refreshed",
        "add_component",
        "add_interface",
        "add_grant",
        "module.path:Symbol",
        "interface.operation",
    ):
        assert word in description
    edit_tool: Callable[..., dict[str, object]] = server.tools["contract_edit"]  # type: ignore[assignment]
    revision = server.tools["contract_revision"]()["revision"]  # type: ignore[index, operator]
    edit = {"op": "add_responsibility", "component": "eval", "text": "By an agent."}
    answer = edit_tool(revision, edit)
    assert answer["outcome"] == "applied" and answer["authorized"] is False
    assert answer["pinned_snapshot_refreshed"] is False
    assert "protected Git review" in str(answer["authorization"])
    # No exception reaches the agent: the answer is returned, with its exit class.
    oversize = edit_tool(revision, {"text": "x" * core_contract.MAX_EDIT_BYTES})
    assert (oversize["outcome"], oversize["exit_code"]) == ("could_not_run", 2)
    assert oversize["authorized"] is False
    monkeypatch.setattr(core_contract, "exchange", lambda *_a, **_k: (b"{not json", 0))
    lost = edit_tool(revision, edit)
    assert (lost["outcome"], lost["exit_code"]) == ("unknown_outcome", 3)
    assert lost["read_revision_before_retry"] is True and lost["authorized"] is False


def test_the_shell_takes_every_outcome_from_the_generated_definition() -> None:
    # A Rust test ties the file to the enum: it fails when they differ.
    assert sorted(OUTCOMES) == sorted(
        ["applied", "refused", "could_not_run", "failed_after_write", "unknown_outcome"]
    )
    assert COULD_NOT_RUN.caller_side and UNKNOWN_OUTCOME.caller_side and not APPLIED.caller_side
    assert not UNKNOWN_OUTCOME.core_sends and COULD_NOT_RUN.core_sends


def test_mcp_revision_returns_the_typed_answer_for_a_failure(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    server = _Server()
    monkeypatch.setattr(
        contract,
        "locate_core",
        lambda: (_ for _ in ()).throw(core_contract.CoreError("no core")),
    )
    from archkeel.exchange import core_binary as binary_module

    monkeypatch.setattr(binary_module, "locate_core", contract.locate_core)
    explorer_mcp._contract_tools(server, tmp_path, mode="live_part")  # type: ignore[arg-type]
    shown = server.tools["contract_revision"]()
    assert (shown["outcome"], shown["exit_code"], shown["revision"]) == ("could_not_run", 2, None)
    monkeypatch.setattr(contract, "locate_core", lambda: Path("core"))
    monkeypatch.setattr(binary_module, "locate_core", contract.locate_core)
    server = _Server()
    explorer_mcp._contract_tools(server, tmp_path, mode="live_part")  # type: ignore[arg-type]
    monkeypatch.setattr(core_contract, "confirm", lambda _: None)
    monkeypatch.setattr(
        core_contract, "exchange", lambda *_a, **_k: (b'{"outcome": "refused", "issues": []}', 0)
    )
    refused = server.tools["contract_revision"]()
    assert refused["outcome"] == "could_not_run" and "core_refused_the_contract" in str(
        refused["message"]
    )


def test_any_other_exception_from_the_exchange_is_a_typed_answer(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr(core_contract, "confirm", lambda _: None)

    def boom(*_a: object, **_k: object) -> tuple[bytes, int]:
        raise MemoryError("odd")

    monkeypatch.setattr(core_contract, "exchange", boom)
    result = core_contract.run_edit(tmp_path, Path("core"), "r", {"op": "x"})
    assert result.outcome is UNKNOWN_OUTCOME and result.exit_code() == 3
    server = _Server()
    explorer_mcp._contract_tools(server, tmp_path, mode="live_part")  # type: ignore[arg-type]
    shown = server.tools["contract_revision"]()
    assert shown["outcome"] == "could_not_run" and shown["revision"] is None


def test_contract_arguments_parse_through_core_arguments(tmp_path: Path) -> None:
    from archkeel.cli.core_arguments import parse_contract

    revision = parse_contract(
        ["revision", "--root", str(tmp_path)],
        authorization=core_contract.AUTHORIZATION,
        outcome_table=core_contract.OUTCOME_TABLE,
    )
    assert (revision.action, revision.root, revision.edit, revision.edit_file) == (
        "revision",
        tmp_path,
        None,
        None,
    )
    edit_file = tmp_path / "edit.json"
    edited = parse_contract(
        [
            "edit",
            "--root",
            str(tmp_path),
            "--expected-revision",
            "rev-1",
            "--edit-file",
            str(edit_file),
        ],
        authorization=core_contract.AUTHORIZATION,
        outcome_table=core_contract.OUTCOME_TABLE,
    )
    assert (edited.action, edited.root, edited.expected_revision, edited.edit_file) == (
        "edit",
        tmp_path,
        "rev-1",
        edit_file,
    )
