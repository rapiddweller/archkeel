# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The product page copies two runs and joins none (AD-462): a small page, links that resolve."""

from __future__ import annotations

import html
import json
import re
from pathlib import Path
from typing import Any

import pytest
from core_support import run as run_cli
from corpus_support import commit_tree
from planted_cycle import cycle_root as cycle_root

from archkeel.cli import core_only
from tools import report_gallery
from tools.report_product import (
    ALL_NAMED_LIMIT,
    MAX_PLACES,
    Part,
    contract_of,
    frame_result,
    part_of,
)
from tools.report_product_page import product_page
from tools.system_parts import System, SystemPart

SYSTEM = System(
    "ArchKeel",
    (
        SystemPart(
            "shell", "Python shell", "docs/architecture/shell.toml", "PYTHON", "Python shell"
        ),
        SystemPart("core", "Rust core", "core/archkeel.toml", "RUST", "Rust core"),
    ),
)
NAME = SYSTEM.name
SHELL, CORE = report_gallery.self_runs(SYSTEM)


def _frame(*, cycles: int = 2, imports: int = 1, comps: int = 4, gaps: int = 1) -> dict[str, Any]:
    components = [{"id": f"C{i}", "name": f"comp-{i}"} for i in range(comps)]
    modules = [{"name": f"m{i}", "component": f"C{i}"} for i in range(comps)]
    details = [
        {"source": "m0", "target": "m1", "cause": "forbidden import", "evidence": []}
        for _ in range(imports)
    ]
    details += [
        {"source": "m2 -> m3", "target": "m2", "cause": "dependency cycle", "evidence": []}
        for _ in range(cycles)
    ]
    items = [
        {
            "index": imports + n,
            "members": ["m2", "m3"],
            "path": [{"from_component": "C2", "to_component": "C3"}],
        }
        for n in range(cycles)
    ]
    return {
        "status": "FAIL",
        "engine": "archkeel-core " + "a" * 64,
        "contract_digest": "b" * 64,
        "rules": {"R1": ["x", "FAIL"], "R2": ["x", "PASS"], "R3": ["x", "UNKNOWN"]},
        "topology": {"components": components, "modules": modules, "total": {"modules": 99}},
        "details": {"R1": details},
        "explain": {"cycles": {"R1": {"items": items}}},
        "collection_gaps": [{"subjects": ["m1"]}] * gaps,
    }


def _part(entry: dict[str, str], frame: dict[str, Any] | None, status: str = "FAIL") -> Part:
    envelope = None if frame is None else {"frame": {**frame, "status": status}}
    return part_of(envelope, entry, f"self/{entry['name']}.html", "boom")


def _visible(text: str) -> str:
    body = re.sub(r"<script.*?</script>|<style.*?</style>", "", text, flags=re.S)
    return html.unescape(re.sub(r"\s+", " ", re.sub(r"<[^>]+>", " ", body))).strip()


def _page(parts: list[Part], ids: frozenset[str] = frozenset()) -> str:
    return product_page(NAME, parts, {part.key: ids for part in parts}, "abc1234567", "now")


def test_the_places_follow_the_numbering_of_the_part_report_imports_first_then_cycles() -> None:
    part = _part(CORE, _frame(cycles=2, imports=1))
    assert [place.number for place in part.places] == [1, 2, 3]
    assert part.places[0].text == "comp-0 imports comp-1"
    assert part.places[1].text == "Cycle of 2 modules in comp-2"
    assert part.places_total == 3 and part.failing == 3


def test_a_component_with_a_violation_is_named_and_an_unknown_one_after_it() -> None:
    part = _part(CORE, _frame(comps=5))
    states = [(tile.label, tile.state) for tile in part.tiles]
    assert states == [
        ("comp-0", "violation"),
        ("comp-2", "violation"),
        ("comp-3", "violation"),
        ("comp-1", "gap"),
        ("comp-4", ""),
    ]
    assert part.tiles[0].place == 1


def test_a_large_state_is_one_count_and_never_a_row_of_names() -> None:
    frame = _frame(comps=ALL_NAMED_LIMIT + 8, cycles=0, imports=0, gaps=0)
    frame["collection_gaps"] = [{"subjects": [f"m{i}"]} for i in range(2, ALL_NAMED_LIMIT + 8)]
    part = _part(CORE, frame)
    assert [tile.label for tile in part.tiles] == [
        f"{ALL_NAMED_LIMIT + 6} with gaps",
        "2 without an exception",
    ]


def test_the_list_of_places_is_cut_where_the_part_report_cuts_it() -> None:
    part = _part(CORE, _frame(cycles=MAX_PLACES + 5, imports=0))
    assert len(part.places) == MAX_PLACES and part.places_total == MAX_PLACES + 5


def test_a_part_without_an_envelope_shows_its_error_and_no_verdict() -> None:
    part = _part(SHELL, None)
    page = _page([part, _part(CORE, _frame())])
    assert not part.decided and "No result: boom" in page
    assert f"{NAME}: FAIL" not in page
    assert "Verdict of the system" not in page


def test_a_refused_part_shows_the_reason_of_the_core_escaped() -> None:
    envelope = {"status": "UNKNOWN", "refusal": {"message": "<b>no</b>"}, "frame": {}}
    part = part_of(envelope, CORE, "self/core.html")
    page = _page([_part(SHELL, _frame(), "PASS"), part])
    assert "No result: &lt;b&gt;no&lt;/b&gt;" in page and "<b>no</b>" not in page


