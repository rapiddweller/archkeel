# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-1088: `make self-check` prints at most 40 lines from the system result."""

from __future__ import annotations

import json
import sys
from pathlib import Path
from typing import Any

import pytest
from core_support import ROOT

sys.path.insert(0, str(ROOT / "tools"))
import self_check_summary as tool  # noqa: E402

PLACE = {"path": "native/a/src/lib.rs", "line": 7}


def gap(cause: str, subject: str = "native.a") -> dict[str, Any]:
    return {"kind": "collection_gap", "subjects": [subject], "reason": cause, "evidence": ["EVD-1"]}


def frame(
    *,
    status: str,
    modules: int = 0,
    violations: int = 0,
    causes: int = 0,
    cycle_sizes: tuple[int, ...] = (),
    rules: dict[str, list[str]] | None = None,
) -> dict[str, Any]:
    names = [f"m{i}" for i in range(modules)]
    edges = [{"source": a, "target": b} for i, a in enumerate(names) for b in names[i + 1 :]]
    rows = [
        {"source": f"s{i}", "target": f"t{i}", "cause": "c", "evidence": ["EVD-1"]}
        for i in range(violations)
    ]
    return {
        "status": status,
        "rules": rules if rules is not None else {"R-ONE": ["forbidden_dependency", "PASS"]},
        "explained": {},
        "violations": {},
        "details": {"R-ONE": rows} if rows else {},
        "unknown_kinds": {},
        "locations": {"EVD-1": PLACE},
        "collection_gaps": [
            gap(f"cause {i}: detail") for i in range(causes) for _ in range(causes - i)
        ],
        "topology": {
            "modules": [{"name": name} for name in names],
            "edges": edges + [{"source": "m0", "target": "external-crate"}],
            "total": {"edges": len(edges) + 1},
        },
        "explain": {
            "cycles": {
                "R-CYCLES": {
                    "total": len(cycle_sizes),
                    "items": [{"members": ["x"] * size} for size in cycle_sizes],
                }
            }
        },
    }


def write(directory: Path, name: str, document: dict[str, Any]) -> None:
    path = directory / f"validation-{name}" / "result.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(document), encoding="utf-8")


def envelope(inner: dict[str, Any]) -> dict[str, Any]:
    return {"command": "report", "status": inner["status"], "exit_code": 2, "frame": inner}


def test_the_text_stays_within_40_lines_for_the_largest_input(tmp_path: Path) -> None:
    """Each group has a cap: 12 violations, 20 causes, 70 files at the limit, 5 cycles."""
    rules = {"R-ONE": ["forbidden_dependency", "FAIL"], "R-CYCLES": ["no_component_cycles", "FAIL"]}
    big = frame(
        status="FAIL",
        modules=12,
        violations=6,
        causes=20,
        cycle_sizes=(2, 3, 4, 5, 6),
        rules=rules,
    )
    big["system"] = {"parts": [{"id": "core", "status": "FAIL"}, {"id": "shell", "status": "FAIL"}]}
    files = {f"src/over{i}.py": 520 for i in range(6)}
    files |= {f"src/near{i}.py": 500 for i in range(70)}
    big["file_sizes"] = {"SHELL-FILE-SIZE": {"max_lines": 500, "lines": files, "unreadable": []}}
    big["details"]["SHELL-FILE-SIZE"] = [
        {"source": f"src/over{i}.py", "target": None, "evidence": []} for i in range(6)
    ]
    big["violations"]["SHELL-FILE-SIZE"] = 6
    write(tmp_path, "system", big)
    lines = tool.summary(tmp_path / tool.RESULT, 1, "x.log")
    assert len(lines) <= tool.MAX_LINES, "\n".join(lines)
    assert sum(line.startswith("  next:") for line in lines) == 5
    assert lines[0] == "self-check: system FAIL (exit 1) | core FAIL | shell FAIL"
    assert "violations: 12" in lines
    assert "  and 8 more" in lines  # 4 shown
    assert any(line.startswith("size (measured") and "6 files over it" in line for line in lines)
    assert any("70 files at 450 to 500 lines; 70 at 500: src/near0.py" in line for line in lines)
    assert any(" and 40 more" in line for line in lines)
    assert any("cycle: system R-CYCLES: 2 members" in line for line in lines)
    assert lines[-1] == "self-check gate exit 1; full output: x.log"


