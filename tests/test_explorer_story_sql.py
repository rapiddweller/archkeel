# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Explorer does not infer a SQL direction from a call expression."""

from archkeel.explorer.stories.external import external_claim_rows


def test_unresolved_sqlite_call_has_no_direction() -> None:
    assert external_claim_rows([]) == []
