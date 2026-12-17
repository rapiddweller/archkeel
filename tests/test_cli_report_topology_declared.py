# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-594: the topology carries the declared structure, and each requirement names its use."""

import json
from pathlib import Path
from typing import Any

import pytest
from contract_projects import rule
from contract_tree import grants, node, provides, write_tree
from corpus_support import commit_tree
from test_cli_core_only_scan import command

from archkeel.exchange.core_frame import CoreError, read_frame
from archkeel.exchange.core_json import CoreExit

FILES = {
    "README.md": "# Fixture\n",
    "src/app/__init__.py": "",
    "src/app/app/__init__.py": "from app.base import value\n",
    "src/app/base/__init__.py": "value = 1\n",
    "src/app/spare/__init__.py": "other = 2\n",
}

GRANT = "app.base:value"  # the item of `base` that the requirement goes through


def declared_frame(release_core: Path, root: Path) -> tuple[dict[str, Any], int]:
    """A project where `app` uses its requirement and `spare` does not use its requirement.

    The run is UNKNOWN: the marked graph draws the requirement that no import uses."""
    for name, text in FILES.items():
        (root / name).parent.mkdir(parents=True, exist_ok=True)
        (root / name).write_text(text)
    (root / "archkeel.toml").write_text(
        '[scan]\nlanguage = "python"\nroots = ["src"]\nnamespace = "app"\n'
    )
    provided = {"base": {"value": "app.base:value"}}
    grant = grants([{"component": "base", "rationale": "Use base."}], provided)
    nodes = {
        "src/app/base": node("base", layer="core", provides=provides(provided["base"])),
        "src/app/app": node("app", layer="edge", requires=grant),
        "src/app/spare": node("spare", layer="edge", requires=grant),
    }
    rules = [rule("LAYERS", "layer_order", layers=["core", "edge"])]
    write_tree(root, node("project", rules=rules), nodes)
    commit_tree(root)
    done = command(release_core, root, "--json", "--topology", verb="report")
    result = json.loads(done.stdout)
    assert "refusal" not in result, result
    return result["frame"], done.returncode


def wire(frame: dict[str, Any]) -> bytes:
    return json.dumps({"frame": frame}).encode()


def test_the_topology_states_the_declared_structure(release_core: Path, tmp_path: Path) -> None:
    frame, _ = declared_frame(release_core, tmp_path / "project")
    topology = frame["topology"]
    assert [(c["id"], c["layer"], c["public"]) for c in topology["components"]] == [
        ("app", "edge", []),
        ("base", "core", ["app.base:value"]),
        ("project", None, []),
        ("spare", "edge", []),
    ]
    # The count is the count of the observed component edge. Zero is a permission without a use.
    used = {
        (e["source"], e["target"]): e["count"]
        for e in topology["component_edges"]
        if e["resolution"] == "resolved"
    }
    rows = [(r["source"], r["target"], r["imports"], r["through"]) for r in topology["requires"]]
    assert rows == [
        ("app", "base", used["app", "base"], [GRANT]),
        ("spare", "base", 0, [GRANT]),
    ]
    # AD-606: each row carries the rationale that the contract states.
    assert all(r["rationale"] for r in topology["requires"])
    assert used["app", "base"] > 0
    assert [(row["rule"], row["layers"]) for row in topology["layers"]] == [
        ("LAYERS", ["core", "edge"])
    ]
    assert topology["total"]["requires"] == 2 and topology["budgets"]["requires"] == 20_000
    decoded = read_frame(wire(frame), CoreExit.DECIDED, scan=True).topology
    assert decoded is not None and [r.imports for r in decoded.requires] == [
        used["app", "base"],
        0,
    ]
    assert decoded.layers[0].layers == ("core", "edge")


@pytest.mark.parametrize("fault", ["component", "repeat", "rule", "count"])
def test_a_forged_declared_row_is_refused(release_core: Path, tmp_path: Path, fault: str) -> None:
    frame, _ = declared_frame(release_core, tmp_path / "project")
    topology = frame["topology"]
    if fault == "component":
        topology["requires"][0]["target"] = "NOT-LISTED"
    elif fault == "repeat":
        topology["requires"][1] = dict(topology["requires"][0])
    elif fault == "rule":
        topology["layers"].append(dict(topology["layers"][0]))
        topology["total"]["layers"] += 1
    else:
        topology["total"]["requires"] += 1
    with pytest.raises(CoreError, match="topology"):
        read_frame(wire(frame), CoreExit.DECIDED, scan=True)