def test_the_counts_equal_the_counts_of_the_result_files(tmp_path: Path) -> None:
    inner = frame(status="UNKNOWN", causes=3, violations=2, modules=4)
    inner["explained"] = {"R-A": "w", "R-B": "w"}
    write(tmp_path, "system", inner)
    lines = tool.summary(tmp_path / tool.RESULT, 0, "x.log")
    assert "violations: 2" in lines
    assert "  2 x cause 1 (first: native/a/src/lib.rs:7)" in lines
    assert "  3 x cause 0 (first: native/a/src/lib.rs:7)" in lines
    total = len(inner["collection_gaps"])
    assert (
        f"unknown causes (measured, gaps per cause; top 3 of 3 causes, {total} gaps; 2 rules wait):"
        in lines
    )
    assert "  system fan-in: m3 3, m2 2, m1 1" in lines
    assert "  system fan-out: m0 3, m1 2, m2 1" in lines
    assert lines[0] == "self-check: system UNKNOWN (exit 3)"


def test_a_written_site_read_by_two_rules_counts_once(tmp_path: Path) -> None:
    inner = frame(status="FAIL")
    rows = [
        {"rule": rule, "blocker": "w", "evidence": evidence, "written_cause": cause}
        for rule in ("R1", "R2")
        for evidence, cause in (
            (["EVD-1"], "no_typeck"),
            (["EVD-2"], "no_typeck"),
            (["EVD-3"], "x"),
        )
    ]
    inner["explain"] = {"audit": {"total": 7, "pages": [[*rows, {"rule": "R1", "blocker": "w"}]]}}
    write(tmp_path, "system", inner)
    lines = tool.summary(tmp_path / tool.RESULT, 1, "x.log")
    assert (
        "unresolved written sites (measured, 3 distinct): no_typeck 2, x 1 (6 rule rows)" in lines
    )
    write(tmp_path, "system", frame(status="PASS"))
    found = tool.summary(tmp_path / tool.RESULT, 0, "x")
    assert "unresolved written sites (measured, 0 distinct): none (0 rule rows)" in found


def test_unlocated_written_sites_can_share_module_evidence() -> None:
    rows = [
        {"rule": "R", "id": site, "evidence": ["EVD-module"], "written_cause": "unlocated_span"}
        for site in ("SITE-1", "SITE-2")
    ]
    assert tool.written_sites({"system": {"explain": {"audit": {"pages": [rows]}}}}) == [
        "unresolved written sites (measured, 2 distinct): unlocated_span 2 (2 rule rows)"
    ]


def test_unattributed_written_cause_keeps_the_site_and_rule_counts() -> None:
    rows = [
        {"rule": "R1", "id": "S1", "evidence": ["E1"], "written_cause": "cause_not_recorded"},
        {"rule": "R2", "id": "S1", "evidence": ["E1"], "written_cause": "cause_not_recorded"},
        {"rule": "R1", "id": "S2", "evidence": ["E2"], "written_cause": "missing_compiler_binding"},
    ]
    assert tool.written_sites({"system": {"explain": {"audit": {"pages": [rows]}}}}) == [
        "unresolved written sites (measured, 2 distinct): cause_not_recorded 1, "
        "missing_compiler_binding 1 (3 rule rows)"
    ]


def test_one_written_site_with_two_causes_is_counted_once() -> None:
    rows = [
        {"rule": "R1", "id": "S1", "written_cause": "cause_not_recorded"},
        {"rule": "R2", "id": "S1", "written_cause": "missing_compiler_binding"},
    ]
    assert tool.written_sites({"system": {"explain": {"audit": {"pages": [rows]}}}}) == [
        "unresolved written sites (measured, 1 distinct): cause_not_recorded 1, "
        "missing_compiler_binding 1 (2 rule rows)"
    ]


