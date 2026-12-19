# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""An unknown filter is refused, and one page of the generic query stays byte-bounded."""

import json
import sqlite3
from pathlib import Path

import pytest
from mcp_support import _git, make_repo

from archkeel.explorer.publish.current_store import publish_rust_store
from archkeel.explorer.query.dispatch import query
from archkeel.explorer.records.filters import require_component, require_rule, require_window_cursor
from archkeel.explorer.records.pages import ANSWER_BYTES, fit_page
from archkeel.explorer.records.rows import has_table
from archkeel.explorer.verification.rule_causes import with_causes
from archkeel.explorer.verification.window_guidance import PAGE_GUIDANCE, guided

MODULES = 60


def _snapshot(tmp_path: Path, release_core: Path) -> Path:
    root = tmp_path / "repo"
    make_repo(root)
    source = root / "src" / "app" / "many.py"
    source.write_text("\n".join(f"def module_{n}_{'x' * 1500}(): pass" for n in range(MODULES)))
    _git(root, "add", ".")
    _git(root, "commit", "-qm", "add modules")
    path, _, _ = publish_rust_store(
        root,
        release_core,
        {
            "protocol": "archkeel-core-scan-2",
            "mode": "verification",
            "root": str(root),
            "config": "archkeel.toml",
            "explorer": True,
        },
        cache=tmp_path / "cache",
    )
    return path


def test_search_page_stays_within_the_answer_bound_and_pages_everything(
    tmp_path: Path, release_core: Path
) -> None:
    snapshot = _snapshot(tmp_path, release_core)
    found: set[str] = set()
    cursor = ""
    while True:
        page = query(snapshot, tmp_path / "repo", "search", {"text": "module_", "cursor": cursor})
        assert len(json.dumps(page["items"]).encode()) <= ANSWER_BYTES
        found |= {item["id"] for item in page["items"]}
        cursor = page["next_cursor"] or ""
        if not cursor:
            break
    assert len(found) == MODULES


def test_snapshot_table_requires_a_table_not_an_index() -> None:
    with sqlite3.connect(":memory:") as db:
        db.execute("CREATE TABLE element(id TEXT)")
        db.execute("CREATE INDEX frame ON element(id)")
        assert has_table(db, "element")
        assert not has_table(db, "frame")


def test_search_accepts_http_and_mcp_limits_and_rejects_malformed_arguments(
    tmp_path: Path, release_core: Path
) -> None:
    snapshot = _snapshot(tmp_path, release_core)
    args = {"text": "module_"}
    page = query(snapshot, tmp_path / "repo", "search", args | {"limit": 1})
    assert len(page["items"]) == 1
    assert query(snapshot, tmp_path / "repo", "search", args | {"limit": "1"}) == page
    for limit in (True, "١", "0", "201", " 1"):
        with pytest.raises(ValueError, match="invalid limit"):
            query(snapshot, tmp_path / "repo", "search", args | {"limit": limit})
    for cursor in (None, "x" * 4097):
        with pytest.raises(ValueError, match="invalid cursor"):
            query(snapshot, tmp_path / "repo", "search", args | {"cursor": cursor})


def test_unknown_component_and_rule_are_refused_not_answered_empty() -> None:
    db = sqlite3.connect(":memory:")
    db.execute("CREATE TABLE element(id TEXT)")
    db.execute("CREATE TABLE rule_verdict(id TEXT)")
    db.execute("INSERT INTO element VALUES ('component:core')")
    db.execute("INSERT INTO rule_verdict VALUES ('R1')")
    require_component(db, "")
    require_component(db, "core")
    require_rule(db, "R1")
    with pytest.raises(ValueError, match="unknown component: nope"):
        require_component(db, "nope")
    with pytest.raises(ValueError, match="unknown rule: NOPE"):
        require_rule(db, "NOPE")


@pytest.mark.parametrize("cursor", ["garbage", "[1,2]", '["a"]', '{"a":"b"}'])
def test_windows_refuse_a_cursor_that_no_page_returned(cursor: str) -> None:
    with pytest.raises(ValueError, match="invalid cursor"):
        require_window_cursor(cursor)
    require_window_cursor("")
    require_window_cursor('["R","UNKNOWN-1"]')


def _frame() -> dict[str, object]:
    return {
        "rules": {"CE-REQUIRES": ["complete_requires", "UNKNOWN"], "OK": ["x", "PASS"]},
        "rule_windows": {
            "CE-REQUIRES": {"count": 1, "ids": ["W1"]},
            "OK": {"count": 1, "ids": ["W1"]},
        },
    }


def _item(**window: object) -> dict[str, object]:
    base = {
        "id": "W1",
        "window_kind": "python_runtime",
        "runtime_site": {"path": "a.py", "caller": "f", "witness": {}},
    }
    return {"rule": "WINDOWS-ACCEPTED", "window": base | window}


