# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The `unknowns` answer reads the scan premise only where a frame exists (AD-3420)."""

import json
import sqlite3

from archkeel.explorer_verdict import _scan_premise


def test_the_premise_of_a_snapshot_without_a_frame_is_empty_and_never_an_error() -> None:
    with sqlite3.connect(":memory:") as db:
        assert _scan_premise(db) == ""  # no frame table: a Target or a synthetic snapshot
        db.execute("CREATE TABLE frame(document TEXT)")
        assert _scan_premise(db) == ""  # no row
        db.execute("INSERT INTO frame VALUES (?)", (json.dumps({"premise": "a premise"}),))
        assert _scan_premise(db) == "a premise"