def test_a_gap_without_subjects_keeps_its_cause_and_gate_result(tmp_path: Path) -> None:
    inner = frame(status="UNKNOWN")
    inner["collection_gaps"] = [
        {"kind": "collection_gap", "subjects": [], "reason": "no place", "evidence": []},
        {"kind": "collection_gap", "subjects": [], "reason": "has place", "evidence": ["EVD-1"]},
    ]
    write(tmp_path, "system", inner)
    lines = tool.summary(tmp_path / tool.RESULT, 1, "x.log")
    assert "  1 x no place (first: no subject)" in lines
    assert "  1 x has place (first: native/a/src/lib.rs:7)" in lines
    assert lines[-1] == "self-check gate exit 1; full output: x.log"


def test_a_file_over_the_limit_is_listed_and_a_file_at_the_limit_is_near() -> None:
    lines = tool.sizes(
        {
            "SHELL-FILE-SIZE": {
                "max_lines": 500,
                "unit": "file",
                "lines": {"src/clean.py": 3, "src/big.py": 520, "src/edge.py": 500},
                "unreadable": [],
            },
            "TOTAL": {
                "max_lines": 1000,
                "unit": "selection",
                "lines": {"src/elsewhere.py": 500},
                "unreadable": ["src/missing.py"],
            },
        },
        {"SHELL-FILE-SIZE": [{"source": "src/big.py"}], "TOTAL": [{"source": "src/elsewhere.py"}]},
        {"SHELL-FILE-SIZE": 1, "TOTAL": 1},
    )
    assert lines[0] == "size (measured, limit 500): 1 files over it"
    assert lines[1] == "  over: src/big.py (520 lines)"
    assert lines[2] == "  1 files at 450 to 500 lines; 1 at 500: src/edge.py"
    partial = tool.sizes(
        {
            "NATIVE-FILE-SIZE": {
                "max_lines": 500,
                "lines": {"native/core/src/edge.rs": 500},
                "unreadable": ["native/core/src/missing.rs"],
            }
        },
        {},
        {},
    )
    assert partial[0] == "size (measured, partial, limit 500): 0 files over it"
    assert partial[-1] == "  next: restore each missing source input."


def test_file_size_summary_uses_findings_and_marks_missing_findings_partial() -> None:
    inventory = {
        "SIZE": {
            "max_lines": 500,
            "lines": {"src/scoped.py": 150, "src/other.py": 600},
            "unreadable": [],
        }
    }
    lines = tool.sizes(inventory, {"SIZE": [{"source": "src/scoped.py"}]}, {"SIZE": 2})
    assert lines[0] == "size (measured, partial, limit 500): 1 files over it"
    assert lines[1] == "  over: src/scoped.py (150 lines)"
    assert not any("src/other.py" in line for line in lines)


def test_summary_uses_only_the_gate_output(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    monkeypatch.chdir(tmp_path)
    write(tmp_path / "test-artifacts", "system", frame(status="PASS"))
    args = ["--status", "1", "--log", "run.log", "--result", "current.json"]
    tool.main(args)
    assert "measurements unavailable" in capsys.readouterr().out
    Path("current.json").write_text(json.dumps(frame(status="FAIL", violations=2)))
    tool.main(args)
    assert "violations: 2" in capsys.readouterr().out


def test_unavailable_measurements_are_distinct_from_a_clean_scan(tmp_path: Path) -> None:
    path = tmp_path / tool.RESULT
    path.parent.mkdir()
    for payload in (None, "{", "{}", '{"refusal":{"kind":"core_error"}}'):
        if payload is not None:
            path.write_text(payload)
        lines = tool.summary(path, 1, "failed.log")
        assert "measurements unavailable" in " ".join(lines)
        assert "violations: 0" not in lines
        assert not any("no gap in the scan" in line for line in lines)
        assert lines[-1] == "self-check gate exit 1; full output: failed.log"
    write(tmp_path, "system", frame(status="PASS"))
    assert "violations: 0" in tool.summary(path, 0, "ok.log")
