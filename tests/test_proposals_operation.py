# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The operation `proposals` shows the sidecar of `archkeel init` as PROPOSED and nothing else.

The reply has one authority: `schema/studio-proposals.schema.json`. The Core never reads the
sidecar, and no proposal enters a `declared_*` table."""

import copy
import json
import os
import sqlite3
import subprocess
import tracemalloc
from collections.abc import Iterator
from dataclasses import fields
from http.client import HTTPConnection
from pathlib import Path
from threading import Thread
from typing import Any, get_type_hints

import jsonschema
import pytest

from archkeel import explorer_mcp, explorer_proposals
from archkeel.cli import core_explorer_http
from archkeel.cli.core_binding import ProjectRoot
from archkeel.cli.core_explorer_identity import _fingerprint, current_identity
from archkeel.explorer_proposals import (
    SIDECAR,
    OpenGap,
    ProposalsReply,
    ProposedGrant,
    ProposedOperation,
)
from archkeel.explorer_queries import populate, query
from archkeel.explorer_store import SnapshotIdentity, open_snapshot, publish_snapshot

SCHEMA = json.loads(
    (Path(__file__).parents[1] / "schema" / "studio-proposals.schema.json").read_text("utf-8")
)
VALIDATOR = jsonschema.Draft7Validator(SCHEMA)
IDENTITY = SnapshotIdentity("rev-1", "contract-1", "source-1")


def _sidecar(revision: str = "rev-1", source: str = "source-1") -> dict[str, Any]:
    return {
        "schema": "archkeel-draft-1",
        "snapshot": {
            "id": "snap",
            "revision": revision,
            "contract": "contract-1",
            "source": source,
        },
        "components": ["a", "b"],
        "proposed_grants": [
            {"status": "proposed", "consumer": "a", "provider": "b", "evidence": ["a.rs:3"]}
        ],
        "proposed_operations": [
            {"status": "proposed", "provider": "b", "binding": "m:run", "consumers": ["a"]}
        ],
        "needs_human_decision": ["decided_by", "grants"],
        "gaps": {"a": {"route_not_proven": ["b:thing"]}},
    }


def _contract_changed() -> dict[str, Any]:
    document = _sidecar()
    document["snapshot"]["contract"] = "another-instrument"
    return document


def _snapshot(tmp_path: Path, *, declared: bool = False) -> Path:
    topology = {
        "version": 1,
        "components": [{"id": "a", "name": "a", "parent": None}],
        "modules": [],
        "edges": [],
    }

    def build(db: sqlite3.Connection) -> None:
        populate(db, topology, tmp_path)
        if declared:
            db.execute("CREATE TABLE declared_document(path TEXT PRIMARY KEY,body TEXT NOT NULL)")
            db.execute("INSERT INTO declared_document VALUES ('.archkeel.json','{}')")
            db.execute("CREATE TABLE declared_hold(body TEXT NOT NULL)")

    path = tmp_path / "snapshot.sqlite3"
    publish_snapshot(path, IDENTITY, build, "UNKNOWN")
    return path


def _ask(
    tmp_path: Path, document: object | None, current: SnapshotIdentity | None = IDENTITY
) -> dict[str, Any]:
    if document is not None:
        (tmp_path / SIDECAR).write_text(
            document if isinstance(document, str) else json.dumps(document), encoding="utf-8"
        )
    reply = query(_snapshot(tmp_path), tmp_path, "proposals", {}, current=current)
    VALIDATOR.validate(reply)
    return reply


def test_a_sidecar_of_this_measurement_is_served_as_proposed(tmp_path: Path) -> None:
    reply = _ask(tmp_path, _sidecar(), current=IDENTITY)
    assert reply["status"] == "proposed" and reply["authority"] == "proposed"
    assert reply["reason"] is None
    assert [(g["consumer"], g["provider"], g["status"]) for g in reply["grants"]] == [
        ("a", "b", "proposed")
    ]
    assert [(o["binding"], o["status"]) for o in reply["operations"]] == [("m:run", "proposed")]
    assert reply["gaps"] == [
        {"component": "a", "cause": "route_not_proven", "subjects": ["b:thing"]}
    ]


def test_a_sidecar_of_another_measurement_is_refused_by_name(tmp_path: Path) -> None:
    reply = _ask(tmp_path, _sidecar(source="older-source"))
    assert (reply["status"], reply["reason"]) == ("refused", "identity_mismatch")
    assert reply["grants"] == reply["operations"] == reply["gaps"] == []
    assert reply["recorded"]["source"] == "older-source"
    assert _ask(tmp_path, _contract_changed())["reason"] == "identity_mismatch"
    assert _ask(tmp_path, _sidecar(revision="older"))["reason"] == "identity_mismatch"


def test_a_tree_that_changed_after_the_snapshot_refuses_the_sidecar(tmp_path: Path) -> None:
    changed = SnapshotIdentity("rev-1", "contract-1", "source-2")
    reply = _ask(tmp_path, _sidecar(), current=changed)
    assert (reply["status"], reply["reason"]) == ("refused", "tree_changed")
    assert reply["grants"] == []


def test_a_tree_that_cannot_be_measured_refuses_the_sidecar_by_name(tmp_path: Path) -> None:
    reply = _ask(tmp_path, _sidecar(), current=None)
    assert (reply["status"], reply["reason"]) == ("refused", "tree_unknown")
    assert reply["grants"] == reply["operations"] == reply["gaps"] == []
    # A missing sidecar stays an empty answer, whatever the tree.
    (tmp_path / SIDECAR).unlink()
    assert _ask(tmp_path, None, current=None)["status"] == "none"


def test_a_sidecar_over_the_limit_or_not_a_plain_file_is_refused_as_unreadable(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr(explorer_proposals, "_LIMIT", 64)
    reply = _ask(tmp_path, json.dumps(_sidecar()))
    assert (reply["status"], reply["reason"]) == ("refused", "unreadable")
    assert "larger than the limit" in reply["detail"]
    (tmp_path / SIDECAR).unlink()
    target = tmp_path / "elsewhere.json"
    target.write_text("{}")
    (tmp_path / SIDECAR).symlink_to(target)
    assert _ask(tmp_path, None)["reason"] == "unreadable"
    (tmp_path / SIDECAR).unlink()
    os.mkfifo(tmp_path / SIDECAR)
    answers: list[str] = []
    # A FIFO opened without O_NONBLOCK blocks for ever: the test fails by time, it does not hang.
    thread = Thread(target=lambda: answers.append(_ask(tmp_path, None)["reason"]), daemon=True)
    thread.start()
    thread.join(timeout=10)
    assert answers == ["unreadable"], "the read of a FIFO blocked"


def test_a_deeply_nested_sidecar_is_refused_as_invalid_and_does_not_raise(tmp_path: Path) -> None:
    (tmp_path / SIDECAR).write_text("[" * 200_000 + "]" * 200_000, encoding="utf-8")
    reply = query(_snapshot(tmp_path), tmp_path, "proposals", {}, current=IDENTITY)
    VALIDATOR.validate(reply)
    assert (reply["status"], reply["reason"]) == ("refused", "invalid")


def test_a_reply_larger_than_the_limit_is_refused(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    document = _sidecar()
    document["proposed_grants"] = document["proposed_grants"] * 40
    text = json.dumps(document)
    monkeypatch.setattr(explorer_proposals, "_LIMIT", len(text) + 1)
    reply = _ask(tmp_path, text)
    assert (reply["status"], reply["reason"]) == ("refused", "invalid")
    assert "larger than the limit" in reply["detail"]
    assert reply["grants"] == []


def test_the_limit_has_ten_times_the_room_of_the_real_sidecar() -> None:
    assert explorer_proposals._LIMIT == 2 << 20
    assert 213_057 * 9 < explorer_proposals._LIMIT < 213_057 * 10


def test_a_huge_sidecar_is_not_read_into_memory(tmp_path: Path) -> None:
    with (tmp_path / SIDECAR).open("wb") as sparse:
        sparse.truncate(512 << 20)
    tracemalloc.start()
    try:
        reply = _ask(tmp_path, None)
        peak = tracemalloc.get_traced_memory()[1]
    finally:
        tracemalloc.stop()
    assert (reply["status"], reply["reason"]) == ("refused", "unreadable")
    assert peak < 8 << 20


def test_a_sidecar_that_is_not_text_is_refused_as_invalid(tmp_path: Path) -> None:
    (tmp_path / SIDECAR).write_bytes(b"\xff\xfe{")
    reply = query(_snapshot(tmp_path), tmp_path, "proposals", {}, current=IDENTITY)
    VALIDATOR.validate(reply)
    assert (reply["status"], reply["reason"]) == ("refused", "invalid")


def test_a_missing_sidecar_is_an_empty_answer_and_no_error(tmp_path: Path) -> None:
    reply = _ask(tmp_path, None)
    assert reply["status"] == "none" and reply["reason"] is None
    assert reply["grants"] == reply["operations"] == reply["gaps"] == []


@pytest.mark.parametrize(
    "document",
    [
        "{not json",
        {"schema": "archkeel-contract-6"},
        {**_sidecar(), "proposed_grants": [{"consumer": 1}]},
        {**_sidecar(), "snapshot": "text"},
        [],
    ],
)
def test_a_sidecar_that_is_not_one_is_refused_as_invalid(tmp_path: Path, document: object) -> None:
    reply = _ask(tmp_path, document if isinstance(document, str) else json.dumps(document))
    assert (reply["status"], reply["reason"]) == ("refused", "invalid")
    assert reply["grants"] == []


def test_a_sidecar_that_is_not_a_regular_file_is_refused_as_unreadable(tmp_path: Path) -> None:
    (tmp_path / SIDECAR).mkdir()
    reply = _ask(tmp_path, None)
    assert (reply["status"], reply["reason"]) == ("refused", "unreadable")


def test_a_proposal_never_enters_a_declared_table_or_the_declared_overview(tmp_path: Path) -> None:
    (tmp_path / SIDECAR).write_text(json.dumps(_sidecar()), encoding="utf-8")
    path = _snapshot(tmp_path, declared=True)

    def tables() -> dict[str, list[tuple[Any, ...]]]:
        with open_snapshot(path) as db:
            names = [r[0] for r in db.execute("SELECT name FROM sqlite_schema WHERE type='table'")]
            return {n: [tuple(r) for r in db.execute(f"SELECT * FROM {n}")] for n in names}

    before = tables()
    reply = query(path, tmp_path, "proposals", {}, current=None)
    assert reply["status"] in {"proposed", "refused"}
    assert tables() == before
    declared = {name: rows for name, rows in before.items() if name.startswith("declared_")}
    assert declared and "proposed" not in json.dumps(declared)
    assert "m:run" not in json.dumps(declared)
    overview = query(path, tmp_path, "overview", {})
    assert "m:run" not in json.dumps(overview)


def test_the_reply_types_are_the_schema() -> None:
    hints = get_type_hints(ProposalsReply)
    assert set(hints) == set(SCHEMA["properties"])
    assert ProposalsReply.__required_keys__ == set(SCHEMA["required"])
    for name, row in (
        ("ProposedGrant", ProposedGrant),
        ("ProposedOperation", ProposedOperation),
        ("OpenGap", OpenGap),
    ):
        definition = SCHEMA["definitions"][name]
        assert set(get_type_hints(row)) == set(definition["properties"]), name
        assert row.__required_keys__ == set(definition["required"]), name
    # The recorded identity is the one identity type of the Shared Query, not a second one.
    recorded = SCHEMA["definitions"]["Recorded"]
    assert set(recorded["properties"]) == {f.name for f in fields(SnapshotIdentity)}
    assert set(recorded["required"]) == set(recorded["properties"])


def test_the_schema_refuses_a_reply_that_declares_a_proposal(tmp_path: Path) -> None:
    reply = _ask(tmp_path, _sidecar(), current=IDENTITY)
    for mutate in (
        lambda r: r["grants"][0].__setitem__("status", "declared"),
        lambda r: r.__setitem__("authority", "declared"),
        lambda r: r["grants"][0].__setitem__("decided_by", "architect"),
        lambda r: r.pop("authority"),
    ):
        broken = copy.deepcopy(reply)
        mutate(broken)
        assert list(VALIDATOR.iter_errors(broken)), broken


def test_the_operation_is_served_over_http() -> None:
    assert "proposals" in core_explorer_http._OPERATIONS


def test_the_sidecar_is_not_an_input_of_the_snapshot_identity(tmp_path: Path) -> None:
    repo = tmp_path / "repo"
    repo.mkdir()
    (repo / "a.rs").write_text("fn a() {}\n")
    for command in (
        ["init", "-q"],
        ["add", "."],
        ["-c", "user.name=t", "-c", "user.email=t@e.x", "commit", "-qm", "x"],
    ):
        subprocess.run(["git", *command], cwd=repo, check=True)
    project = ProjectRoot.of(repo, "archkeel.toml")
    before = _fingerprint(project, Path(__file__))[0]
    (repo / SIDECAR).write_text(json.dumps(_sidecar()), encoding="utf-8")
    assert _fingerprint(project, Path(__file__))[0] == before
    (repo / "b.rs").write_text("fn b() {}\n")
    assert _fingerprint(project, Path(__file__))[0] != before


def test_only_the_sidecar_at_the_project_root_is_no_input_of_the_identity(tmp_path: Path) -> None:
    """The exclusion is the exact root path, not the base name: a nested sidecar is an input."""
    repo = tmp_path / "repo"
    (repo / "sub").mkdir(parents=True)
    (repo / "a.rs").write_text("fn a() {}\n")
    for command in (
        ["init", "-q"],
        ["add", "."],
        ["-c", "user.name=t", "-c", "user.email=t@e.x", "commit", "-qm", "x"],
    ):
        subprocess.run(["git", *command], cwd=repo, check=True)
    project = ProjectRoot.of(repo, "archkeel.toml")
    before = _fingerprint(project, Path(__file__))[0]
    (repo / "sub" / SIDECAR).write_text("{}", encoding="utf-8")
    assert _fingerprint(project, Path(__file__))[0] != before


# --- the HTTP path: a stale sidecar is never served as current ------------------------------------


class _Served:
    """A real Explorer server on a repository with one commit and a sidecar of its identity."""

    def __init__(
        self, tmp_path: Path, monkeypatch: pytest.MonkeyPatch, *, fingerprint: bool
    ) -> None:
        assets = tmp_path / "assets"
        assets.mkdir()
        for route, (file, _) in core_explorer_http._ROUTES.items():
            (assets / file).parent.mkdir(parents=True, exist_ok=True)
            (assets / file).write_bytes(route.encode())
        (assets / "explorer-tokens.css").write_bytes(b"")
        monkeypatch.setattr(core_explorer_http, "_ASSETS", assets)
        self.repo = tmp_path / "repo"
        self.repo.mkdir()
        (self.repo / "a.rs").write_text("fn a() {}\n")
        (self.repo / ".archkeel.json").write_text(
            '{"schema": "archkeel-contract-6", "id": "r", "responsibilities": ["x"]}',
            encoding="utf-8",
        )
        for command in (
            ["init", "-q"],
            ["add", "."],
            ["-c", "user.name=t", "-c", "user.email=t@e.x", "commit", "-qm", "x"],
        ):
            subprocess.run(["git", *command], cwd=self.repo, check=True)
        self.project = ProjectRoot.of(self.repo, "archkeel.toml")
        self.identity = _fingerprint(self.project, Path(__file__))[0]
        document = _sidecar(self.identity.revision, self.identity.source)
        document["snapshot"]["contract"] = self.identity.contract
        (self.repo / SIDECAR).write_text(json.dumps(document), encoding="utf-8")
        topology = {"version": 1, "components": [], "modules": [], "edges": []}
        path = tmp_path / "http.sqlite3"
        publish_snapshot(
            path, self.identity, lambda db: populate(db, topology, self.repo), "UNKNOWN"
        )
        self.server = core_explorer_http._ExplorerServer(
            path,
            self.repo,
            0,
            None,
            (lambda: current_identity(self.project, Path(__file__))) if fingerprint else None,
        )
        Thread(target=self.server.serve_forever, daemon=True).start()

    def get(self) -> dict[str, Any]:
        connection = HTTPConnection("127.0.0.1", self.server.server_port, timeout=10)
        connection.request("GET", "/api/v1/proposals")
        response = connection.getresponse()
        assert response.status == 200
        reply = json.loads(response.read())
        VALIDATOR.validate(reply)
        return reply  # type: ignore[no-any-return]

    def close(self) -> None:
        self.server.shutdown()
        self.server.server_close()


@pytest.fixture
def served(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Iterator[_Served]:
    server = _Served(tmp_path, monkeypatch, fingerprint=True)
    yield server
    server.close()


def test_http_serves_the_sidecar_of_the_tree_as_proposed(served: _Served) -> None:
    reply = served.get()
    assert (reply["status"], reply["reason"]) == ("proposed", None)
    assert [g["status"] for g in reply["grants"]] == ["proposed"]


def test_http_refuses_the_sidecar_after_a_source_edit_without_a_new_scan(served: _Served) -> None:
    (served.repo / "a.rs").write_text("fn a() { /* edited */ }\n")
    reply = served.get()
    assert (reply["status"], reply["reason"]) == ("refused", "tree_changed")
    assert reply["grants"] == reply["operations"] == reply["gaps"] == []


def test_http_refuses_the_sidecar_after_a_contract_edit_without_a_new_scan(served: _Served) -> None:
    (served.repo / ".archkeel.json").write_text(
        '{"schema": "archkeel-contract-6"}', encoding="utf-8"
    )
    assert served.get()["reason"] == "tree_changed"


def test_http_refuses_the_sidecar_when_the_tree_cannot_be_measured(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    served = _Served(tmp_path, monkeypatch, fingerprint=False)
    try:
        assert served.get()["reason"] == "tree_unknown"
    finally:
        served.close()


# --- the same query over MCP ----------------------------------------------------------------------


def _mcp_tool(served: _Served, *, fingerprint: bool = True) -> Any:
    registered: dict[str, Any] = {}

    class Server:
        def tool(self, operation: Any) -> None:
            registered[operation.__name__] = operation

    current = (lambda: current_identity(served.project, Path(__file__))) if fingerprint else None
    explorer_mcp._verdict_tools(Server(), served.server.snapshot, served.repo, current)
    return registered["proposals"]


def test_mcp_answers_with_the_same_reply_as_http(served: _Served) -> None:
    answer = _mcp_tool(served)()
    VALIDATOR.validate(answer)
    assert answer == served.get()
    assert answer["status"] == "proposed"


def test_mcp_refuses_a_stale_sidecar_by_name_like_http(served: _Served) -> None:
    (served.repo / "a.rs").write_text("fn a() { /* edited */ }\n")
    answer = _mcp_tool(served)()
    assert (answer["status"], answer["reason"]) == ("refused", "tree_changed")
    assert answer == served.get()
    assert answer["grants"] == answer["operations"] == answer["gaps"] == []


def test_mcp_refuses_an_unknown_tree_by_name(served: _Served) -> None:
    answer = _mcp_tool(served, fingerprint=False)()
    assert (answer["status"], answer["reason"]) == ("refused", "tree_unknown")


def test_mcp_refuses_another_identity_invalid_and_unreadable_sidecars_by_name(
    served: _Served,
) -> None:
    tool = _mcp_tool(served)
    path = served.repo / SIDECAR
    document = json.loads(path.read_text())
    document["snapshot"]["source"] = "older"
    path.write_text(json.dumps(document))
    assert tool()["reason"] == "identity_mismatch"
    path.write_text("{not json")
    assert tool()["reason"] == "invalid"
    path.unlink()
    path.mkdir()
    assert tool()["reason"] == "unreadable"


def test_the_mcp_tool_and_the_schema_say_what_an_identity_match_means(served: _Served) -> None:
    sentence = "identity match only means the proposal belongs to this snapshot"
    assert sentence in " ".join((_mcp_tool(served).__doc__ or "").split())
    assert "matching identity means only that the proposal belongs to this snapshot" in " ".join(
        SCHEMA["description"].split()
    )
    assert "no authorization and no authentic measurement" in SCHEMA["description"]


def test_a_new_source_file_in_a_new_directory_changes_the_identity_and_the_sidecar_does_not(
    tmp_path: Path,
) -> None:
    repo = tmp_path / "repo"
    repo.mkdir()
    (repo / "a.rs").write_text("fn a() {}\n")
    for command in (
        ["init", "-q"],
        ["add", "."],
        ["-c", "user.name=t", "-c", "user.email=t@e.x", "commit", "-qm", "x"],
    ):
        subprocess.run(["git", *command], cwd=repo, check=True)
    project = ProjectRoot.of(repo, "archkeel.toml")
    before = _fingerprint(project, Path(__file__))[0]
    (repo / SIDECAR).write_text(json.dumps(_sidecar()), encoding="utf-8")
    assert _fingerprint(project, Path(__file__))[0] == before
    (repo / "newdir" / "deeper").mkdir(parents=True)
    (repo / "newdir" / "deeper" / "c.rs").write_text("fn c() {}\n")
    assert _fingerprint(project, Path(__file__))[0] != before
