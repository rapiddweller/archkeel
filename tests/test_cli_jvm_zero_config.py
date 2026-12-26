# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""#3038: a Maven or Gradle project opens without archkeel.toml.

The Java and Kotlin producers detect the production source sets of the standard layout. The
package directory that every production source shares is the namespace, so module names stay
package names. A production scan reads no test source, also below a declared root, and lists each
test file in `excluded_sources` (AD-4099); Discovery reads the test sets as test code. Kotlin
supports no import rule, so its tests check the scope only.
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


def write(
    root: Path,
    files: dict[str, str],
    *,
    rule: bool | None,
    scan: dict[str, Any] | None = None,
    rules: list[dict[str, Any]] | None = None,
) -> None:
    """Write the files; `rule` None writes no contract, False a contract without rules."""
    for path, text in files.items():
        (root / path).parent.mkdir(parents=True, exist_ok=True)
        (root / path).write_text(text, encoding="utf-8")
    if rule is not None:
        (root / "docs").mkdir(exist_ok=True)
        (root / "docs/target.md").write_text("# Target\n", encoding="utf-8")
        contract: dict[str, Any] = {
            "schema": "archkeel-contract-6",
            "id": "shop",
            "decided_by": "architect",
            "responsibilities": ["Process orders."],
            "rules": (rules or [BOUNDARY]) if rule else [],
        }
        if scan is not None:
            contract["scan"] = scan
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


def excluded(found: dict[str, Any]) -> list[str]:
    """The listed excluded files; the frame has no key when nothing is left out."""
    files: list[str] = found.get("excluded_sources", [])
    return files


def selected(found: dict[str, Any]) -> list[str]:
    files: list[str] = found["coverage"][0]["selected_files"]
    return files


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
    assert scope(found)["roots"] == ["src/main/java/shop"], scope(found)
    assert scope(found)["namespace"] == "shop", scope(found)
    assert found["excluded_sources"] == [probe], found["excluded_sources"]


def test_a_gradle_kotlin_build_opens_without_archkeel_toml(
    release_core: Path, tmp_path: Path
) -> None:
    probe = "src/jvmTest/kotlin/shop/Probe.kt"
    files = {
        "build.gradle.kts": "",
        "src/jvmMain/kotlin/shop/orders/Order.kt": "package shop.orders\nclass Order\n",
        "src/jvmMain/kotlin/shop/stock/Stock.kt": "package shop.stock\nclass Stock\n",
        probe: "package shop\nclass Probe\n",
    }
    write(tmp_path, files, rule=False)
    found = frame(release_core, tmp_path)
    assert scope(found)["roots"] == ["src/jvmMain/kotlin/shop"], scope(found)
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
    assert scope(found)["roots"] == ["src/jvmMain/kotlin/shop"], scope(found)
    assert found["excluded_sources"] == [fixture], found["excluded_sources"]


def test_a_test_only_module_is_listed_in_a_multi_module_build(
    release_core: Path, tmp_path: Path
) -> None:
    """A module without a production set gives no root; its test files are still stated."""
    files = {
        "pom.xml": "",
        "core/pom.xml": "",
        "core/src/main/java/shop/orders/Order.java": "package shop.orders;\nclass Order {}\n",
        "core/src/main/java/shop/stock/Stock.java": STOCK_JAVA,
        "it/pom.xml": "",
        "it/src/test/java/shop/OrderIT.java": "package shop;\nclass OrderIT {}\n",
    }
    write(tmp_path, files, rule=False)
    found = frame(release_core, tmp_path)
    assert scope(found)["roots"] == ["core/src/main/java/shop"], scope(found)
    assert found["excluded_sources"] == ["it/src/test/java/shop/OrderIT.java"]


@pytest.mark.parametrize("set_name", ["latest", "contest"])
def test_a_set_with_a_similar_name_is_production_code_without_archkeel_toml(
    release_core: Path, tmp_path: Path, set_name: str
) -> None:
    use = f"src/{set_name}/java/shop/orders/Use.java"
    files = {
        "pom.xml": "",
        "src/main/java/shop/stock/Stock.java": STOCK_JAVA,
        use: "package shop.orders;\nimport shop.stock.Stock;\nclass Use {}\n",
    }
    write(tmp_path, files, rule=True)
    found = frame(release_core, tmp_path)
    assert f"src/{set_name}/java/shop" in scope(found)["roots"], scope(found)
    assert boundary(found) == "FAIL", found["rules"]
    assert use not in excluded(found), excluded(found)
    assert use in selected(found), selected(found)


def test_a_project_below_a_tests_directory_has_no_production_source(
    release_core: Path, tmp_path: Path
) -> None:
    """A limit (#3067): the path is judged from the repository root, so `tests/` makes every file
    a test source. No production source is left, so the default start detects no project; main
    gives the same refusal."""
    files = {
        "tests/demo/pom.xml": "",
        "tests/demo/src/main/java/shop/orders/Order.java": (
            "package shop.orders;\nimport shop.stock.Stock;\nclass Order {}\n"
        ),
        "tests/demo/src/main/java/shop/stock/Stock.java": STOCK_JAVA,
    }
    write(tmp_path, files, rule=True)
    result = command(release_core, tmp_path, "--json")
    assert "no deterministic single-language project found" in result.stdout + result.stderr, result


USE = "import shop.stock.Stock;\nclass Use {}\n"
MAIN = "src/jvmMain/java/shop"
DECLARED = {
    "build.gradle.kts": "",
    f"{MAIN}/stock/Stock.java": STOCK_JAVA,
    f"{MAIN}/orders/Order.java": "package shop.orders;\nclass Order {}\n",
}