def test_window_guidance_names_both_options_and_never_closes_the_window() -> None:
    [item] = guided([_item()], _frame())
    guidance = item["guidance"]
    assert item["window"] == _item()["window"]
    assert guidance["state"] == "open"
    assert guidance["also_holds_rules"] == ["CE-REQUIRES"]
    assert set(PAGE_GUIDANCE) == {"door", "approve", "agent_limit"}
    assert "cannot approve" in PAGE_GUIDANCE["agent_limit"]
    draft = guidance["approval_draft"]
    assert draft["status"] == "proposal_only"
    assert draft["rationale"] is None and draft["entry_digest"] is None


def test_window_guidance_explains_a_rejected_approval_without_a_draft() -> None:
    rejected = [{"approval_id": "WINDOW-X", "reason": "human_authorization_missing"}]
    [item] = guided([_item(rejected_approvals=rejected)], _frame())
    guidance = item["guidance"]
    assert "approval_draft" not in guidance
    [existing] = guidance["existing_approvals"]
    assert existing["approval_id"] == "WINDOW-X"
    assert "independent human review" in existing["meaning"]


def test_rule_cause_is_read_from_the_published_verdict() -> None:
    db = sqlite3.connect(":memory:")
    db.execute(
        "CREATE TABLE rule_verdict(id TEXT PRIMARY KEY, kind TEXT NOT NULL, status TEXT NOT NULL, "
        "reason TEXT, why_undecided TEXT, fail_from_declared_reach_json TEXT, "
        "body_json TEXT NOT NULL)"
    )
    db.execute(
        "CREATE TABLE rule_hold(rule TEXT NOT NULL, seq INTEGER NOT NULL, cause TEXT NOT NULL, "
        "detail TEXT, gap_ids_json TEXT NOT NULL, gap_ids_total INTEGER NOT NULL, "
        "PRIMARY KEY (rule, seq))"
    )
    assert with_causes(db, [{"rule": "R"}]) == [{"rule": "R"}]
    db.execute(
        "INSERT INTO rule_verdict(id,kind,status,why_undecided,body_json) VALUES (?,?,?,?,?)",
        ("R", "REQUIRES", "UNKNOWN", "incomplete scope: 46 imports", "{}"),
    )
    db.executemany(
        "INSERT INTO rule_hold VALUES (?,?,?,?,?,?)",
        [("R", seq, "other", None, "[]", 0) for seq in range(7)],
    )
    [shown, plain] = with_causes(db, [{"rule": "R"}, {"rule": "PASS-RULE"}])
    assert shown["why_undecided"] == "incomplete scope: 46 imports"
    assert len(shown["holds"]) == 5 and shown["holds_total"] == 7
    assert plain == {"rule": "PASS-RULE"}


def test_budget_page_takes_the_most_items_that_fit() -> None:
    rendered: list[int] = []

    def render(shown: int) -> dict[str, object]:
        rendered.append(shown)
        return {"items": ["x" * 1000] * shown}

    page = fit_page(render, 200)
    assert len(rendered) == len(set(rendered))
    assert len(json.dumps(page).encode()) <= ANSWER_BYTES
    assert len(json.dumps(render(len(page["items"]) + 1)).encode()) > ANSWER_BYTES
    assert fit_page(render, 0) == {"items": []}


def test_an_approved_window_is_approved_with_no_draft_and_holds_no_rule() -> None:
    approval = {"premise_id": "P", "approved_by": "human", "pattern_id": "A"}
    [item] = guided([_item(approval=approval)], _frame())
    guidance = item["guidance"]
    assert guidance["state"] == "approved"
    assert guidance["also_holds_rules"] == []
    assert "approval_draft" not in guidance


def test_a_stale_approval_leaves_the_window_open_and_says_why() -> None:
    rejected = [{"approval_id": "A", "reason": "digest_changed"}]
    [item] = guided([_item(rejected_approvals=rejected)], _frame())
    guidance = item["guidance"]
    assert guidance["state"] == "open"
    assert "approval_draft" not in guidance
    assert "review it again" in guidance["existing_approvals"][0]["meaning"]


def test_a_hold_with_many_gap_ids_stays_bounded_and_reports_the_total() -> None:
    db = sqlite3.connect(":memory:")
    ids = [f"UNKNOWN-{n:016x}" for n in range(300)]
    db.execute(
        "CREATE TABLE rule_verdict(id TEXT PRIMARY KEY, kind TEXT NOT NULL, status TEXT NOT NULL, "
        "reason TEXT, why_undecided TEXT, fail_from_declared_reach_json TEXT, "
        "body_json TEXT NOT NULL)"
    )
    db.execute(
        "CREATE TABLE rule_hold(rule TEXT NOT NULL, seq INTEGER NOT NULL, cause TEXT NOT NULL, "
        "detail TEXT, gap_ids_json TEXT NOT NULL, gap_ids_total INTEGER NOT NULL, "
        "PRIMARY KEY (rule, seq))"
    )
    db.execute(
        "INSERT INTO rule_hold VALUES (?,?,?,?,?,?)",
        ("R", 0, "k", "r", json.dumps(ids), len(ids)),
    )
    [item] = with_causes(db, [{"rule": "R"}])
    [hold] = item["holds"]
    assert hold["gap_ids"] == ids[:5]
    assert hold["gap_ids_total"] == 300 and hold["gap_ids_truncated"] is True
    assert len(json.dumps(item).encode()) < ANSWER_BYTES // 8
