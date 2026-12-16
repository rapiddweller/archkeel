# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The shell and Explorer read status words from the core."""

import pytest

from archkeel.exchange import core_schema
from archkeel.exchange.core_frame import RuleStatus, Status
from archkeel.exchange.core_json import CoreError
from archkeel.exchange.core_schema import frame_variants


def test_shell_statuses_match_the_core_schema() -> None:
    words = set(frame_variants("Conformity"))
    assert {status.value for status in Status} == words
    assert {status.value for status in RuleStatus} == words
    with pytest.raises(ValueError):
        Status("NOT_A_VERDICT")
    with pytest.raises(ValueError):
        RuleStatus("NOT_A_VERDICT")


@pytest.mark.parametrize("variants", [[], [{"const": ""}], [{"const": "X"}, {"const": "X"}], [{}]])
def test_shell_rejects_malformed_schema_variants(monkeypatch, variants) -> None:
    schema = {"$defs": {"Status": {"oneOf": variants}}}
    monkeypatch.setattr(core_schema, "_schema", lambda _: schema)
    with pytest.raises(CoreError):
        frame_variants("Status")
