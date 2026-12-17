# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Review prompts have one source and only link to checks with matching kinds."""

import pytest

from archkeel.explorer.review.catalog import question_ids, question_kinds, read_catalog


def test_catalog_is_complete_and_the_cursor_is_bound_to_the_selection() -> None:
    first = read_catalog({"limit": 5}, "run")
    tail = read_catalog({"cursor": first["next_cursor"], "limit": 25}, "run")
    assert first["truncated"] and not tail["truncated"]
    assert [q["id"] for q in first["items"] + tail["items"]] == [f"Q{i:02}" for i in range(1, 25)]
    for snapshot, question in (("other", ""), ("run", "Q11")):
        with pytest.raises(ValueError, match="cursor"):
            read_catalog({"cursor": first["next_cursor"], "question": question}, snapshot)


def test_studio_can_load_all_review_methods_without_implying_a_verdict() -> None:
    catalog = read_catalog({"limit": 25}, "run")
    assert not catalog["truncated"]
    guide = {row["id"]: row for row in catalog["items"]}
    assert all(row["evidence"] and "status" not in row for row in guide.values())
    assert guide["Q16"]["method"] == "Deterministic check"
    assert guide["Q18"]["method"] == "Measurement"
    assert guide["Q18"]["kinds"] == []
    assert guide["Q02"]["method"] == "Review"
    assert guide["Q20"]["method"] == "Additional evidence"


def test_questions_link_to_published_kinds_and_agent_tools() -> None:
    assert "signature_conformity" in question_kinds("Q11")
    assert question_ids("no_component_cycles") == ["Q16"]
    assert question_kinds("Q02") == ()
    row = read_catalog({"question": "Q02"}, "run")["items"][0]
    assert row["view"] == "Explore" and "source" in row["tools"]
    assert "status" not in row
    with pytest.raises(ValueError, match="question"):
        read_catalog({"question": "Q00"}, "run")
