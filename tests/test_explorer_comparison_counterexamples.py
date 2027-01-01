# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Regression and Mission §3 counterexample tests for `compare_verification`."""

from __future__ import annotations

import json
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


def _single_root_project(
    root: Path, rule: dict[str, object], provides: list[dict[str, object]]
) -> None:
    (root / "src/app").mkdir(parents=True)
    (root / "AD-1.md").write_text("# AD-1\n", encoding="utf-8")
    (root / "archkeel.toml").write_text(
        '[scan]\nlanguage = "python"\nroots = ["src"]\nnamespace = "app"\n',
        encoding="utf-8",
    )
    (root / ".archkeel.json").write_text(
        json.dumps(
            {
                "schema": "archkeel-contract-6",
                "id": "app",
                "decided_by": "architect",
                "responsibilities": ["Root."],
                "forbidden_responsibilities": ["None."],
                "provides": provides,
                "rules": [rule],
            }
        ),
        encoding="utf-8",
    )
    (root / "src/app/__init__.py").write_text("", encoding="utf-8")


def test_real_core_limit_value_change_stays_persisting_changed(
    tmp_path: Path, release_core: Path
) -> None:
    root = tmp_path / "limit-repo"
    rule: dict[str, object] = {
        "id": "FILE-SIZE",
        "kind": "limit",
        "metric": "physical_lines",
        "unit": "file",
        "max": 3,
        "source": {"include": ["src/**/*.py"]},
        "rationale": "Keep files short.",
        "decided_by": "architect",
        "provenance": ["AD-1.md"],
    }
    _single_root_project(root, rule, [])
    (root / "src/app/big.py").write_text("a = 1\nb = 2\nc = 3\nd = 4\n", encoding="utf-8")
    commit_tree(root)
    cache = tmp_path / "cache"
    before = current_store(
        ProjectRoot.of(root, None), release_core, discovery=False, cache=cache
    ).base_path
    (root / "src/app/big.py").write_text(
        "a = 1\nb = 2\nc = 3\nd = 4\ne = 5\nf = 6\n", encoding="utf-8"
    )
    after = current_store(
        ProjectRoot.of(root, None), release_core, discovery=False, cache=cache
    ).base_path
    answer = compare_verification(after, before)
    assert _count(answer, "moved") == 0
    assert _count(answer, "persisting") == 1
    assert answer["persisting_changed_count"] == 1
    example = _examples(answer, "persisting")[0]
    assert example["changed"] is True
    assert example["changed_fields"] == ["value"]
    assert example["previous_values"] == {"value": 4}
    assert example["current_values"] == {"value": 6}


def test_real_core_signature_shift_and_type_change_stays_persisting_changed(
    tmp_path: Path, release_core: Path
) -> None:
    root = tmp_path / "sig-repo"
    rule: dict[str, object] = {
        "id": "SIG-CHECK",
        "kind": "signature_conformity",
        "rationale": "Match declared signature.",
        "decided_by": "architect",
        "provenance": ["AD-1.md"],
    }
    provides: list[dict[str, object]] = [
        {
            "id": "api",
            "operations": [
                {
                    "name": "compute",
                    "binding": "app.svc:compute",
                    "signature": {"parameters": [], "returns": "integer"},
                }
            ],
        }
    ]
    _single_root_project(root, rule, provides)
    (root / "src/app/svc.py").write_text("def compute() -> str:\n    return 'x'\n")
    commit_tree(root)
    cache = tmp_path / "cache"
    before = current_store(
        ProjectRoot.of(root, None), release_core, discovery=False, cache=cache
    ).base_path
    (root / "src/app/svc.py").write_text("# shifted\ndef compute() -> bool:\n    return True\n")
    after = current_store(
        ProjectRoot.of(root, None), release_core, discovery=False, cache=cache
    ).base_path
    answer = compare_verification(after, before)
    assert _count(answer, "moved") == 0
    assert _count(answer, "persisting") == 1
    assert answer["persisting_changed_count"] == 1
    example = _examples(answer, "persisting")[0]
    assert example["changed_fields"] == ["evidence", "locations", "target"]


