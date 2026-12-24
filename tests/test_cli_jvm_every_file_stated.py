# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""#3038 B1: without archkeel.toml, a JVM scan states every tracked Java and Kotlin file.

ArchKeel selects the roots here, so each tracked file of either JVM language is selected, or
listed in `excluded_sources` as test code or a multi-release source, or named by the refusal.
A file in none of these places can hide a violation behind a PASS: both languages compile in
the same build.
"""

import json
import subprocess
from pathlib import Path
from typing import Any

import pytest
from test_cli_core_only_scan import command
from test_cli_jvm_zero_config import STOCK_JAVA, write

USE = "package shop.orders;\nimport shop.stock.Stock;\nclass Use {}\n"
MAIN = "src/main/java/shop"
MAVEN = {
    "pom.xml": "",
    f"{MAIN}/stock/Stock.java": STOCK_JAVA,
    f"{MAIN}/orders/Order.java": "package shop.orders;\nclass Order {}\n",
}
GRADLE = {"build.gradle": "", **{k: v for k, v in MAVEN.items() if k != "pom.xml"}}
RENAMED = 'include(":b")\nproject(":b").buildFileName = "b.gradle.kts"\n'

# The position of one more file beside a clean project, and the files that the case adds.
CASES: dict[str, dict[str, str]] = {
    "module without a build file": {**MAVEN, "b/src/main/java/shop/orders/Use.java": USE},
    "Gradle module with a renamed build file": {
        **GRADLE,
        "settings.gradle.kts": RENAMED,
        "b/b.gradle.kts": "",
        "b/src/main/java/shop/orders/Use.java": USE,
    },
    **{
        f"module in a directory named {name}": {
            **MAVEN,
            f"{name}/pom.xml": "",
            f"{name}/src/main/java/shop/orders/Use.java": USE,
        }
        for name in ["build", "dist", "target", "fixtures", "test", "tests"]
    },
    "flat src beside src/main/java": {**MAVEN, "src/shop/orders/Use.java": USE},
    "custom source/java": {**GRADLE, "source/java/shop/orders/Use.java": USE},
    "src/main/scala": {**GRADLE, "src/main/scala/shop/orders/Use.java": USE},
    "src/main/generated": {**GRADLE, "src/main/generated/shop/orders/Use.java": USE},
    "release directory without a java directory": {
        **MAVEN,
        "src/extra/java21/shop/orders/Use.java": USE,
    },
    "second project without a build file": {**MAVEN, "tools/src/shop/orders/Use.java": USE},
    "release directory of the test set": {
        **MAVEN,
        "src/test/java11/shop/orders/UseTest.java": USE,
    },
    "release directory beside src/main/java": {
        **MAVEN,
        "src/main/java21/shop/orders/Use.java": USE,
    },
    "test set": {**MAVEN, "src/test/java/shop/orders/UseTest.java": USE},
    "production set with a test-like name": {**MAVEN, "src/latest/java/shop/orders/Use.java": USE},
    "Kotlin file beside a detected Java project": {
        **MAVEN,
        "src/shop/orders/Use.kt": "package shop.orders\nimport shop.stock.Stock\n",
    },
}


def tracked(root: Path) -> list[str]:
    listed = subprocess.check_output(["git", "ls-files", "*.java", "*.kt"], cwd=root, text=True)
    return listed.split()


def stated(core: Path, root: Path) -> dict[str, Any]:
    """Each tracked JVM file and where the run states it, or the refusal text."""
    doc = json.loads(command(core, root, "--json").stdout)
    files = tracked(root)
    frame = doc.get("frame")
    if frame is None:
        message: str = (doc.get("refusal") or {}).get("message", "")
        return {"refusal": message, "files": files}
    selected = {path for part in frame["coverage"] for path in part.get("selected_files", [])}
    excluded = set(frame.get("excluded_sources", []))
    return {
        "unstated": [path for path in files if path not in selected | excluded],
        "rule": frame["rules"]["BOUNDARY"][1],
    }


@pytest.mark.parametrize("case", sorted(CASES))
def test_every_tracked_jvm_file_is_read_listed_or_named(
    release_core: Path, tmp_path: Path, case: str
) -> None:
    write(tmp_path, CASES[case], rule=True)
    found = stated(release_core, tmp_path)
    if "refusal" in found:
        outside = [path for path in found["files"] if not path.startswith(f"{MAIN}/")]
        assert outside, found
        assert all(path in found["refusal"] for path in outside), found
        assert "declare scan" in found["refusal"], found
    else:
        assert found["unstated"] == [], found


KOTLIN = {
    "build.gradle.kts": "",
    "src/jvmMain/kotlin/shop/stock/Stock.kt": "package shop.stock\nclass Stock\n",
}


@pytest.mark.parametrize(
    "probe",
    ["src/shop/orders/Use.kt", "src/shop/orders/Use.java"],
    ids=["kotlin", "java beside kotlin"],
)
def test_a_jvm_file_outside_the_kotlin_roots_is_named(
    release_core: Path, tmp_path: Path, probe: str
) -> None:
    package = "package shop.orders" + (";" if probe.endswith(".java") else "") + "\n"
    write(tmp_path, {**KOTLIN, probe: package}, rule=False)
    result = command(release_core, tmp_path, "--json")
    message = json.loads(result.stdout).get("refusal", {}).get("message", "")
    assert probe in message, result
    assert ".java or .kt" in message, message


def test_a_production_set_of_the_other_jvm_language_stays_ambiguous(
    release_core: Path, tmp_path: Path
) -> None:
    files = {**MAVEN, "src/main/kotlin/shop/orders/Use.kt": "package shop.orders\n"}
    write(tmp_path, files, rule=False)
    message = json.loads(command(release_core, tmp_path, "--json").stdout)["refusal"]["message"]
    assert "ambiguous project layout (java, kotlin)" in message, message


def test_a_stray_java_file_beside_a_python_project_keeps_the_python_scan(
    release_core: Path, tmp_path: Path
) -> None:
    """No JVM project is detected without a production source set, as on main."""
    files = {
        "pyproject.toml": "[project]\nname = 'shop'\n",
        "shop/__init__.py": "",
        "shop/a.py": "X = 1\n",
        "pom.xml": "",
        "tools/X.java": "class X {}\n",
    }
    write(tmp_path, files, rule=False)
    doc = json.loads(command(release_core, tmp_path, "--json").stdout)
    assert "frame" in doc, doc
    assert doc["frame"]["self_test"]["collect"]["request"]["scope"]["roots"] == ["."], doc


def test_the_refusal_names_five_files_and_the_count(release_core: Path, tmp_path: Path) -> None:
    extra = {f"tools/src/shop/orders/Use{n}.java": USE.replace("Use", f"Use{n}") for n in range(7)}
    write(tmp_path, {**MAVEN, **extra}, rule=True)
    message = json.loads(command(release_core, tmp_path, "--json").stdout)["refusal"]["message"]
    assert "7 " in message, message
    assert sum(path in message for path in extra) == 5, message
