# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Observe the scope and effect of a measured physical file through the CLI."""

import json
from pathlib import Path

from core_support import HONEST, case_root
from test_cli_core_only_scan import command


def configure(root: Path, module: str = "app.src.a.a_x2e_ts") -> None:
    path = root / ".archkeel.json"
    contract = json.loads(path.read_text())
    for effect in ("measure", "warn", "enforce"):
        contract["rules"].insert(
            0,
            {
                "id": f"SIZE-{effect.upper()}",
                "kind": "limit",
                "metric": "physical_lines",
                "unit": "file",
                "effect": effect,
                "source": {"include": ["src/**/*.ts", "extra/*.css"]},
                "max": 500,
                "applications": [
                    {"scope": {"module": module}, "max": 400},
                    {"scope": {"component": "a"}, "max": 450},
                ],
                "rationale": "Limit physical lines.",
                "provenance": ["README.md"],
                "decided_by": "architect",
            },
        )
    path.write_text(json.dumps(contract))


def test_file_limits_and_observations(release_core: Path) -> None:
    with case_root(HONEST) as root:
        configure(root)
        file = root / "src/a/a.ts"
        (root / "src/a/other.ts").write_text("export const b = 2;\n")
        for count in (399, 400, 401):
            file.write_text("export const a = 1;\n" + "// line\n" * (count - 1))
            result = command(release_core, root, "--json")
            frame = json.loads(result.stdout)["frame"]
            assert frame["rules"]["SIZE-ENFORCE"][1] == ("FAIL" if count > 400 else "PASS"), frame[
                "scope_holds"
            ]
            assert {"SIZE-MEASURE", "SIZE-WARN"}.isdisjoint(frame["rules"])
            groups = frame["engineering"]
            assert groups["SIZE-WARN"]["effect"] == "warn"
            assert len(groups["SIZE-WARN"]["sites"]) == int(count > 400)
            measured = {row["source"]: row for row in groups["SIZE-MEASURE"]["sites"]}
            assert measured["src/b/t.ts"]["limit_scope"] == "global"
            assert measured["src/a/other.ts"]["limit_scope"] == "component:a"
            assert measured["src/a/a.ts"]["value"] == count
        finding = next(f for f in frame["verification"]["findings"] if f["rule"] == "SIZE-ENFORCE")
        assert finding["max"] == 400
        assert finding["limit_scope"] == "module:app.src.a.a_x2e_ts"
        text = command(release_core, root, "--text").stdout
        assert "401 physical lines · limit 400" in text
        assert "3 files selected, 3 read" in text
        assert "Rationale: Limit physical lines." in text


def test_partial_module_coverage_is_visible(release_core: Path) -> None:
    with case_root(HONEST) as root:
        configure(root)
        (root / "extra").mkdir()
        (root / "extra/style.css").write_text("body {}\n")
        frame = json.loads(command(release_core, root, "--json").stdout)["frame"]
        assert frame["rules"]["SIZE-ENFORCE"][1] == "UNKNOWN"
        warning = frame["engineering"]["SIZE-WARN"]
        assert not warning["complete"]
        assert "no module evidence for extra/style.css" in str(warning["holds"])


def test_module_limit_cannot_relax_component_limit(release_core: Path) -> None:
    with case_root(HONEST) as root:
        configure(root)
        path = root / ".archkeel.json"
        contract = json.loads(path.read_text())
        for rule in contract["rules"]:
            if rule.get("id", "").startswith("SIZE-"):
                rule["applications"][0]["max"] = 475
        path.write_text(json.dumps(contract))
        frame = json.loads(command(release_core, root, "--json").stdout)["frame"]
        assert frame["rules"]["SIZE-ENFORCE"][1] == "UNKNOWN"
        warning = frame["engineering"]["SIZE-WARN"]
        assert "cannot relax its component limit" in str(warning["holds"])


def test_observations_alone_cannot_prove_conformity(release_core: Path) -> None:
    with case_root(HONEST) as root:
        configure(root, module="app.missing")
        path = root / ".archkeel.json"
        contract = json.loads(path.read_text())
        contract["rules"] = [r for r in contract["rules"] if r.get("effect") == "warn"]
        path.write_text(json.dumps(contract))
        result = command(release_core, root, "--json")
        frame = json.loads(result.stdout)["frame"]
        assert frame["status"] == "UNKNOWN"
        assert "SIZE-WARN" not in frame["rules"]
        assert "app.missing" in str(frame["engineering"]["SIZE-WARN"]["holds"])


def test_complete_warning_without_hits_cannot_prove_conformity(release_core: Path) -> None:
    with case_root(HONEST) as root:
        configure(root)
        path = root / ".archkeel.json"
        contract = json.loads(path.read_text())
        contract["rules"] = [r for r in contract["rules"] if r.get("effect") == "warn"]
        path.write_text(json.dumps(contract))
        frame = json.loads(command(release_core, root, "--json").stdout)["frame"]
        assert frame["status"] == "UNKNOWN"
        assert "SIZE-WARN" not in frame["rules"]
        warning = frame["engineering"]["SIZE-WARN"]
        assert warning["complete"] and warning["holds"] == [] and warning["sites"] == []