def test_rule_hold_isolation_and_multi_evidence_and_pagination(
    tmp_path: Path, native_schema: str
) -> None:
    rev = {"contract_revision": "rev-same"}
    r1_old = _rich_finding("r1-o", 5, path="a.py", binding="x") | {"rule": "R1"}
    r2_old = _rich_finding("r2-o", 5, path="b.py", binding="y") | {"rule": "R2"}
    h_old = _snapshot(
        tmp_path / "h-old.sqlite",
        native_schema,
        ["r1-o", "r2-o"],
        revision=rev,
        findings=[r1_old, r2_old],
    )
    h_new = _snapshot(tmp_path / "h-new.sqlite", native_schema, [], revision=rev, findings=[])
    with sqlite3.connect(h_new) as db:
        db.execute(
            "INSERT INTO rule_hold VALUES ('R1', 0, 'unmeasured', 'detail', '[\"GAP-1\"]', 1)"
        )
    hr = compare_verification(h_new, h_old)
    assert hr["unmatched_old_count"] == 1
    assert _count(hr, "ambiguous_matches") == 1
    assert _examples(hr, "ambiguous_matches")[0]["rule"] == "R1"
    assert _examples(hr, "ambiguous_matches")[0]["reason"] == "rule_hold_changed"

    # Multi-evidence moved finding preserves both evidence lists and respects 16 KiB paging.
    ids_o = [f"o-{i}" for i in range(12)]
    ids_n = [f"n-{i}" for i in range(12)]
    fo = [
        _rich_finding(fid, 10 + i, path=f"m{i}.py", binding=f"b{i}")
        | {"evidence": [f"EV-o{i}a", f"EV-o{i}b"]}
        for i, fid in enumerate(ids_o)
    ]
    fn = [
        _rich_finding(fid, 20 + i, path=f"m{i}.py", binding=f"b{i}")
        | {"evidence": [f"EV-n{i}a", f"EV-n{i}b"]}
        for i, fid in enumerate(ids_n)
    ]
    elems_o = [("function", f"m{i}.f", f"m{i}.py", 8 + i, 15 + i) for i in range(12)]
    elems_n = [("function", f"m{i}.f", f"m{i}.py", 18 + i, 25 + i) for i in range(12)]
    p_o = _snapshot(
        tmp_path / "p-o.sqlite", native_schema, ids_o, revision=rev, findings=fo, elements=elems_o
    )
    p_n = _snapshot(
        tmp_path / "p-n.sqlite", native_schema, ids_n, revision=rev, findings=fn, elements=elems_n
    )
    summary = compare_verification(p_n, p_o)
    assert len(json.dumps(summary).encode()) <= 16_384
    assert _count(summary, "moved") == 12
    assert 1 <= len(_examples(summary, "moved")) <= 5
    first_moved = _examples(summary, "moved")[0]
    assert len(first_moved["previous_evidence"]) == 2  # type: ignore[arg-type]
    assert len(first_moved["current_evidence"]) == 2  # type: ignore[arg-type]
    pg1 = compare_verification(p_n, p_o, group="moved", limit=5)
    pg2 = compare_verification(p_n, p_o, group="moved", limit=5, cursor=str(pg1["next_cursor"]))
    pg3 = compare_verification(p_n, p_o, group="moved", limit=5, cursor=str(pg2["next_cursor"]))
    assert [len(pg1["items"]), len(pg2["items"]), len(pg3["items"])] == [5, 5, 2]  # type: ignore[arg-type]
    assert pg3["next_cursor"] is None


