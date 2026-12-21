# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The release check takes the parts from the coverage of the frame, not from a file search."""

from test_cli_release_system import evidence as evidence

from tools import release_system


def test_three_reported_parts_are_accepted(evidence):
    root, wheel, result = evidence
    frame = result["frame"]
    frame["coverage"].append(dict(frame["coverage"][0], part="three", roots=["three"]))
    frame["verification"]["coverage"].append(dict(part="three", states=None))
    parts = frame["self_test"]["parts"]
    request = dict(
        parts[0]["collect"]["request"],
        scope=dict(parts[0]["collect"]["request"]["scope"], roots=["three"]),
    )
    parts.append(dict(parts[0], part="three", collect=dict(parts[0]["collect"], request=request)))
    assert release_system.check(result, root, wheel, "a" * 40) == []


def test_an_empty_coverage_is_refused(evidence):
    root, wheel, result = evidence
    result["frame"]["coverage"] = []
    result["frame"]["self_test"]["parts"] = []
    assert release_system.check(result, root, wheel, "a" * 40) == [
        "the core coverage does not include each requested scan unit once"
    ]
