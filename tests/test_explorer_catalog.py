# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Review prompts have one source and only link to checks with matching kinds."""

import pytest

from archkeel.explorer_catalog import question_ids, question_kinds, read_catalog


def test_catalog_is_complete_and_the_cursor_is_bound_to_the_selection() -> None:
    first = read_catalog({"limit": 5}, "run")
    tail = read_catalog({"cursor": first["next_cursor"], "limit": 25}, "run")
    assert first["truncated"] and not tail["truncated"]
    assert [q["id"] for q in first["items"] + tail["items"]] == [f"Q{i:02}" for i in range(1, 25)]
    for snapshot, question in (("other", ""), ("run", "Q11")):
        with pytest.raises(ValueError, match="cursor"):
            read_catalog({"cursor": first["next_cursor"], "question": question}, snapshot)


def test_questions_link_to_published_kinds_and_agent_tools() -> None:
    assert "signature_conformity" in question_kinds("Q11")
    assert question_ids("no_component_cycles") == ["Q16"]
    assert question_kinds("Q02") == ()
    row = read_catalog({"question": "Q02"}, "run")["items"][0]
    assert row["view"] == "Compare" and "source" in row["tools"]
    assert "status" not in row
    with pytest.raises(ValueError, match="question"):
        read_catalog({"question": "Q00"}, "run")
