# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Unknown targets retain bounded evidence without inventing a source link."""

import pytest

from archkeel.cli.core_json import CoreError
from archkeel.cli.core_topology import LIMITS, frame_topology


def frame(items: list[dict[str, object]]) -> dict[str, object]:
    return {
        "scope": "complete",
        "coverage": [{"part": "one"}, {"part": "two"}],
        "locations": {"E": {"path": "a.py", "line": 4}},
        "topology": {
            "version": 1,
            "complete": False,
            "truncated": False,
            "gaps": ["unknown import target"],
            "budgets": dict(LIMITS),
            "total": {
                "components": 0,
                "modules": 0,
                "edges": 0,
                "component_edges": 0,
                "evidence_per_edge": 0,
                "requires": 0,
                "layers": 0,
            },
            "components": [],
            "modules": [],
            "edges": [],
            "component_edges": [],
            "requires": [],
            "layers": [],
            "target_holds": {"items": items, "total": len(items), "truncated": False},
        },
    }


def hold(part: str | None, evidence_part: str | None) -> dict[str, object]:
    return {
        "fact_id": "I",
        "source": "pkg.a",
        "part": part,
        "evidence": [{"id": "E", "part": evidence_part}],
        "evidence_total": 1,
        "evidence_truncated": False,
    }


def test_known_part_evidence_uses_existing_location() -> None:
    topology = frame_topology(frame([hold("one", "one")]), {})
    assert topology is not None and topology.target_holds is not None
    assert topology.target_holds.items[0].evidence[0].location.path == "a.py"


@pytest.mark.parametrize(
    "items",
    [
        [hold(None, None)],
        [hold("one", None)],
        [hold("one", "two")],
        [hold("one", "one"), hold("two", "two")],
        [hold("one", "one"), hold(None, None)],
    ],
)
def test_ambiguous_evidence_never_links(items: list[dict[str, object]]) -> None:
    topology = frame_topology(frame(items), {})
    assert topology is not None and topology.target_holds is not None
    assert all(
        ref.location is None for item in topology.target_holds.items for ref in item.evidence
    )


def test_foreign_part_and_invalid_bounds_are_refused() -> None:
    with pytest.raises(CoreError):
        frame_topology(frame([hold("other", "other")]), {})
    bad = hold("one", "one") | {"evidence_total": 2}
    with pytest.raises(CoreError):
        frame_topology(frame([bad]), {})


def test_legacy_frame_has_no_hold() -> None:
    old = frame([])
    topology = old["topology"]
    assert isinstance(topology, dict)
    del topology["target_holds"]
    result = frame_topology(old, {})
    assert result is not None and result.target_holds is None


def test_generated_schema_accepts_typed_hold() -> None:
    from archkeel.cli.core_schema import _validator

    topology = frame([hold("one", "one")])["topology"]
    assert _validator("archkeel-core-frame-2.schema.json", "Topology")(topology) is None


@pytest.mark.parametrize(
    ("part", "coverage", "accepted"),
    [
        ("one", [{"part": "one"}, {"part": "two"}], True),
        ("one", [{"part": "one"}], True),
        ("invented", [{"part": "one"}, {"part": "two"}], False),
        ("one", [], False),
        (None, [{"part": None}], True),
    ],
)
def test_module_part_requires_native_coverage(
    part: str | None, coverage: list[dict[str, str | None]], accepted: bool
) -> None:
    document = frame([])
    document["coverage"] = coverage
    topology = document["topology"]
    assert isinstance(topology, dict)
    del topology["target_holds"]
    totals = topology["total"]
    assert isinstance(totals, dict)
    totals["modules"] = 1
    module = {
        "name": "pkg.a",
        "path": "a.py",
        "component": None,
        "ownership": "unowned",
        "language": "python",
    }
    if part is not None:
        module["part"] = part
    topology["modules"] = [module]
    if accepted:
        result = frame_topology(document, {})
        assert result is not None
        assert result.modules[0].part == part
    else:
        with pytest.raises(CoreError, match="module part is missing or not a system part"):
            frame_topology(document, {})
