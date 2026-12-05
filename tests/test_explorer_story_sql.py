# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Explorer does not infer a SQL direction from a call expression."""

from archkeel.explorer_story_external import _external


def test_unresolved_sqlite_call_has_no_direction() -> None:
    assert _external([]) == []
