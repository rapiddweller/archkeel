# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Regression and Mission §3 counterexample tests for `compare_verification`."""

from __future__ import annotations

import sqlite3
from pathlib import Path

from corpus_support import commit_tree
from test_explorer_comparison import _rich_finding, _snapshot
from test_explorer_mcp_workflow import _make_live_repo

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.explorer.publish.current_store import current_store
from archkeel.explorer.query.comparison import compare_verification


def _count(answer: dict[str, object], key: str) -> int:
    group = answer[key]
    assert isinstance(group, dict)
    value = group["count"]
    assert isinstance(value, int)
    return value


def _examples(answer: dict[str, object], key: str) -> list[dict[str, object]]:
    group = answer[key]
    assert isinstance(group, dict)
    items = group["examples"]
    assert isinstance(items, list)
    return items


def test_gap2_sibling_none_symbol_does_not_poison_proven_symbol_match(
    tmp_path: Path, native_schema: str
) -> None:
    rev = {"contract_revision": "rev-same"}
    old = _snapshot(
        tmp_path / "g2-old.sqlite",
        native_schema,
        ["o-fn", "o-top"],
        revision=rev,
        findings=[
            _rich_finding("o-fn", 229, path="factory.py"),
            _rich_finding("o-top", 306, path="factory.py"),
        ],
        elements=[("function", "factory.validate", "factory.py", 220, 250)],
    )
    new = _snapshot(
        tmp_path / "g2-new.sqlite",
        native_schema,
        ["n-fn", "n-top"],
        revision=rev,
        findings=[
            _rich_finding("n-fn", 240, path="factory.py"),
            _rich_finding("n-top", 322, path="factory.py"),
        ],
        elements=[("function", "factory.validate", "factory.py", 231, 261)],
    )
    answer = compare_verification(new, old)
    assert _count(answer, "moved") == 1
    assert _examples(answer, "moved")[0]["previous_id"] == "o-fn"
    assert _examples(answer, "moved")[0]["current_id"] == "n-fn"
    assert _count(answer, "ambiguous_matches") == 1
    amb = _examples(answer, "ambiguous_matches")[0]
    assert amb["reason"] == "missing_enclosing_symbol"
    assert amb["old_ids"] == ["o-top"] and amb["new_ids"] == ["n-top"]


def test_gap2_counterexample_one_sided_symbol_still_pairs_with_none_anchor(
    tmp_path: Path, native_schema: str
) -> None:
    rev = {"contract_revision": "rev-same"}
    old = _snapshot(
        tmp_path / "g2c-old.sqlite",
        native_schema,
        ["o1"],
        revision=rev,
        findings=[_rich_finding("o1", 10, path="a.py")],
        elements=[("function", "a.total", "a.py", 8, 12)],
    )
    new = _snapshot(
        tmp_path / "g2c-new.sqlite",
        native_schema,
        ["n1"],
        revision=rev,
        findings=[_rich_finding("n1", 10, path="a.py")],
        elements=[],
    )
    answer = compare_verification(new, old)
    assert _count(answer, "moved") == 0
    assert answer["unmatched_old_count"] == 0
    assert answer["unmatched_new_count"] == 0
    assert _count(answer, "ambiguous_matches") == 1
    assert _examples(answer, "ambiguous_matches")[0]["reason"] == "missing_enclosing_symbol"


def test_gap5_both_missing_eval_build_fails_closed_as_engine_unknown(
    tmp_path: Path, native_schema: str
) -> None:
    rev = {"contract_revision": "rev-same"}
    old = _snapshot(
        tmp_path / "g5-old.sqlite",
        native_schema,
        ["old-1"],
        revision=rev,
        eval_build=None,
        findings=[_rich_finding("old-1", 6, path="a.py")],
        elements=[("function", "a.f", "a.py", 5, 10)],
    )
    new = _snapshot(
        tmp_path / "g5-new.sqlite",
        native_schema,
        ["new-1"],
        revision=rev,
        eval_build=None,
        findings=[_rich_finding("new-1", 7, path="a.py")],
        elements=[("function", "a.f", "a.py", 6, 11)],
    )
    answer = compare_verification(new, old)
    assert answer["engine_changed"] is None
    assert _count(answer, "moved") == 0
    assert _count(answer, "ambiguous_matches") == 1
    assert _examples(answer, "ambiguous_matches")[0]["reason"] == "engine_unknown"


def test_gap1_line_shifted_gap_stays_conservative_gaps_changed(
    tmp_path: Path, native_schema: str
) -> None:
    rev = {"contract_revision": "rev-same"}
    gap_old = [
        {
            "id": "GAP-1",
            "kind": "source_resolution_gap",
            "source": "a",
            "reason": "dynamic_import",
            "locations": [{"path": "a.py", "line": 10}],
        }
    ]
    gap_new = [
        {
            "id": "GAP-1",
            "kind": "source_resolution_gap",
            "source": "a",
            "reason": "dynamic_import",
            "locations": [{"path": "a.py", "line": 11}],
        }
    ]
    old = _snapshot(
        tmp_path / "g1-old.sqlite",
        native_schema,
        ["old-1"],
        revision=rev,
        gaps=gap_old,
        gaps_count=1,
        findings=[_rich_finding("old-1", 6, path="a.py")],
        elements=[("function", "a.f", "a.py", 5, 10)],
    )
    new = _snapshot(
        tmp_path / "g1-new.sqlite",
        native_schema,
        ["new-1"],
        revision=rev,
        gaps=gap_new,
        gaps_count=1,
        findings=[_rich_finding("new-1", 7, path="a.py")],
        elements=[("function", "a.f", "a.py", 6, 11)],
    )
    answer = compare_verification(new, old)
    assert answer["gaps_changed"] is True
    assert answer["coverage_changed"] is True
    assert _count(answer, "moved") == 0
    assert _count(answer, "ambiguous_matches") == 1
    assert "coverage_changed" in _examples(answer, "ambiguous_matches")[0]["reasons"]


