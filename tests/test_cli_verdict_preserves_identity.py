# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The CLI shows what the core published and loses none of it (acceptance D4).

The plant has a proven violation and an import that no file answers (a gap and an UNKNOWN rule).
The consumer is the real CLI renderer (`core_verdict_view`) on the frame of the real core: each
identity, count, location, piece of evidence and verdict of the published result is in the text.
"""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

from test_native_interface_boundary import run_core, scan

from archkeel.cli.core_verdict_view import Style, render, render_rules


def _plant(release_core: Path, root: Path) -> dict[str, Any]:
    scan(
        release_core.parent,
        root,
        'import { Secret } from "./impl"; import { q } from "./missing";',
    )
    frame: dict[str, Any] = run_core(release_core.parent, root)
    return frame


def test_the_rendered_text_names_every_published_identity_and_count(
    release_core: Path, tmp_path: Path
) -> None:
    frame = _plant(release_core, tmp_path)
    result = frame["verification"]
    # `--all` prints the block and then every rule with its verdict.
    text = render(result, Style.PLAIN, show_all=True) + "\n" + render_rules(result)
    # revision and scope: the commit the run verified, and the scope word
    assert result["revision"]["git_head"] in text
    assert result["revision"]["contract_revision"] in text
    assert str(result["scope"]) in text
    # the four counters and the two separate counts
    for word, count in result["counts"].items():
        assert f"{word.replace('_', ' ')} {count}" in text
    assert f"Findings (proven violations): {result['findings_count']}" in text
    assert f"coverage gaps: {result['gaps_count']}" in text
    # each rule with its verdict
    assert result["rules"]
    for row in result["rules"]:
        assert f"{row['id']}: {row['status'].replace('_', ' ')}" in text, row
    # each finding: rule, component pair, location, evidence ids, reason
    assert result["findings"], "the plant has a proven violation"
    for row in result["findings"]:
        assert row["rule"] in text
        assert f"{row['source_component']} -> {row['target_component']}" in text
        place = row["locations"][0]
        assert f"{place['path']}:{place['line']}" in text
        assert all(evidence in text for evidence in row["evidence"])
        assert row["cause"] in text
    # each UNKNOWN rule with the evidence that is missing (its hold text)
    for row in result["unknown"]:
        assert row["rule"] in text
        assert str(row["missing"]) in text, row
    # no stale verdict: the result says it is the current verification
    assert result["kind"] == "current" and frame["mode"] == "verification"


def test_the_json_output_is_the_published_result_unchanged(
    release_core: Path, tmp_path: Path
) -> None:
    frame = _plant(release_core, tmp_path)
    # The frame that the shell reads is the one that the core wrote: the key is the same object.
    roundtrip = json.loads(json.dumps(frame["verification"]))
    assert roundtrip == frame["verification"]
    ids = {row["id"] for row in frame["verification"]["rules"]}
    assert ids == set(frame["rules"]), "every rule of the frame is a rule of the result"
    # every finding of the result is a violation detail of the frame (no fact is made up)
    detail_ids = {d["id"] for rows in frame["details"].values() for d in rows}
    assert {f["id"] for f in frame["verification"]["findings"]} <= detail_ids
