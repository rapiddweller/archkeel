# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""#3038: a Maven or Gradle project opens without archkeel.toml.

The Java and Kotlin producers detect the main and test source sets of the standard layout. The
package directory that every source shares is the namespace, so module names stay package names.
A production scan leaves the test sets out and lists each file in `excluded_sources`; Discovery
reads them as test code. Kotlin supports no import rule, so its tests check the scope only.
"""

import json
from contextlib import ExitStack
from pathlib import Path
from typing import Any

import pytest
from corpus_support import commit_tree
from test_cli_core_only_scan import command

BOUNDARY = {
    "id": "BOUNDARY",
    "kind": "forbidden_dependency",
    "source": "shop.orders",
    "target": "shop.stock",
    "include_type_checking": True,
    "decided_by": "architect",
    "rationale": "Order code must not import the stock.",
    "provenance": ["docs/target.md"],
}


def write(root: Path, files: dict[str, str], *, rule: bool | None) -> None:
    """Write the files; `rule` None writes no contract, False a contract without rules."""
    for path, text in files.items():
        (root / path).parent.mkdir(parents=True, exist_ok=True)
        (root / path).write_text(text, encoding="utf-8")
    if rule is not None:
        (root / "docs").mkdir(exist_ok=True)
        (root / "docs/target.md").write_text("# Target\n", encoding="utf-8")
        contract = {
            "schema": "archkeel-contract-6",
            "id": "shop",
            "decided_by": "architect",
            "responsibilities": ["Process orders."],
            "rules": [BOUNDARY] if rule else [],
        }
        (root / ".archkeel.json").write_text(json.dumps(contract), encoding="utf-8")
    commit_tree(root)


def frame(core: Path, root: Path) -> dict[str, Any]:
    result = json.loads(command(core, root, "--json").stdout)
    assert "frame" in result, result
    found: dict[str, Any] = result["frame"]
    return found


def scope(found: dict[str, Any]) -> dict[str, Any]:
    roots: dict[str, Any] = found["self_test"]["collect"]["request"]["scope"]
    return roots


def boundary(found: dict[str, Any]) -> str:
    verdict: str = found["rules"]["BOUNDARY"][1]
    return verdict


STOCK_JAVA = "package shop.stock;\npublic class Stock {}\n"


@pytest.mark.parametrize(
    ("directive", "expected"), [("import shop.stock.Stock;", "FAIL"), ("", "PASS")]
)
def test_a_maven_project_opens_without_archkeel_toml(
    release_core: Path, tmp_path: Path, directive: str, expected: str
) -> None:
    probe = "src/test/java/shop/Probe.java"
    files = {
        "pom.xml": "",
        "src/main/java/shop/orders/Order.java": (
            f"package shop.orders;\n{directive}\nclass Order {{}}\n"
        ),
        "src/main/java/shop/stock/Stock.java": STOCK_JAVA,
        probe: "package shop;\nclass Probe {}\n",
    }
    write(tmp_path, files, rule=True)
    found = frame(release_core, tmp_path)
    assert boundary(found) == expected, found["rules"]
    assert scope(found)["roots"] == ["src/main/java/shop", "src/test/java/shop"], scope(found)
    assert scope(found)["namespace"] == "shop", scope(found)
    assert found["excluded_sources"] == [probe], found["excluded_sources"]


def test_a_gradle_kotlin_build_opens_without_archkeel_toml(
    release_core: Path, tmp_path: Path
) -> None:
    probe = "src/jvmTest/kotlin/shop/Probe.kt"
    files = {
        "build.gradle.kts": "",
        "src/jvmMain/kotlin/shop/orders/Order.kt": "package shop.orders\nclass Order\n",
        probe: "package shop\nclass Probe\n",
    }
    write(tmp_path, files, rule=False)
    found = frame(release_core, tmp_path)
    assert scope(found)["roots"] == ["src/jvmMain/kotlin/shop", "src/jvmTest/kotlin/shop"]
    assert scope(found)["namespace"] == "shop", scope(found)
    assert found["excluded_sources"] == [probe], found["excluded_sources"]


def test_production_java_and_kotlin_together_are_refused_by_name(
    release_core: Path, tmp_path: Path
) -> None:
    files = {
        "pom.xml": "",
        "src/main/java/shop/orders/Order.java": "package shop.orders;\nclass Order {}\n",
        "src/main/kotlin/shop/stock/Stock.kt": "package shop.stock\nclass Stock\n",
    }
    write(tmp_path, files, rule=False)
    result = command(release_core, tmp_path, "--json")
    assert "ambiguous project layout (java, kotlin)" in result.stdout + result.stderr, result


def test_java_only_in_a_test_set_does_not_make_a_kotlin_build_ambiguous(
    release_core: Path, tmp_path: Path
) -> None:
    """The production sets decide the language; the Java test file is stated, not unseen."""
    fixture = "src/jvmTest/java/shop/Fixture.java"
    files = {
        "build.gradle.kts": "",
        "src/jvmMain/kotlin/shop/Order.kt": "package shop\nclass Order\n",
        fixture: "package shop;\nclass Fixture {}\n",
    }
    write(tmp_path, files, rule=False)
    found = frame(release_core, tmp_path)
    assert scope(found)["roots"] == ["src/jvmMain/kotlin/shop", "src/jvmTest/java/shop"]
    assert fixture in found["excluded_sources"], found["excluded_sources"]


@pytest.mark.parametrize(
    ("folder", "expected"),
    [("jvmTest/java/shop/orders", "PASS"), ("jvmMain/java/shop/orders/LoadTest", "FAIL")],
)
def test_a_gradle_test_set_leaves_a_production_rule_and_is_listed(
    release_core: Path, tmp_path: Path, folder: str, expected: str
) -> None:
    """A file of a Gradle test set is no production code, also with an explicit scan.

    Before #3038 the file of `src/jvmTest/java` was read as production code and the rule was
    FAIL. A production package directory whose name ends in Test stays production code.
    """
    use = f"src/{folder}/Use.java"
    package = folder.split("/", 2)[2].replace("/", ".")
    files = {
        "build.gradle.kts": "",
        "archkeel.toml": (
            '[scan]\nlanguage = "java"\n'
            'roots = ["src/jvmMain/java/shop", "src/jvmTest/java/shop"]\nnamespace = "shop"\n'
        ),
        "src/jvmMain/java/shop/stock/Stock.java": STOCK_JAVA,
        "src/jvmMain/java/shop/orders/Order.java": "package shop.orders;\nclass Order {}\n",
        "src/jvmTest/java/shop/Probe.java": "package shop;\nclass Probe {}\n",
        use: f"package {package};\nimport shop.stock.Stock;\nclass Use {{}}\n",
    }
    write(tmp_path, files, rule=True)
    found = frame(release_core, tmp_path)
    assert boundary(found) == expected, found["rules"]
    assert (use in found["excluded_sources"]) == (expected == "PASS"), found["excluded_sources"]


SOURCES = {
    "java": {
        "pom.xml": "",
        "src/main/java/shop/orders/Order.java": (
            "package shop.orders;\npublic class Order { public int total() { return 1; } }\n"
        ),
        "src/main/java/shop/stock/Stock.java": STOCK_JAVA,
        "src/test/java/shop/orders/OrderTest.java": (
            "package shop.orders;\nimport shop.stock.Stock;\n"
            "class OrderTest { void checks() { new Order().total(); } }\n"
        ),
    },
    "kotlin": {
        "build.gradle.kts": "",
        "src/jvmMain/kotlin/shop/orders/Order.kt": (
            "package shop.orders\nclass Order { fun total() = 1 }\n"
        ),
        "src/jvmTest/kotlin/shop/orders/OrderTest.kt": (
            "package shop.orders\nclass OrderTest { fun checks() { Order().total() } }\n"
        ),
    },
}
TEST_FILES = {"java": "src/test/java/shop/orders/OrderTest.java"}
TEST_FILES["kotlin"] = "src/jvmTest/kotlin/shop/orders/OrderTest.kt"


def test_a_test_import_does_not_change_the_production_rule(
    release_core: Path, tmp_path: Path
) -> None:
    write(tmp_path, SOURCES["java"], rule=True)
    found = frame(release_core, tmp_path)
    assert boundary(found) == "PASS", found["rules"]
    assert found["excluded_sources"] == [TEST_FILES["java"]], found["excluded_sources"]


@pytest.mark.parametrize("language", ["java", "kotlin"])
def test_code_search_finds_test_definitions_and_test_callers(
    release_core: Path, tmp_path: Path, language: str
) -> None:
    from archkeel.exchange.core_binding import ProjectRoot
    from archkeel.explorer.code.operations import open_code_tools

    write(tmp_path, SOURCES[language], rule=None)
    test_file = TEST_FILES[language]
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(tmp_path, None), release_core, False, None, lease)
        tests = api.code_search("", scope="tests")["items"]
        assert {item["path"] for item in tests} == {test_file}, tests
        assert any(item["name"].endswith(".checks") for item in tests), tests
        assert all(item["is_test"] is True for item in tests), tests
        callers = api.code_search("total", scope="calls")["items"]
        assert test_file in {item["path"] for item in callers}, callers