def test_same_id_enclosing_symbol_change_and_multiplicity(
    tmp_path: Path, native_schema: str
) -> None:
    rev = {"contract_revision": "rev-same"}
    total_el = [("function", "app.billing.pay.total", "billing.py", 1, 6)]
    other_el = [("function", "app.billing.pay.other", "billing.py", 1, 6)]
    snap_a = _snapshot(
        tmp_path / "sym-a.sqlite",
        native_schema,
        ["VIO-same"],
        revision=rev,
        findings=[_rich_finding("VIO-same", 4, path="billing.py")],
        elements=total_el,
    )
    snap_b = _snapshot(
        tmp_path / "sym-b.sqlite",
        native_schema,
        ["VIO-same"],
        revision=rev,
        findings=[_rich_finding("VIO-same", 4, path="billing.py")],
        elements=other_el,
    )
    snap_missing = _snapshot(
        tmp_path / "sym-none.sqlite",
        native_schema,
        ["VIO-same"],
        revision=rev,
        findings=[_rich_finding("VIO-same", 4, path="billing.py")],
        elements=[],
    )

    # A -> B
    ab = compare_verification(snap_b, snap_a)
    assert ab["persisting_changed_count"] == 1
    ex_ab = _examples(ab, "persisting")[0]
    assert ex_ab["changed"] is True
    assert ex_ab["changed_fields"] == ["enclosing_symbol"]
    assert ex_ab["previous_values"] == {"enclosing_symbol": ["function:app.billing.pay.total"]}
    assert ex_ab["current_values"] == {"enclosing_symbol": ["function:app.billing.pay.other"]}

    # B -> A
    ba = compare_verification(snap_a, snap_b)
    assert ba["persisting_changed_count"] == 1
    ex_ba = _examples(ba, "persisting")[0]
    assert ex_ba["changed"] is True
    assert ex_ba["changed_fields"] == ["enclosing_symbol"]
    assert ex_ba["previous_values"] == {"enclosing_symbol": ["function:app.billing.pay.other"]}
    assert ex_ba["current_values"] == {"enclosing_symbol": ["function:app.billing.pay.total"]}

    # A -> A (unchanged control)
    aa = compare_verification(snap_a, snap_a)
    assert aa["persisting_changed_count"] == 0
    assert _examples(aa, "persisting")[0]["changed"] is False

    # One-sided missing enclosing symbol must NOT claim unchanged identity.
    a_miss = compare_verification(snap_missing, snap_a)
    assert a_miss["persisting_changed_count"] == 1
    ex_am = _examples(a_miss, "persisting")[0]
    assert ex_am["changed_fields"] == ["enclosing_symbol"]
    assert ex_am["previous_values"] == {"enclosing_symbol": ["function:app.billing.pay.total"]}
    assert ex_am["current_values"] == {"enclosing_symbol": None}

    miss_a = compare_verification(snap_a, snap_missing)
    assert miss_a["persisting_changed_count"] == 1
    ex_ma = _examples(miss_a, "persisting")[0]
    assert ex_ma["changed_fields"] == ["enclosing_symbol"]
    assert ex_ma["previous_values"] == {"enclosing_symbol": None}
    assert ex_ma["current_values"] == {"enclosing_symbol": ["function:app.billing.pay.total"]}

    # Multiplicity: total L4 -> other L4 (same ID) + total L7 (new ID).
    snap_multi = _snapshot(
        tmp_path / "sym-multi.sqlite",
        native_schema,
        ["VIO-same", "VIO-new"],
        revision=rev,
        findings=[
            _rich_finding("VIO-same", 4, path="billing.py"),
            _rich_finding("VIO-new", 7, path="billing.py"),
        ],
        elements=[
            ("function", "app.billing.pay.other", "billing.py", 1, 5),
            ("function", "app.billing.pay.total", "billing.py", 6, 10),
        ],
    )
    multi = compare_verification(snap_multi, snap_a)
    assert _count(multi, "newly_reported") == 1
    assert _examples(multi, "newly_reported")[0]["id"] == "VIO-new"
    assert multi["persisting_changed_count"] == 1
    ex_m = _examples(multi, "persisting")[0]
    assert ex_m["changed_fields"] == ["enclosing_symbol"]
    assert ex_m["previous_values"] == {"enclosing_symbol": ["function:app.billing.pay.total"]}
    assert ex_m["current_values"] == {"enclosing_symbol": ["function:app.billing.pay.other"]}


