# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A binding group must lead back to exactly its reported findings."""

from pathlib import Path

import pytest
from test_explorer_review_drilldown import _pub

from archkeel.explorer.query.dispatch import query
from archkeel.explorer.verification.finding import Basis, Finding, VerdictRows


def test_binding_groups_do_not_merge_absent_and_empty_bindings(tmp_path: Path) -> None:
    topology = {"version": 1, "components": [], "modules": [], "edges": []}
    findings = tuple(
        Finding(
            "R",
            "site",
            None,
            Basis.PROVEN,
            ("a", "b"),
            canonical={
                "id": f"V{i}",
                "source_component": "a",
                "target_component": "b",
                "cause": "denied",
                "observed_binding": binding,
            },
        )
        for i, binding in enumerate(("Model.graph", None, "", "Model.graph", "Model.contract"))
    )
    verdict = VerdictRows("FAIL", 1, 1, 0, None, {"R": "R"}, findings, (), {})
    snap = _pub(tmp_path, "groups.sqlite3", topology, verdict)
    args = {"group_by": "pair_binding", "limit": 1}
    with pytest.raises(ValueError, match="snapshot changed"):
        query(snap, tmp_path, "findings", {**args, "snapshot": "previous"})
    first = query(snap, tmp_path, "findings", args)
    assert first["total"] == 4 and first["total_findings"] == 5
    assert first["items"][0]["observed_binding"] == "Model.graph"
    cursor = first["next_cursor"]
    with pytest.raises(ValueError, match="cursor"):
        query(snap, tmp_path, "findings", {"group_by": "pair_cause", "cursor": cursor})
    rest = query(snap, tmp_path, "findings", {**args, "cursor": cursor, "limit": 10})
    assert not rest["truncated"]
    ids = set()
    for group in first["items"] + rest["items"]:
        detail = {"consumer": "a", "provider": "b", "cause": "denied", "match": "pair_binding"}
        if group["observed_binding"] is not None:
            detail["observed_binding"] = group["observed_binding"]
        rows = query(snap, tmp_path, "findings", detail)
        assert rows["total"] == group["count"]
        assert [row["id"] for row in rows["items"]] == group["sample_finding_ids"]
        assert all(row["observed_binding"] == group["observed_binding"] for row in rows["items"])
        ids.update(row["id"] for row in rows["items"])
    assert ids == {f"V{i}" for i in range(5)}
