# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""#3038: a Maven or Gradle project opens without archkeel.toml.

The Java and Kotlin producers detect the production source sets of the standard layout. The
package directory that every source shares is the namespace, so module names stay package names.
"""

import json
from pathlib import Path

import pytest
from corpus_support import commit_tree
from test_cli_core_only_scan import command

LAYOUTS = {
    "java": ("pom.xml", "src/main/java", "java", "package {package};\n{body}\nclass {name} {{}}\n"),
    "kotlin": (
        "build.gradle.kts",
        "src/jvmMain/kotlin",
        "kt",
        "package {package}\n{body}\nclass {name}\n",
    ),
}


def project(root: Path, language: str, directive: str) -> None:
    manifest, source_root, extension, template = LAYOUTS[language]
    (root / manifest).write_text("", encoding="utf-8")
    for package, name, body in (
        ("shop.orders", "Order", directive),
        ("shop.stock", "Stock", ""),
    ):
        folder = root / source_root / package.replace(".", "/")
        folder.mkdir(parents=True)
        text = template.format(package=package, name=name, body=body)
        (folder / f"{name}.{extension}").write_text(text, encoding="utf-8")
    test = root / "src/test" / ("java" if language == "java" else "kotlin") / "shop"
    test.mkdir(parents=True)
    (test / f"Probe.{extension}").write_text("package shop\n", encoding="utf-8")
    contract = {
        "schema": "archkeel-contract-6",
        "id": "shop",
        "decided_by": "architect",
        "responsibilities": ["Process orders."],
        "modules": ["shop.orders.Order", "shop.stock.Stock"],
        "rules": [
            {
                "id": "BOUNDARY",
                "kind": "forbidden_dependency",
                "source": "shop.orders",
                "target": "shop.stock",
                "include_type_checking": True,
                "decided_by": "architect",
                "rationale": "Order code must not import the stock.",
                "provenance": ["pom.xml"],
            }
        ],
    }
    (root / ".archkeel.json").write_text(json.dumps(contract), encoding="utf-8")
    commit_tree(root)


@pytest.mark.parametrize("language", ["java", "kotlin"])
@pytest.mark.parametrize(
    ("directive", "expected"), [("import shop.stock.Stock", "FAIL"), ("", "PASS")]
)
def test_a_standard_build_layout_opens_without_archkeel_toml(
    release_core: Path, tmp_path: Path, language: str, directive: str, expected: str
) -> None:
    terminator = ";" if language == "java" and directive else ""
    project(tmp_path, language, directive + terminator)
    result = json.loads(command(release_core, tmp_path, "--json").stdout)
    assert result["status"] == expected, result
    scope = result["frame"]["self_test"]["collect"]["request"]["scope"]
    assert scope["roots"] == [f"{LAYOUTS[language][1]}/shop"], scope
    assert scope["namespace"] == "shop", scope


def test_a_mixed_java_and_kotlin_layout_is_refused_by_name(
    release_core: Path, tmp_path: Path
) -> None:
    project(tmp_path, "java", "")
    kotlin = tmp_path / "src/main/kotlin/shop/stock"
    kotlin.mkdir(parents=True)
    (kotlin / "Extra.kt").write_text("package shop.stock\n", encoding="utf-8")
    commit_tree(tmp_path)
    result = command(release_core, tmp_path, "--json")
    assert "ambiguous project layout (java, kotlin)" in result.stdout + result.stderr, result
