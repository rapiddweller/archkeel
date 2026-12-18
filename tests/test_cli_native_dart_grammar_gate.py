# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-342, AD-4430: a Dart source that the grammar cannot parse soundly is a named gap (#1031).

Consumer: `archkeel validate` on a Dart project, through the release core. One source holds the
form and the rest of the project is clean. Each form must give UNKNOWN for each import rule, and
the collection gaps must name the file and the cause: never a silent PASS. The control source keeps
the verdict of a clean project, so the plants test the source and not a broken fixture.
"""

from __future__ import annotations

from pathlib import Path

import pytest
from test_cli_native_dart_imports import BASE, all_unknown, decided, project
from test_cli_native_python_imports import rows, verdict

# The cause that the explanation names, and the source that holds the form.
FORMS: dict[str, tuple[str, str | bytes]] = {
    "missing-brace": ("syntax errors prevent complete source facts", "class Model {\n"),
    "keywords": ("syntax errors prevent complete source facts", "class class class;\n"),
    "open-parameters": ("syntax errors prevent complete source facts", "void f( {\n"),
    "directive-without-semicolon": (
        "syntax errors prevent complete source facts",
        "import 'package:shop/data/repo.dart'\nclass Model {}\n",
    ),
    "invalid-utf8": ("syntax errors prevent complete source facts", b"class A {}\n\xff\xfe\n"),
    "future-language-version": (
        "Dart language override is outside supported range 2.12 through 3.12.",
        "// @dart=3.99\nclass Model {}\n",
    ),
    "old-language-version": (
        "Dart language override is outside supported range 2.12 through 3.12.",
        "// @dart=2.7\nclass Model {}\n",
    ),
}


def test_the_control_source_keeps_the_verdict_of_a_clean_project(
    release_core: Path, tmp_path: Path
) -> None:
    result = verdict(release_core, project(tmp_path, BASE))
    assert rows(result) == decided(), result["frame"]["explained"]


@pytest.mark.parametrize("name", sorted(FORMS))
def test_a_source_that_the_grammar_cannot_parse_soundly_is_a_named_gap(
    release_core: Path, tmp_path: Path, name: str
) -> None:
    cause, source = FORMS[name]
    files = {**BASE, "lib/domain/model.dart": source}
    result = verdict(release_core, project(tmp_path, files))
    all_unknown(result)
    named = [
        gap
        for gap in result["frame"]["collection_gaps"]
        if gap["kind"] == "exception_gap"
        and any(subject.startswith("lib/domain/model.dart:") for subject in gap["subjects"])
        and cause in gap["reason"]
    ]
    assert len(named) == 1, result["frame"]["collection_gaps"]


def test_a_pubspec_without_an_sdk_constraint_keeps_the_verdict(
    release_core: Path, tmp_path: Path
) -> None:
    # AD-342: only a constraint outside 2.12 through 3.12 is a gap; no constraint is no gap.
    files = {**BASE, "pubspec.yaml": "name: shop\n"}
    result = verdict(release_core, project(tmp_path, files))
    assert rows(result) == decided(), result["frame"]["explained"]


def test_counter_examples_baseline_for_version_gates(release_core: Path, tmp_path: Path) -> None:
    # Step A baseline on origin/main before removing Dart version gates.
    # 1. Pre-null-safety pubspec sdk constraint: clean and forbidden imports both become UNKNOWN.
    pre_ns_pubspec = "name: shop\nenvironment:\n  sdk: '>=2.10.0 <3.0.0'\n"
    clean_pre_ns = verdict(
        release_core,
        project(
            tmp_path / "pre_ns_clean",
            {
                **BASE,
                "pubspec.yaml": pre_ns_pubspec,
                "lib/domain/model.dart": "class Model { String s; Model(this.s); }\n",
            },
        ),
    )
    all_unknown(clean_pre_ns)
    assert "Dart SDK constraint is outside parser support 2.12 through 3.12" in str(
        clean_pre_ns["frame"]["collection_gaps"]
    )

    forbid_pre_ns = verdict(
        release_core,
        project(
            tmp_path / "pre_ns_forbid",
            {
                **BASE,
                "pubspec.yaml": pre_ns_pubspec,
                "lib/domain/model.dart": "import '../data/repo.dart';\nclass Model { String s; }\n",
            },
        ),
    )
    # Proven violation stands on FORBID while SdkConstraintError holds ASSIGN/CYCLES/REQUIRES.
    assert rows(forbid_pre_ns)["FORBID"] == "FAIL"
    assert rows(forbid_pre_ns)["ASSIGN"] == "UNKNOWN"

    broken_pre_ns = verdict(
        release_core,
        project(
            tmp_path / "pre_ns_broken",
            {
                **BASE,
                "pubspec.yaml": pre_ns_pubspec,
                "lib/domain/model.dart": "import '../data/repo.dart'\nclass Model {\n",
            },
        ),
    )
    all_unknown(broken_pre_ns)
    assert "syntax errors prevent complete source facts" in str(
        broken_pre_ns["frame"]["collection_gaps"]
    )

    # 2. // @dart=2.9 (clean, forbidden, Dart 3.x): all UNKNOWN with LanguageVersionError.
    for tag, src in [
        ("2_9_clean", "// @dart=2.9\nclass Model { String s; }\n"),
        ("2_9_forbid", "// @dart=2.9\nimport '../data/repo.dart';\nclass Model { String s; }\n"),
        (
            "2_9_dart3",
            "// @dart=2.9\nlate final int x = 1;\nfinal r = (1, a: 2);\n"
            "int f((int, int) p) => switch (p) { (var a, var b) => a + b };\nclass Model {}\n",
        ),
        ("1_9", "// @dart=1.9\nclass Model {}\n"),
        ("in_string", "const s = '''\n// @dart=2.0\n''';\nclass Model {}\n"),
        ("huge_999", f"// @dart={'9' * 4301}.0\nclass Model {{}}\n"),
        ("2_9_broken", "// @dart=2.9\nclass Model {\n"),
    ]:
        res = verdict(
            release_core,
            project(tmp_path / tag, {**BASE, "lib/domain/model.dart": src}),
        )
        all_unknown(res)
        assert "Dart language override is outside supported range 2.12 through 3.12." in str(
            res["frame"]["collection_gaps"]
        ), tag

    # 3. Unparseable // @dart=foo already passes clean and fails forbidden on origin/main.
    foo_clean = verdict(
        release_core,
        project(
            tmp_path / "foo_clean",
            {**BASE, "lib/domain/model.dart": "// @dart=foo\nclass Model {}\n"},
        ),
    )
    assert rows(foo_clean) == decided()

    foo_forbid = verdict(
        release_core,
        project(
            tmp_path / "foo_forbid",
            {
                **BASE,
                "lib/domain/model.dart": (
                    "// @dart=foo\nimport '../data/repo.dart';\nclass Model {}\n"
                ),
            },
        ),
    )
    assert rows(foo_forbid)["FORBID"] == "FAIL"

    # 4. Pre-2.12 contextual keywords without @dart= (late/required as identifiers) parse cleanly.
    pre212_ident = verdict(
        release_core,
        project(
            tmp_path / "pre212_ident",
            {
                **BASE,
                "lib/domain/model.dart": (
                    "import '../data/repo.dart';\n"
                    "int late = 1;\nint required = 2;\nclass Model {}\n"
                ),
            },
        ),
    )
    assert rows(pre212_ident)["FORBID"] == "FAIL"

    # 5. Invalid sdk constraint gives UNKNOWN; malformed pubspec YAML refuses (exit 2).
    bad_sdk = verdict(
        release_core,
        project(
            tmp_path / "bad_sdk",
            {**BASE, "pubspec.yaml": "name: shop\nenvironment:\n  sdk: bad_constraint\n"},
        ),
    )
    all_unknown(bad_sdk)
    assert "Dart SDK constraint is malformed" in str(bad_sdk["frame"]["collection_gaps"])

    malformed_root = project(
        tmp_path / "malformed_pubspec",
        {
            **BASE,
            "pubspec.yaml": "name: shop\nenvironment:\n  sdk: ^3.0.0\n  sdk: ^3.1.0\n",
        },
    )
    from test_cli_core_only_scan import command

    refused = command(release_core, malformed_root, "--json", verb="validate")
    assert refused.returncode == 2
