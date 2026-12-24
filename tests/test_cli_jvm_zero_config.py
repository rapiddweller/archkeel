# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""#3038: a Maven or Gradle project opens without archkeel.toml.

The Java and Kotlin producers detect the production source sets of the standard layout. The
package directory that every source shares is the namespace, so module names stay package names.
"""

import json
from contextlib import ExitStack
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
    test_dir = "java" if language == "java" else "kotlin"
    assert scope["roots"] == [f"{LAYOUTS[language][1]}/shop", f"src/test/{test_dir}/shop"], scope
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


def kotlin_build(root: Path, files: dict[str, str], toml: bool) -> None:
    """A Gradle Kotlin build with the order and stock packages and a forbidden import rule."""
    (root / "build.gradle.kts").write_text("", encoding="utf-8")
    for path, text in files.items():
        (root / path).parent.mkdir(parents=True, exist_ok=True)
        (root / path).write_text(text, encoding="utf-8")
    if toml:
        (root / "archkeel.toml").write_text(
            '[scan]\nlanguage = "kotlin"\n'
            'roots = ["src/jvmMain/kotlin/shop", "src/jvmTest/kotlin/shop"]\nnamespace = "shop"\n',
            encoding="utf-8",
        )
    project_contract(root)
    commit_tree(root)


def project_contract(root: Path) -> None:
    contract = {
        "schema": "archkeel-contract-6",
        "id": "shop",
        "decided_by": "architect",
        "responsibilities": ["Process orders."],
        "rules": [
            {
                "id": "BOUNDARY",
                "kind": "forbidden_dependency",
                "source": "shop",
                "target": "shop.stock",
                "include_type_checking": True,
                "decided_by": "architect",
                "rationale": "No code may import the stock.",
                "provenance": ["build.gradle.kts"],
            }
        ],
    }
    (root / ".archkeel.json").write_text(json.dumps(contract), encoding="utf-8")


STOCK = {
    "src/jvmMain/kotlin/shop/stock/Stock.kt": "package shop.stock\nclass Stock\n",
    "src/jvmTest/kotlin/shop/Probe.kt": "package shop\nclass Probe\n",
}
USE = "package shop.{package}\nimport shop.stock.Stock\nclass Use\n"


@pytest.mark.parametrize(
    ("folder", "expected"),
    [("jvmTest/kotlin/shop/orders", "PASS"), ("jvmMain/kotlin/shop/LoadTest", "FAIL")],
)
def test_a_gradle_test_set_leaves_a_production_rule_and_is_listed(
    release_core: Path, tmp_path: Path, folder: str, expected: str
) -> None:
    """A Kotlin file of a Gradle test set is no production code, also with an explicit scan.

    Before #3038 the file of `src/jvmTest/kotlin` was read as production code and the rule was
    FAIL. A production package directory whose name ends in Test stays production code.
    """
    package = folder.rsplit("/", 1)[1].lower()
    path = f"src/{folder}/Use.kt"
    kotlin_build(tmp_path, {**STOCK, path: USE.format(package=package)}, toml=True)
    result = json.loads(command(release_core, tmp_path, "--json").stdout)
    assert result["status"] == expected, result
    listed = result["frame"].get("excluded_sources", [])
    assert (path in listed) == (expected == "PASS"), listed


SOURCES = {
    "java": {
        "pom.xml": "",
        "src/main/java/shop/Order.java": (
            "package shop;\nclass Order { int total() { return 1; } }\n"
        ),
        "src/test/java/shop/OrderTest.java": (
            "package shop;\nimport shop.stock.Stock;\n"
            "class OrderTest { void checks() { new Order().total(); } }\n"
        ),
        "src/main/java/shop/stock/Stock.java": "package shop.stock;\nclass Stock {}\n",
    },
    "kotlin": {
        "build.gradle.kts": "",
        "src/jvmMain/kotlin/shop/Order.kt": "package shop\nclass Order { fun total() = 1 }\n",
        "src/jvmTest/kotlin/shop/OrderTest.kt": (
            "package shop\nimport shop.stock.Stock\n"
            "class OrderTest { fun checks() { Order().total() } }\n"
        ),
        "src/jvmMain/kotlin/shop/stock/Stock.kt": "package shop.stock\nclass Stock\n",
    },
}


def write_sources(root: Path, language: str) -> str:
    for path, text in SOURCES[language].items():
        (root / path).parent.mkdir(parents=True, exist_ok=True)
        (root / path).write_text(text, encoding="utf-8")
    project_contract(root)
    commit_tree(root)
    return next(path for path in SOURCES[language] if "Test." in path)


@pytest.mark.parametrize("language", ["java", "kotlin"])
def test_a_test_import_does_not_change_the_production_rule(
    release_core: Path, tmp_path: Path, language: str
) -> None:
    test_file = write_sources(tmp_path, language)
    result = json.loads(command(release_core, tmp_path, "--json").stdout)
    assert result["status"] == "PASS", result
    assert result["frame"]["excluded_sources"] == [test_file], result["frame"]


@pytest.mark.parametrize("language", ["java", "kotlin"])
def test_code_search_finds_test_definitions_and_test_callers(
    release_core: Path, tmp_path: Path, language: str
) -> None:
    from archkeel.exchange.core_binding import ProjectRoot
    from archkeel.explorer.code.operations import open_code_tools

    test_file = write_sources(tmp_path, language)
    (tmp_path / ".archkeel.json").unlink()
    commit_tree(tmp_path)
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(tmp_path, None), release_core, False, None, lease)
        tests = api.code_search("", scope="tests")["items"]
        assert {item["path"] for item in tests} == {test_file}, tests
        assert {item["name"] for item in tests} >= {"checks"}, tests
        callers = api.code_search("total", scope="calls")["items"]
        assert test_file in {item["path"] for item in callers}, callers


def test_java_only_in_a_test_set_does_not_make_a_kotlin_build_ambiguous(
    release_core: Path, tmp_path: Path
) -> None:
    """The production scope decides the language; the Java test file is stated, not unseen."""
    fixture = "src/jvmTest/java/shop/Fixture.java"
    files = {
        "build.gradle.kts": "",
        "src/jvmMain/kotlin/shop/Order.kt": "package shop\nclass Order\n",
        fixture: "package shop;\nclass Fixture {}\n",
    }
    for path, text in files.items():
        (tmp_path / path).parent.mkdir(parents=True, exist_ok=True)
        (tmp_path / path).write_text(text, encoding="utf-8")
    project_contract(tmp_path)
    commit_tree(tmp_path)
    result = json.loads(command(release_core, tmp_path, "--json").stdout)
    assert result["status"] == "PASS", result
    scope = result["frame"]["self_test"]["collect"]["request"]["scope"]
    assert scope["roots"] == ["src/jvmMain/kotlin/shop", "src/jvmTest/java/shop"], scope
    assert fixture in result["frame"]["excluded_sources"], result["frame"]