def test_a_link_into_a_part_report_exists_only_for_an_id_that_the_report_holds() -> None:
    parts = [_part(SHELL, _frame(), "PASS"), _part(CORE, _frame())]
    holding = _page(parts, frozenset({"x1", "x2", "x3", "arch", "violations"}))
    missing = _page(parts, frozenset())
    assert 'href="self/core.html#x3"' in holding and 'href="self/core.html#x3"' not in missing
    assert 'href="self/core.html"' in missing


def _fake(tmp_path: Path, ids: list[str]) -> Path:
    """A repository with a root node `demo` and one part directory for each id."""
    tmp_path.mkdir(parents=True, exist_ok=True)
    node = {"schema": "archkeel-contract-6", "responsibilities": ["Own it."]}
    (tmp_path / ".archkeel.json").write_text(json.dumps({**node, "id": "Demo"}))
    for identifier in ids:
        (tmp_path / identifier).mkdir()
        (tmp_path / identifier / "archkeel.toml").write_text('[scan]\nroots = ["src"]\n')
        (tmp_path / identifier / ".archkeel.json").write_text(
            json.dumps({**node, "id": identifier})
        )
    commit_tree(tmp_path)
    return tmp_path


def test_every_link_of_the_gallery_page_has_a_target_that_the_tool_writes(tmp_path: Path) -> None:
    out = tmp_path / "site"
    stub = tmp_path / "stub.py"
    stub.write_text(_STUB.replace("FRAME", repr(_frame())))
    repo = _fake(tmp_path / "repo", ["core", "shell"])
    code = report_gallery.main(
        ["--out", str(out), "--archkeel", f"python3 {stub}", "--sha", "abc", "--built-at", "t"]
        + ["--root", str(repo)]
    )
    page = (out / "index.html").read_text()
    assert code == 0
    links = set(re.findall(r'href="([^"]+)"', page))
    # The entry is the report of the system: a bar of links to the fixtures and to each part.
    assert {"self/core.html", "self/shell.html", "showcase/index.html"} <= links
    for link in links:
        path, _, anchor = link.partition("#")
        target = out / path
        assert target.is_file(), link
        if anchor:
            assert f'id="{anchor}"' in target.read_text(), link


_STUB = """
import json, sys
args = sys.argv[1:]
out = args[args.index("--output") + 1]
html = '<main id="arch"><section id="violations"><article id="x1"></article><article id="x2">'
html += '</article><article id="x3"></article></section></main>'
open(out, "w").write(html if "html" in args else "{}")
envelope = {"command": "report", "status": "FAIL", "exit_code": 1, "gaps": [], "frame": FRAME}
print(json.dumps(envelope))
"""


def test_the_anchors_of_a_real_core_report_exist_and_match_the_number_of_places(
    release_core: Path,
    cycle_root: Path,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """The numbers of the page are the ids `x1..xN` of the report that the same run writes."""
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    target = tmp_path / "core.html"
    arguments = ["--root", str(cycle_root), "--config", "archkeel.toml"]
    code, envelope = run_cli("report", *arguments, "--output", str(target), "--topology")
    assert code == 1
    part = part_of(envelope, CORE, "self/core.html")
    ids = re.findall(r'\sid="(x\d+)"', target.read_text())
    assert part.places_total > 0
    assert sorted(ids, key=lambda name: int(name[1:])) == [
        f"x{place.number}" for place in part.places
    ]
    assert part.tiles and part.counts["FAIL"] > 0


def test_a_part_of_at_most_twelve_components_names_each_one_and_a_larger_one_counts() -> None:
    small = _part(SHELL, _frame(comps=ALL_NAMED_LIMIT, cycles=0, imports=0, gaps=0), "PASS")
    assert [tile.label for tile in small.tiles] == [f"comp-{i}" for i in range(ALL_NAMED_LIMIT)]
    assert not any(tile.count or tile.state for tile in small.tiles)
    large = _part(SHELL, _frame(comps=ALL_NAMED_LIMIT + 1, cycles=0, imports=0, gaps=0), "PASS")
    assert [tile.label for tile in large.tiles] == [f"{ALL_NAMED_LIMIT + 1} without an exception"]


def test_another_contract_is_one_line_with_its_counts_and_a_failure_shows_no_counts() -> None:
    rules = {"R": ["x", "UNKNOWN"]}
    ok = contract_of({"frame": {"status": "UNKNOWN", "rules": rules}}, "Studio UI")
    bad = contract_of(None, "Browser assets", "boom")
    parts = [_part(SHELL, _frame(), "PASS"), _part(CORE, _frame())]
    ids = {part.key: frozenset[str]() for part in parts}
    text = _visible(product_page(NAME, parts, ids, "abc", "now", [ok, bad]))
    assert "UNKNOWN Studio UI 0/0/0/1" in text
    assert "NO RESULT Browser assets boom" in text


def test_the_frame_status_is_not_changed_by_rows_or_exit_code() -> None:
    envelope = {
        "status": "UNKNOWN",
        "exit_code": 2,
        "frame": {"status": "PASS", "rules": {"R": ["x", "FAIL"]}},
    }
    result = frame_result(envelope)
    assert result is not None and result.status == "PASS" and result.counts["FAIL"] == 1
    for bad in (None, {}, [], "x", {"frame": {"status": "MAYBE"}}):
        assert frame_result(bad) is None


def test_a_part_shows_conditional_pass_without_a_system_verdict() -> None:
    page = _page([_part(CORE, _frame(), "CONDITIONAL_PASS")])
    assert "CONDITIONAL_PASS" in page
    assert "Verdict of the system" not in page
    assert "weakest verdict" not in page


def test_a_part_card_labels_the_unit_of_its_exception_counts() -> None:
    part = _part(CORE, _frame())
    page = _page([_part(SHELL, _frame(), "PASS"), part])
    text = _visible(page)
    assert re.search(r"\d+ components? with a violation · \d+ components? with gaps", text)
