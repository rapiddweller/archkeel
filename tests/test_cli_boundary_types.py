# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-550: the core decides the syntax half of `boundary_types` on plants.

`boundary_types_rows.json` pins, for each plant of `boundary_types_plants.py`, the row of release
4.0.1 (`validate --json` of an installed 4.0.1 on the same tree), the row of the core and the named
causes of its gaps. A core PASS needs the truth PASS and a core FAIL needs the truth FAIL. The core
never answers PASS where the release answers FAIL or UNKNOWN. Every other difference from the
release is a stricter UNKNOWN: a named gap where the release decides.
"""

from __future__ import annotations

import json
import re
from pathlib import Path

import pytest
from boundary_types_plants import PLANTS, Plant, facade
from boundary_types_sources import RULE, project
from test_cli_core_only_scan import command

ROWS = json.loads((Path(__file__).parent / "boundary_types_rows.json").read_text())
STRICTER = {("PASS", "UNKNOWN"), ("FAIL", "UNKNOWN")}
# (equal, PASS to UNKNOWN, FAIL to UNKNOWN, plants) between release 4.0.1 and the core.
CAUSE = re.compile(r"boundary_type_position: \S+ \S+: (\w+): ")


def use_standard_library_premise(root: Path) -> None:
    path = root / "architecture-contract.json"
    contract = json.loads(path.read_text())
    contract["schema_version"] = "3.17.0"
    contract["declarations"] = {
        "premises": [
            {
                "id": "P-STD",
                "name": "standard_library_unchanged",
                "rationale": "The standard library is unchanged.",
                "provenance": ["project policy"],
            }
        ]
    }
    path.write_text(json.dumps(contract))


def test_every_plant_has_a_pinned_row() -> None:
    assert set(ROWS) == set(PLANTS)


@pytest.mark.parametrize(
    ("imports", "cause", "detail", "sites", "target"),
    [
        ("from app.values import VALUE\n", None, None, (), "app.api.VALUE"),
        (
            "from app.values import VALUE\nif __debug__:\n    VALUE = lambda: 1\n",
            "source_binding_not_unique",
            "source binding not proved unique",
            ("app/api.py:1",),
            "app.api.VALUE",
        ),
        (
            "from app.values import VALUE\nfrom app.values import OTHER as VALUE\n",
            "multiple_imports",
            "more than one import for this name",
            ("app/api.py:1", "app/api.py:2"),
            "app.api.VALUE",
        ),
        (
            "def load() -> None:\n    from app.values import VALUE\n",
            "import_scope",
            "import is outside module level",
            ("app/api.py:2",),
            "app.api.VALUE",
        ),
        (
            "from typing import TYPE_CHECKING\n"
            "if TYPE_CHECKING:\n    from app.values import VALUE\n",
            "import_scope",
            "import is under TYPE_CHECKING",
            ("app/api.py:3",),
            "app.api.VALUE",
        ),
        (
            "from app.hop0 import VALUE\n",
            "route_hop_limit",
            "the import route reached the hop limit",
            ("app/hop6.py:1",),
            "app.hop7.VALUE",
        ),
        ("", "no_record", "no import or definition record", (), "app.api.VALUE"),
    ],
    ids=["plain", "rebound", "duplicate", "nested", "type-checking", "hop-limit", "missing"],
)
def test_facade_route_gap_keeps_the_cause_and_import_sites(
    release_core: Path,
    tmp_path: Path,
    imports: str,
    cause: str | None,
    detail: str | None,
    sites: tuple[str, ...],
    target: str,
) -> None:
    files = {
        **{f"hop{i}.py": f"from app.hop{i + 1} import VALUE\n" for i in range(7)},
        "hop7.py": "VALUE = 1\n",
        "values.py": "VALUE = 1\nOTHER = 2\n",
    }
    # The function gives the rule a position to check in the plain case.
    plant = Plant(facade("def f() -> int:\n    return 1\n", "'VALUE', 'f'", imports), "OPEN", files)
    root = project(tmp_path / "p", plant)
    result = json.loads(command(release_core, root, "--json").stdout)
    assert result["frame"]["rules"][RULE] == ["boundary_types", "UNKNOWN" if cause else "PASS"]
    rows = [
        row["reason"]
        for row in result["gaps"]
        if row["kind"] == "boundary_type_position" and row["subject"].endswith(":app.api:VALUE")
    ]
    if cause is None:
        assert not rows
        return
    (reason,) = rows
    match = CAUSE.search(reason)
    assert match is not None and match.group(1) == cause, reason
    assert target in reason
    assert detail is not None and detail in reason
    for site in sites:
        assert site in reason


@pytest.mark.parametrize(
    ("imports", "annotation"),
    [("from pathlib import Path\n", "Path"), ("import pathlib\n", "pathlib.Path")],
)
def test_a_standard_library_type_without_a_premise_is_unknown(
    release_core: Path, tmp_path: Path, imports: str, annotation: str
) -> None:
    plant = Plant(facade(f"def f(a: {annotation}) -> int:\n    return 1\n", "'f'", imports), "PASS")
    result = json.loads(command(release_core, project(tmp_path / "p", plant), "--json").stdout)
    assert result["frame"]["rules"][RULE] == ["boundary_types", "UNKNOWN"], result
    assert "standard_library_unchanged" in json.dumps(result["frame"])


def test_a_standard_library_type_with_a_premise_passes_assuming(
    release_core: Path, tmp_path: Path
) -> None:
    plant = Plant(
        facade("def f(a: Path) -> int:\n    return 1\n", "'f'", "from pathlib import Path\n"),
        "PASS",
    )
    root = project(tmp_path / "p", plant)
    use_standard_library_premise(root)
    result = json.loads(command(release_core, root, "--json").stdout)
    assert "refusal" not in result, result
    assert RULE in result["frame"]["rules"], result
    assert result["frame"]["rules"][RULE] == ["boundary_types", "PASS"], result
    assert "standard_library_unchanged" in json.dumps(result["frame"]["premises"])


@pytest.mark.parametrize(
    "write",
    [
        "pathlib.Path = dict",
        "setattr(pathlib, 'Path', dict)",
        "vars(pathlib)['Path'] = dict",
        "pathlib.__dict__['Path'] = dict",
        "sys.modules['pathlib'] = pathlib",
    ],
)
def test_a_changed_standard_library_type_does_not_pass(
    release_core: Path, tmp_path: Path, write: str
) -> None:
    imports = f"import pathlib\nimport sys\n{write}\nfrom pathlib import Path\n"
    plant = Plant(facade("def f(a: Path) -> int:\n    return 1\n", "'f'", imports), "FAIL")
    root = project(tmp_path / "p", plant)
    use_standard_library_premise(root)
    result = json.loads(command(release_core, root, "--json").stdout)
    assert result["frame"]["rules"][RULE] == ["boundary_types", "UNKNOWN"], result


@pytest.mark.parametrize("premise", [False, True])
def test_a_repository_writer_outside_the_scan_roots_keeps_the_type_unknown(
    release_core: Path, tmp_path: Path, premise: bool
) -> None:
    """The premise covers code outside the repository only: a file of the repository outside the
    scan roots that writes `pathlib.Path` keeps the type UNKNOWN, with or without the premise."""
    imports = "import startup_plugin\nfrom pathlib import Path\n"
    plant = Plant(facade("def f(a: Path) -> int:\n    return 1\n", "'f'", imports), "FAIL")
    root = project(tmp_path / "p", plant)
    (root / "startup_plugin.py").write_text("import pathlib\npathlib.Path = dict\n")
    if premise:
        use_standard_library_premise(root)
    result = json.loads(command(release_core, root, "--json").stdout)
    assert result["frame"]["rules"][RULE] == ["boundary_types", "UNKNOWN"], result
    assert "may change the standard library name pathlib.Path" in json.dumps(result["frame"])


@pytest.mark.parametrize(("premise", "expected"), [(False, "UNKNOWN"), (True, "PASS")])
def test_contextmanager_needs_the_standard_library_premise(
    release_core: Path, tmp_path: Path, premise: bool, expected: str
) -> None:
    imports = "from contextlib import contextmanager\nfrom typing import Iterator\n"
    plant = Plant(
        facade("@contextmanager\ndef f(a: int) -> Iterator[int]:\n    yield a\n", "'f'", imports),
        "PASS",
    )
    root = project(tmp_path / "p", plant)
    if premise:
        use_standard_library_premise(root)
    result = json.loads(command(release_core, root, "--json").stdout)
    assert result["frame"]["rules"][RULE] == ["boundary_types", expected], result


def test_wraps_with_different_signatures_stays_unknown(release_core: Path, tmp_path: Path) -> None:
    body = (
        "def original(a: dict) -> dict:\n    return a\n"
        "@wraps(original)\ndef f(a: int) -> int:\n    return a\n"
    )
    root = project(
        tmp_path / "p", Plant(facade(body, "'f'", "from functools import wraps\n"), "OPEN")
    )
    use_standard_library_premise(root)
    result = json.loads(command(release_core, root, "--json").stdout)
    assert result["frame"]["rules"][RULE] == ["boundary_types", "UNKNOWN"], result
    assert "wrapper and the wrapped function expose different signatures" in json.dumps(result)


@pytest.mark.parametrize("name", sorted(PLANTS))
def test_the_core_row_is_sound_and_never_weaker_than_the_release(name: str) -> None:
    four, core, _ = ROWS[name]
    truth = PLANTS[name].truth
    assert four == core or (four, core) in STRICTER
    assert core != "PASS" or truth == "PASS"
    assert core != "FAIL" or truth == "FAIL"
