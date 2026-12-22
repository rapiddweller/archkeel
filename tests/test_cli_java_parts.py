# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Direct import evidence must have the same scope in both orders of a system scan."""

import json
from pathlib import Path

import pytest
from corpus_support import commit_tree
from test_cli_core_only_scan import command


def scan(
    core: Path,
    root: Path,
    caller: str,
    parts: dict[str, dict[str, str]],
    boundaries: dict[str, tuple[str, str]],
) -> dict:
    header = {
        "schema": "archkeel-contract-6",
        "decided_by": "architect",
        "responsibilities": ["Own the assigned source."],
    }
    rules = [
        {
            "id": rule,
            "kind": "forbidden_dependency",
            "source": f"example.{source}",
            "target": f"example.{target}",
            "include_type_checking": True,
            "decided_by": "architect",
            "rationale": "Keep the two modules independent.",
            "provenance": [f"{caller}/archkeel.toml"],
        }
        for rule, (source, target) in boundaries.items()
    ]
    (root / ".archkeel.json").write_text(json.dumps(dict(header, id="example", rules=rules)))
    for part, files in parts.items():
        folder = root / part
        folder.mkdir()
        modules = [f"example.{name}" for name in files]
        (folder / ".archkeel.json").write_text(json.dumps(dict(header, id=part, modules=modules)))
        (folder / "archkeel.toml").write_text(
            f'[scan]\nlanguage = "java"\nroots = ["{part}"]\nnamespace = "example"\n'
        )
        for module, text in files.items():
            path = folder / (module.replace(".", "/") + ".java")
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text, encoding="utf-8")
    commit_tree(root)
    return json.loads(command(core, root, "--system", "--json").stdout)["frame"]


@pytest.mark.parametrize(("caller", "target"), [("a", "z"), ("z", "a")])
@pytest.mark.parametrize(("use", "expected"), [(" extends Value", "UNKNOWN"), ("", "PASS")])
def test_same_package_across_scan_parts(
    release_core: Path, tmp_path: Path, caller: str, target: str, use: str, expected: str
) -> None:
    parts = {
        caller: {"Use": f"package example;\nclass Use{use} {{}}"},
        target: {"Value": "package example;\nclass Value {}"},
    }
    frame = scan(release_core, tmp_path, caller, parts, {"BOUNDARY": ("Use", "Value")})
    assert frame["rules"]["BOUNDARY"][1] == expected
    if use:
        assert any(
            site["path"] == f"{caller}/Use.java"
            and site["line"] == 2
            and site["column"] == len("class Use extends ")
            for gap in frame["verification"]["gaps"]
            if "example.Value" in gap["reason"]
            for site in gap["locations"]
        )


@pytest.mark.parametrize(("caller", "other"), [("a", "z"), ("z", "a")])
@pytest.mark.parametrize(
    ("declaration", "direct", "shadow"),
    [
        ("package example.target; interface Value {}", "UNKNOWN", "UNKNOWN"),
        (r"package example.target; // \u000ainterface Value {}", "UNKNOWN", "UNKNOWN"),
        ("package example.shadow; public interface Copy {}", "FAIL", "PASS"),
    ],
)
def test_only_the_ambiguous_import_loses_its_target(
    release_core: Path,
    tmp_path: Path,
    caller: str,
    other: str,
    declaration: str,
    direct: str,
    shadow: str,
) -> None:
    parts = {
        caller: {
            "caller.Use": "package example.caller;\nimport example.target.Value;\nclass Use {}",
            "target.Value": "package example.target; public interface Value {}",
            "client.Client": "package example.client;\nimport example.api.Api;\nclass Client {}",
            "api.Api": "package example.api; public class Api {}",
        },
        other: {"shadow.Copy": declaration},
    }
    boundaries = {
        "DIRECT": ("caller.Use", "target.Value"),
        "SHADOW": ("caller.Use", "shadow.Copy"),
        "KNOWN": ("client.Client", "api.Api"),
        "UNUSED": ("client.Client", "shadow.Copy"),
    }
    frame = scan(release_core, tmp_path, caller, parts, boundaries)
    expected = {"DIRECT": direct, "SHADOW": shadow, "KNOWN": "FAIL", "UNUSED": "PASS"}
    assert {key: frame["rules"][key][1] for key in expected} == expected
    if direct == "UNKNOWN":
        assert any(
            site["path"] == f"{caller}/caller/Use.java"
            and site["line"] == 2
            and site["column"] == len("import ")
            for gap in frame["verification"]["gaps"]
            if set(gap.get("affected_rules", ())) == {"DIRECT", "SHADOW"}
            for site in gap["locations"]
        )