def declare(root: Path, files: dict[str, str], roots: list[str], namespace: str, how: str) -> None:
    """Write the files with a scan in `archkeel.toml` or in the `scan` of `.archkeel.json`."""
    scan = {"language": "java", "roots": roots, "namespace": namespace}
    if how == "toml":
        files = {
            **files,
            "archkeel.toml": "[scan]\n"
            + "".join(f"{key} = {json.dumps(value)}\n" for key, value in scan.items()),
        }
    write(root, files, rule=True, scan=scan if how == "contract" else None)


@pytest.mark.parametrize("how", ["toml", "contract"])
@pytest.mark.parametrize(
    "folder",
    [
        "src/jvmMain/java/shop/orders/LoadTest",
        "src/jvmMain/java/shop/orders/fooTest",
        "src/latest/java/shop/orders",
        "src/contest/java/shop/orders",
        "lib/fooTest/java/shop/orders",
    ],
)
def test_a_production_directory_with_a_test_like_name_is_checked(
    release_core: Path, tmp_path: Path, folder: str, how: str
) -> None:
    use = f"{folder}/Use.java"
    package = folder.split("/java/", 1)[1].replace("/", ".")
    set_root = folder.split("/java/", 1)[0] + "/java/shop"
    files = {**DECLARED, use: f"package {package};\n{USE}"}
    declare(tmp_path, files, sorted({MAIN, set_root}), "shop", how)
    found = frame(release_core, tmp_path)
    assert boundary(found) == "FAIL", found["rules"]
    assert use not in excluded(found), excluded(found)
    assert use in selected(found), selected(found)


@pytest.mark.parametrize("how", ["toml", "contract"])
@pytest.mark.parametrize("set_root", ["src/jvmTest/java/shop", "src/test/java/shop"])
def test_a_declared_root_in_a_test_set_gives_no_production_file(
    release_core: Path, tmp_path: Path, set_root: str, how: str
) -> None:
    """Verification checks production sources only (AD-4099): a declared test root is stated."""
    use = f"{set_root}/orders/Use.java"
    files = {**DECLARED, use: f"package shop.orders;\n{USE}"}
    declare(tmp_path, files, sorted({MAIN, set_root}), "shop", how)
    found = frame(release_core, tmp_path)
    assert use in found["excluded_sources"], found["excluded_sources"]
    assert boundary(found) == "PASS", found["rules"]


def test_a_rule_only_on_a_declared_test_root_names_the_excluded_sources(
    release_core: Path, tmp_path: Path
) -> None:
    """The rule side lies only in the test root: UNKNOWN, and the reason names the exclusion."""
    fixtures = "src/jvmTest/java/shop/fixtures/Fixture.java"
    files = {**DECLARED, fixtures: f"package shop.fixtures;\n{USE}"}
    rule = {**BOUNDARY, "source": "shop.fixtures", "target": "shop.stock"}
    toml = '[scan]\nlanguage = "java"\nroots = ["src/jvmMain/java/shop", "src/jvmTest/java/shop"]\n'
    write(
        tmp_path, {**files, "archkeel.toml": toml + 'namespace = "shop"\n'}, rule=True, rules=[rule]
    )
    found = frame(release_core, tmp_path)
    assert fixtures in found["excluded_sources"], found["excluded_sources"]
    assert boundary(found) == "UNKNOWN", found["rules"]
    reasons = [hold["reason"] for hold in found["rule_holds"]["BOUNDARY"]]
    assert any("selects only sources that the scan leaves out" in r for r in reasons), reasons
    assert not any("the rule BOUNDARY selects no module" in r for r in reasons), reasons


@pytest.mark.parametrize("how", ["toml", "contract"])
@pytest.mark.parametrize("roots", [["src"], ["."], ["src/jvmMain/java", "src/jvmTest/java"]])
def test_every_root_reads_production_and_lists_the_test_files(
    release_core: Path, tmp_path: Path, roots: list[str], how: str
) -> None:
    """Java needs a namespace, so these roots give no package module names and the rule decides
    nothing: the test checks which files the scan states."""
    files = {
        **DECLARED,
        "src/jvmTest/java/shop/orders/Use.java": f"package shop.orders;\n{USE}",
        "src/test/java/shop/Other.java": "package shop;\nclass Other {}\n",
    }
    declare(tmp_path, files, roots, "app", how)
    found = frame(release_core, tmp_path)
    assert found["excluded_sources"] == [
        "src/jvmTest/java/shop/orders/Use.java",
        "src/test/java/shop/Other.java",
    ], found["excluded_sources"]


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
        callers = api.code_search("total", scope="calls", answer="complete")["items"]
        assert test_file in {item["path"] for item in callers}, callers


@pytest.mark.parametrize("side", ["source", "target"])
def test_a_rule_only_on_test_code_names_the_excluded_sources_without_archkeel_toml(
    release_core: Path, tmp_path: Path, side: str
) -> None:
    """B3: a test set file outside the roots keeps its package, so the reason names AD-4099."""
    fixture = "src/test/java/shop/fx/F.java"
    files = {
        "pom.xml": "",
        "src/main/java/shop/stock/Stock.java": STOCK_JAVA,
        "src/main/java/shop/orders/Order.java": "package shop.orders;\nclass Order {}\n",
        fixture: "package shop.fx;\nimport shop.stock.Stock;\nclass F {}\n",
    }
    write(tmp_path, files, rule=True, rules=[{**BOUNDARY, side: "shop.fx"}])
    found = frame(release_core, tmp_path)
    assert fixture in excluded(found), excluded(found)
    assert boundary(found) == "UNKNOWN", found["rules"]
    reasons = [hold["reason"] for hold in found["rule_holds"]["BOUNDARY"]]
    assert any("selects only sources that the scan leaves out" in r for r in reasons), reasons
    assert not any("the rule BOUNDARY selects no module" in r for r in reasons), reasons
