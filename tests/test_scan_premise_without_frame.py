# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The `unknowns` answer states the scan premise, and names a snapshot that has no frame."""

import json
import sqlite3
from pathlib import Path

from archkeel.explorer.verification.verdict import _scan_premise, read_unknowns


def _snapshot(*, frame: dict | None) -> sqlite3.Connection:
    db = sqlite3.connect(":memory:")
    db.execute(
        "CREATE TABLE verdict(status TEXT,exit_code INT,rules_violated INT,unknown INT,"
        "contract_digest TEXT)"
    )
    db.execute("INSERT INTO verdict VALUES ('PASS',0,0,0,NULL)")
    db.execute("CREATE TABLE gap(id TEXT PRIMARY KEY,kind TEXT,body TEXT)")
    db.execute(
        "INSERT INTO gap VALUES ('G-1','collection_gap',?)",
        (json.dumps({"scope": "scope", "rule": "R", "reason": "a gap", "where": "a.py:1"}),),
    )
    if frame is not None:
        db.execute("CREATE TABLE frame(document TEXT)")
        db.execute("INSERT INTO frame VALUES (?)", (json.dumps(frame),))
    return db


def _ask(db: sqlite3.Connection) -> dict:
    return read_unknowns(db, Path("."), {}, "snapshot", None)


def test_the_unknowns_answer_carries_the_premise_of_the_frame() -> None:
    answer = _ask(_snapshot(frame={"premise": "typescript_diagnostics: TS2322"}))
    assert answer["scope_premise"]["text"] == "typescript_diagnostics: TS2322"
    assert answer["scope_premise"]["frame"] is True
    assert len(answer["items"]) == 1


def test_the_unknowns_answer_of_a_snapshot_without_a_frame_still_answers_and_says_so() -> None:
    answer = _ask(_snapshot(frame=None))
    assert len(answer["items"]) == 1  # the recorded unknowns are still given
    premise = answer["scope_premise"]
    assert premise["text"] == "" and premise["frame"] is False
    # The same keys as with a frame: a consumer reads `text` in both cases.
    assert premise.keys() == _ask(_snapshot(frame={"premise": "x"}))["scope_premise"].keys()


def test_a_frame_without_a_premise_is_an_empty_premise_not_a_missing_frame() -> None:
    assert _scan_premise(_snapshot(frame={})) == ""
    assert _scan_premise(_snapshot(frame=None)) is None
