# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""#1615: imports of packages that are not installed are named in one line, with the fix."""

import pytest
from test_cli_text_output import _many_gaps, _run, environment  # noqa: F401


def _packages(counts: dict[str, int]) -> dict:
    """`missing_packages` as the core publishes it; the caller states each count."""
    return {
        "count": sum(counts.values()),
        "packages": [{"name": name, "count": count} for name, count in counts.items()],
        "guidance": (
            "if they are not installed, install them (your package manager) and run again; "
            "or leave out the files that import them."
        ),
    }


def test_the_packages_that_are_not_installed_are_named_once(
    capsys: pytest.CaptureFixture[str],
) -> None:
    document = _many_gaps(12)
    document["verification"]["missing_packages"] = _packages(
        {"react": 6, "@tanstack/react-query": 3}
    )
    _, text = _run(document, ["validate", "--text"], capsys)
    assert (
        "9 imports point to packages that could not be found (most likely not installed): "
        "react, @tanstack/react-query" in text
    )
    assert "Fix: if they are not installed, install them" in text


def test_many_packages_are_cut_after_five(capsys: pytest.CaptureFixture[str]) -> None:
    document = _many_gaps(16)
    document["verification"]["missing_packages"] = _packages({f"pkg{n}": 2 for n in range(8)})
    _, text = _run(document, ["validate", "--text"], capsys)
    assert (
        "16 imports point to packages that could not be found (most likely not installed): " in text
    )
    assert "and 3 more" in text