def test_gap2_excess_rows_in_shared_symbol_keep_none_uncertainty(
    tmp_path: Path, native_schema: str
) -> None:
    # 2 x a.f (lines 10, 20) vs (a.f line 10, None line 20): excess old row must pair with None.
    rev = {"contract_revision": "rev-same"}
    old = _snapshot(
        tmp_path / "ex-old.sqlite",
        native_schema,
        ["o10", "o20"],
        revision=rev,
        findings=[
            _rich_finding("o10", 10, path="a.py"),
            _rich_finding("o20", 20, path="a.py"),
        ],
        elements=[("function", "a.f", "a.py", 5, 25)],
    )
    new = _snapshot(
        tmp_path / "ex-new.sqlite",
        native_schema,
        ["n10", "n20"],
        revision=rev,
        findings=[
            _rich_finding("n10", 10, path="a.py"),
            _rich_finding("n20", 20, path="a.py"),
        ],
        elements=[("function", "a.f", "a.py", 5, 15)],
    )
    answer = compare_verification(new, old)
    assert _count(answer, "id_changed") == 1
    assert answer["unmatched_old_count"] == 0
    assert answer["unmatched_new_count"] == 0
    assert _count(answer, "ambiguous_matches") == 1
    amb = _examples(answer, "ambiguous_matches")[0]
    assert amb["reason"] == "missing_enclosing_symbol"
    assert amb["old_ids"] == ["o20"] and amb["new_ids"] == ["n20"]

    # Reverse direction: excess new row must also pair with old None row.
    rev_ans = compare_verification(old, new)
    assert _count(rev_ans, "id_changed") == 1
    assert rev_ans["unmatched_old_count"] == 0
    assert rev_ans["unmatched_new_count"] == 0
    assert _count(rev_ans, "ambiguous_matches") == 1
    rev_amb = _examples(rev_ans, "ambiguous_matches")[0]
    assert rev_amb["reason"] == "missing_enclosing_symbol"
    assert rev_amb["old_ids"] == ["n20"] and rev_amb["new_ids"] == ["o20"]

    # Unanchored shifted twin: a.f@10, a.f@20 vs a.f@11, None@21 -> single 2->2 ambiguous group.
    sh_old = _snapshot(
        tmp_path / "sh-old.sqlite",
        native_schema,
        ["o10", "o20"],
        revision=rev,
        findings=[_rich_finding("o10", 10, path="a.py"), _rich_finding("o20", 20, path="a.py")],
        elements=[("function", "a.f", "a.py", 5, 25)],
    )
    sh_new = _snapshot(
        tmp_path / "sh-new.sqlite",
        native_schema,
        ["n11", "n21"],
        revision=rev,
        findings=[_rich_finding("n11", 11, path="a.py"), _rich_finding("n21", 21, path="a.py")],
        elements=[("function", "a.f", "a.py", 6, 16)],
    )
    sh_ans = compare_verification(sh_new, sh_old)
    assert sh_ans["unmatched_old_count"] == 0 and sh_ans["unmatched_new_count"] == 0
    assert _count(sh_ans, "ambiguous_matches") == 1
    sh_amb = _examples(sh_ans, "ambiguous_matches")[0]
    assert sh_amb["reason"] == "ambiguous_multiplicity"
    assert sh_amb["old_ids"] == ["o10", "o20"] and sh_amb["new_ids"] == ["n21", "n11"]

    sh_rev = compare_verification(sh_old, sh_new)
    assert sh_rev["unmatched_old_count"] == 0 and sh_rev["unmatched_new_count"] == 0
    assert _count(sh_rev, "ambiguous_matches") == 1
    sh_rev_amb = _examples(sh_rev, "ambiguous_matches")[0]
    assert sh_rev_amb["reason"] == "ambiguous_multiplicity"
    assert sh_rev_amb["old_ids"] == ["n21", "n11"] and sh_rev_amb["new_ids"] == ["o10", "o20"]