def test_ce3_remove_six_add_two_reports_net_minus_four(tmp_path: Path, native_schema: str) -> None:
    rev = {"contract_revision": "rev-same"}
    old_ids = [f"o-{i}" for i in range(6)]
    new_ids = [f"n-{i}" for i in range(2)]
    old_findings = [
        _rich_finding(fid, 10 + i, path="a.py", binding=f"removed_{i}")
        for i, fid in enumerate(old_ids)
    ]
    new_findings = [
        _rich_finding(fid, 50 + i, path="b.py", binding=f"added_{i}")
        for i, fid in enumerate(new_ids)
    ]
    old = _snapshot(
        tmp_path / "ce3-old.sqlite",
        native_schema,
        old_ids,
        revision=rev,
        findings=old_findings,
    )
    new = _snapshot(
        tmp_path / "ce3-new.sqlite",
        native_schema,
        new_ids,
        revision=rev,
        findings=new_findings,
    )
    answer = compare_verification(new, old)
    assert _count(answer, "no_longer_reported") == 6
    assert _count(answer, "newly_reported") == 2
    assert answer["unmatched_old_count"] == 6
    assert answer["unmatched_new_count"] == 2
    assert answer["net_delta"] == -4

    # Under a changed contract revision, both sides move into ambiguous_summary without losing -4.
    changed_new = _snapshot(
        tmp_path / "ce3-rev.sqlite",
        native_schema,
        new_ids,
        revision={"contract_revision": "rev-other"},
        findings=new_findings,
    )
    rev_answer = compare_verification(changed_new, old)
    assert rev_answer["net_delta"] == -4
    assert rev_answer["unmatched_old_count"] == 0
    assert rev_answer["unmatched_new_count"] == 0
    amb_summary = rev_answer["ambiguous_summary"]
    assert isinstance(amb_summary, dict)
    assert amb_summary["old_only_findings"] == 6
    assert amb_summary["new_only_findings"] == 2


def test_gap3_uniform_shift_multiplicity_stays_ambiguous(
    tmp_path: Path, native_schema: str
) -> None:
    rev = {"contract_revision": "rev-same"}
    old = _snapshot(
        tmp_path / "g3-old.sqlite",
        native_schema,
        ["o1", "o2"],
        revision=rev,
        findings=[_rich_finding("o1", 10, path="a.py"), _rich_finding("o2", 20, path="a.py")],
        elements=[("function", "a.f", "a.py", 5, 30)],
    )
    new = _snapshot(
        tmp_path / "g3-new.sqlite",
        native_schema,
        ["n1", "n2"],
        revision=rev,
        findings=[_rich_finding("n1", 11, path="a.py"), _rich_finding("n2", 21, path="a.py")],
        elements=[("function", "a.f", "a.py", 6, 31)],
    )
    answer = compare_verification(new, old)
    assert _count(answer, "moved") == 0
    assert _count(answer, "ambiguous_matches") == 1
    assert _examples(answer, "ambiguous_matches")[0]["reason"] == "ambiguous_multiplicity"


def test_ce1_real_core_comment_before_violation_reports_moved_and_zero_net(
    tmp_path: Path, release_core: Path
) -> None:
    root = tmp_path / "repo"
    _make_live_repo(root, violated=True)
    (root / "src/app/a/__init__.py").write_text(
        "def run() -> int:\n    from app.b import value\n    return value()\n",
        encoding="utf-8",
    )
    commit_tree(root)
    cache = tmp_path / "cache"
    before = current_store(
        ProjectRoot.of(root, None), release_core, discovery=False, cache=cache
    ).base_path

    # Insert one comment line before the forbidden import inside `run()`.
    (root / "src/app/a/__init__.py").write_text(
        "# explanation comment\n"
        "def run() -> int:\n    from app.b import value\n    return value()\n",
        encoding="utf-8",
    )
    after = current_store(
        ProjectRoot.of(root, None), release_core, discovery=False, cache=cache
    ).base_path
    with sqlite3.connect(before) as bdb, sqlite3.connect(after) as adb:
        assert bdb.execute("SELECT count(*) FROM violation").fetchone()[0] == 1
        assert adb.execute("SELECT count(*) FROM violation").fetchone()[0] == 1
    answer = compare_verification(after, before)
    assert answer["status"] == "available"
    assert answer["net_delta"] == 0
    assert answer["unmatched_old_count"] == 0
    assert answer["unmatched_new_count"] == 0
    assert _count(answer, "moved") == 1
