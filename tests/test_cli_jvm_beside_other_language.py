# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""#3038 B2: a project of another language beside a JVM build with production code is ambiguous.

Without archkeel.toml the start refuses and asks for a declared scan. Main detected no Java or
Kotlin project, so it checked the other language and gave a verdict.
"""

import json
from pathlib import Path

import pytest
from test_cli_core_only_scan import command
from test_cli_jvm_zero_config import write

JAVA = {"src/main/java/shop/A.java": "package shop;\nclass A {}\n"}
KOTLIN = {"src/main/kotlin/shop/A.kt": "package shop\nclass A\n"}
PYTHON = {"pyproject.toml": "[project]\nname = 'shop'\n", "shop/__init__.py": "", "shop/a.py": ""}
PROJECTS = {
    "python, java": {**PYTHON, "pom.xml": "", **JAVA},
    "python, kotlin": {**PYTHON, "build.gradle": "", **KOTLIN},
    "typescript, java": {
        "package.json": '{"name": "shop"}',
        "tsconfig.json": "{}",
        "src/a.ts": "export const a = 1;\n",
        "build.gradle": "",
        **JAVA,
    },
    "rust, java": {
        "Cargo.toml": '[package]\nname = "shop"\nversion = "0.1.0"\nedition = "2021"\n',
        "src/lib.rs": "",
        "build.gradle": "",
        **JAVA,
    },
    "dart, java": {"pubspec.yaml": "name: shop\n", "lib/a.dart": "", "build.gradle": "", **JAVA},
}


@pytest.mark.parametrize("languages", sorted(PROJECTS))
def test_a_jvm_build_with_production_code_beside_another_language_is_ambiguous(
    release_core: Path, tmp_path: Path, languages: str
) -> None:
    write(tmp_path, PROJECTS[languages], rule=False)
    doc = json.loads(command(release_core, tmp_path, "--json").stdout)
    message = doc["refusal"]["message"]
    assert f"ambiguous project layout ({languages})" in message, message
    assert "declare scan" in message, message


def test_a_jvm_build_with_java_only_in_tests_does_not_change_the_start(
    release_core: Path, tmp_path: Path
) -> None:
    files = {**PYTHON, "build.gradle": "", "src/test/java/shop/ATest.java": "package shop;\n"}
    write(tmp_path, files, rule=False)
    doc = json.loads(command(release_core, tmp_path, "--json").stdout)
    assert "frame" in doc, doc
