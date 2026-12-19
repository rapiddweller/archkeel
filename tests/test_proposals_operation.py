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
from dataclasses import fields
from pathlib import Path
from threading import Thread
from typing import Any, get_type_hints

import jsonschema
import pytest
from store_fixture import populate, publish_snapshot

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.explorer.http import server as core_explorer_http
from archkeel.explorer.publish.current_store import _call_check_identity
from archkeel.explorer.query import proposals as explorer_proposals
from archkeel.explorer.query.dispatch import query
from archkeel.explorer.query.proposals import (
    SIDECAR,
    OpenGap,
    ProposalsReply,
    ProposedGrant,
    ProposedOperation,
)
from archkeel.explorer.snapshot.store import SnapshotIdentity, open_snapshot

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
            db.execute("INSERT INTO declared_document VALUES ('.archkeel.json',NULL,'{}')")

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


def _probe_identity(project: ProjectRoot, core: Path, cache: Path) -> SnapshotIdentity:
    entry, _, _ = _call_check_identity(
        project, core, discovery=True, system=False, cache_root=cache, cached=False
    )
    return SnapshotIdentity(entry.git_head, entry.decision_key, entry.evidence_key)


def test_the_sidecar_is_not_an_input_of_the_snapshot_identity(
    tmp_path: Path, release_core: Path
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
    cache = tmp_path / "cache"
    before = _probe_identity(project, release_core, cache)
    (repo / SIDECAR).write_text(json.dumps(_sidecar()), encoding="utf-8")
    assert _probe_identity(project, release_core, cache) == before
    (repo / "b.rs").write_text("fn b() {}\n")
    assert _probe_identity(project, release_core, cache) != before


def test_only_the_sidecar_at_the_project_root_is_no_input_of_the_identity(
    tmp_path: Path, release_core: Path
) -> None:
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
    cache = tmp_path / "cache"
    before = _probe_identity(project, release_core, cache)
    (repo / "sub" / SIDECAR).write_text("{}", encoding="utf-8")
    assert _probe_identity(project, release_core, cache) != before
