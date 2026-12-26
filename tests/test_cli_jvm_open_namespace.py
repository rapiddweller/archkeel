# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A detected JVM project whose sources share no package scans with an empty namespace (#3082).

Module names stay package names. An import counts only when it resolves to a project file, so an
import of a library never becomes a project dependency, and a rule that names a package that the
project does not hold stays UNKNOWN, never a silent PASS.
"""

import json
from pathlib import Path

import pytest
from corpus_support import commit_tree
from test_cli_core_only_scan import command
from test_cli_excluded_subjects import EXCLUDED_ONLY

BUILD = {"java": ("pom.xml", "<project/>"), "kotlin": ("build.gradle.kts", "")}
EXTENSION = {"java": "java", "kotlin": "kt"}


def project(root: Path, language: str, directive: str, rule: dict[str, object]) -> None:
    extension, end = EXTENSION[language], ";" if language == "java" else ""
    build, text = BUILD[language]
    files = {
        build: text,
        f"src/main/{language}/org/shop/Order.{extension}": f"package org.shop{end}\n{directive}\n"
        + ("class Order {}" if language == "java" else "class Order"),
        f"src/main/{language}/com/stock/Stock.{extension}": f"package com.stock{end}\n"
        + ("public class Stock {}" if language == "java" else "class Stock"),
    }
    for name, content in files.items():
        (root / name).parent.mkdir(parents=True, exist_ok=True)
        (root / name).write_text(content, encoding="utf-8")
    contract = {
        "schema": "archkeel-contract-6",
        "id": "shop",
        "decided_by": "architect",
        "responsibilities": ["Process orders."],
        "rules": [{**rule, "decided_by": "architect", "provenance": [build]}],
    }
    (root / ".archkeel.json").write_text(json.dumps(contract), encoding="utf-8")
    commit_tree(root)


def frame_of(release_core: Path, root: Path) -> dict[str, object]:
    result = json.loads(command(release_core, root, "--json").stdout)
    assert "frame" in result, result
    return result["frame"]


@pytest.mark.parametrize(
    ("directive", "source", "expected"),
    [
        ("import com.stock.Stock;", "org.shop", "FAIL"),
        ("", "org.shop", "PASS"),
        ("import org.slf4j.Logger;", "org.shop", "UNKNOWN"),
        ("import com.stock.Stock;", "org.shpo", "UNKNOWN"),
        ("import com.stock.Stock;", "org.slf4j", "UNKNOWN"),
    ],
)
def test_two_top_java_packages_scan_without_a_namespace(
    release_core: Path, tmp_path: Path, directive: str, source: str, expected: str
) -> None:
    rule = {
        "id": "BOUNDARY",
        "kind": "forbidden_dependency",
        "source": source,
        "target": "com.stock",
        "include_type_checking": True,
        "rationale": "Order code must not use the stock.",
    }
    project(tmp_path, "java", directive, rule)
    frame = frame_of(release_core, tmp_path)
    assert frame["rules"]["BOUNDARY"][1] == expected, (frame["rules"], frame["verification"])


def test_a_rule_on_a_test_package_names_the_excluded_side_without_a_namespace(
    release_core: Path, tmp_path: Path
) -> None:
    # The excluded test file keeps its module name, so the cause is the left-out side (#3038).
    test = tmp_path / "src/test/java/com/check/CheckTest.java"
    test.parent.mkdir(parents=True)
    test.write_text("package com.check;\nimport com.stock.Stock;\nclass CheckTest {}\n")
    rule = {
        "id": "BOUNDARY",
        "kind": "forbidden_dependency",
        "source": "com.check",
        "target": "com.stock",
        "include_type_checking": True,
        "rationale": "Checks must not use the stock.",
    }
    project(tmp_path, "java", "", rule)
    frame = frame_of(release_core, tmp_path)
    assert "src/test/java/com/check/CheckTest.java" in frame["excluded_sources"], frame
    assert frame["rules"]["BOUNDARY"][1] == "UNKNOWN", frame["rules"]
    reasons = [hold["reason"] for hold in frame["rule_holds"]["BOUNDARY"]]
    assert any(EXCLUDED_ONLY in reason for reason in reasons), reasons
    assert not any("the rule BOUNDARY selects no module" in reason for reason in reasons), reasons


def test_two_top_kotlin_packages_scan_without_a_namespace(
    release_core: Path, tmp_path: Path
) -> None:
    # Kotlin decides only `limit` rules, so the scan and its module names are the evidence here.
    rule = {
        "id": "FILE-SIZE",
        "kind": "limit",
        "source": {"include": ["src/main/kotlin/**/*.kt"], "exclude": []},
        "metric": "physical_lines",
        "unit": "file",
        "max": 10,
        "rationale": "Bound source file length.",
    }
    project(tmp_path, "kotlin", "import com.stock.Stock", rule)
    frame = frame_of(release_core, tmp_path)
    assert frame["rules"]["FILE-SIZE"][1] == "PASS", frame["rules"]
    (part,) = frame["coverage"]
    modules = {row["path"]: row["module"] for row in part["source_observations"]["files"]}
    assert modules["src/main/kotlin/org/shop/Order.kt"] == "org.shop.Order", modules
    assert modules["src/main/kotlin/com/stock/Stock.kt"] == "com.stock.Stock", modules
