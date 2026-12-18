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

import json
from pathlib import Path

import pytest
from test_cli_core_only_scan import command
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
    files = {**BASE, "pubspec.yaml": "name: shop\n"}
    result = verdict(release_core, project(tmp_path, files))
    assert rows(result) == decided(), result["frame"]["explained"]


def test_old_dart_versions_preserve_violations_and_syntax_errors(
    release_core: Path, tmp_path: Path
) -> None:
    # Step B counter-examples after removing Dart SDK and language-override gates:
    # valid old/edge Dart code passes clean, forbidden imports FAIL, broken syntax stays UNKNOWN.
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
    assert rows(clean_pre_ns) == decided()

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
    assert rows(forbid_pre_ns)["FORBID"] == "FAIL"
    assert rows(forbid_pre_ns)["CYCLES"] == "FAIL"
    assert rows(forbid_pre_ns)["REQUIRES"] == "FAIL"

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

    # Clean @dart= overrides and Dart 3.x constructs pass cleanly; broken syntax stays UNKNOWN.
    for tag, src in [
        ("2_9_clean", "// @dart=2.9\nclass Model { String s; }\n"),
        (
            "2_9_dart3",
            "// @dart=2.9\nlate final int x = 1;\nfinal r = (1, a: 2);\n"
            "int f((int, int) p) => switch (p) { (var a, var b) => a + b };\nclass Model {}\n",
        ),
        ("1_9", "// @dart=1.9\nclass Model {}\n"),
        ("foo", "// @dart=foo\nclass Model {}\n"),
        ("in_string", "const s = '''\n// @dart=2.0\n''';\nclass Model {}\n"),
        ("huge_999", f"// @dart={'9' * 4301}.0\nclass Model {{}}\n"),
    ]:
        res = verdict(
            release_core,
            project(tmp_path / tag, {**BASE, "lib/domain/model.dart": src}),
        )
        assert rows(res) == decided(), (tag, res["frame"]["explained"])

    for tag, src in [
        ("2_9_forbid", "// @dart=2.9\nimport '../data/repo.dart';\nclass Model { String s; }\n"),
        ("1_9_forbid", "// @dart=1.9\nimport '../data/repo.dart';\nclass Model {}\n"),
        (
            "foo_forbid",
            "// @dart=foo\nimport '../data/repo.dart';\nclass Model {}\n",
        ),
        (
            "pre212_ident",
            "import '../data/repo.dart';\nint late = 1;\nint required = 2;\nclass Model {}\n",
        ),
    ]:
        res = verdict(
            release_core,
            project(tmp_path / tag, {**BASE, "lib/domain/model.dart": src}),
        )
        assert rows(res)["FORBID"] == "FAIL", (tag, res["frame"]["explained"])

    broken_2_9 = verdict(
        release_core,
        project(
            tmp_path / "2_9_broken",
            {**BASE, "lib/domain/model.dart": "// @dart=2.9\nclass Model {\n"},
        ),
    )
    all_unknown(broken_2_9)
    assert "syntax errors prevent complete source facts" in str(
        broken_2_9["frame"]["collection_gaps"]
    )

    # Non-constraint sdk text passes; malformed pubspec YAML still refuses (exit 2).
    bad_sdk = verdict(
        release_core,
        project(
            tmp_path / "bad_sdk",
            {**BASE, "pubspec.yaml": "name: shop\nenvironment:\n  sdk: bad_constraint\n"},
        ),
    )
    assert rows(bad_sdk) == decided()

    malformed_root = project(
        tmp_path / "malformed_pubspec",
        {
            **BASE,
            "pubspec.yaml": "name: shop\nenvironment:\n  sdk: ^3.0.0\n  sdk: ^3.1.0\n",
        },
    )
    refused = command(release_core, malformed_root, "--json", verb="validate")
    assert refused.returncode == 2


def test_parity_r4_version_gate_counter_examples(release_core: Path, tmp_path: Path) -> None:
    # Additional Step A probes for Dart Parity Batch R4: @dart=2.7, pubspec SDK forms,
    # 20-digit overflow, trailing @dart=2.0, old library/part/deferred syntax, and Dart 3.10 syntax.
    clean_2_7 = verdict(
        release_core,
        project(
            tmp_path / "2_7_clean",
            {
                **BASE,
                "lib/domain/model.dart": "// @dart=2.7\nclass Model { String s; Model(this.s); }\n",
            },
        ),
    )
    assert rows(clean_2_7) == decided()

    forbid_2_7 = verdict(
        release_core,
        project(
            tmp_path / "2_7_forbid",
            {
                **BASE,
                "lib/domain/model.dart": (
                    "// @dart=2.7\nimport '../data/repo.dart';\nclass Model { String s; }\n"
                ),
            },
        ),
    )
    assert rows(forbid_2_7)["FORBID"] == "FAIL"
    assert rows(forbid_2_7)["CYCLES"] == "FAIL"
    assert rows(forbid_2_7)["REQUIRES"] == "FAIL"

    broken_2_7 = verdict(
        release_core,
        project(
            tmp_path / "2_7_broken",
            {**BASE, "lib/domain/model.dart": "// @dart=2.7\nclass Model {\n"},
        ),
    )
    all_unknown(broken_2_7)
    assert "syntax errors prevent complete source facts" in str(
        broken_2_7["frame"]["collection_gaps"]
    )

    for tag, sdk in [
        ("sdk_2_10", "^2.10.0"),
        ("sdk_3_13", "^3.13.0"),
        ("sdk_gt312_lt4", "'>3.12.0 <4.0.0'"),
        ("sdk_non_ascii_digits", "^٣.٤.٠"),
        ("sdk_nbsp", '"\u00a0^3.4.0"'),
    ]:
        res = verdict(
            release_core,
            project(
                tmp_path / tag,
                {
                    **BASE,
                    "pubspec.yaml": f"name: shop\nenvironment:\n  sdk: {sdk}\n",
                    "lib/domain/model.dart": "import '../data/repo.dart';\nclass Model {}\n",
                },
            ),
        )
        assert rows(res)["FORBID"] == "FAIL", (tag, res["frame"]["explained"])

    for tag, src in [
        ("after_code", "import '../data/repo.dart';\nclass Model {}\n// @dart=2.0\n"),
        (
            "overflow_20",
            "// @dart=99999999999999999999.0\nimport '../data/repo.dart';\nclass Model {}\n",
        ),
        (
            "dot_shorthand_forbid",
            "import '../data/repo.dart';\nenum E { a, b }\nE pick() => .a;\nclass Model {}\n",
        ),
    ]:
        res = verdict(
            release_core,
            project(tmp_path / tag, {**BASE, "lib/domain/model.dart": src}),
        )
        assert rows(res)["FORBID"] == "FAIL", (tag, res["frame"]["explained"])

    old_lib = verdict(
        release_core,
        project(
            tmp_path / "old_lib_part_forbid",
            {
                **BASE,
                "lib/domain/model.dart": (
                    "library shop_domain;\n"
                    "import '../data/repo.dart' deferred as d;\n"
                    "part 'part_a.dart';\n"
                    "class Model {}\n"
                ),
                "lib/domain/part_a.dart": "part of shop_domain;\nclass PartA {}\n",
            },
        ),
    )
    assert rows(old_lib)["FORBID"] == "FAIL", old_lib["frame"]["explained"]

    dot_clean = verdict(
        release_core,
        project(
            tmp_path / "dot_shorthand_clean",
            {**BASE, "lib/domain/model.dart": "enum E { a, b }\nE pick() => .a;\nclass Model {}\n"},
        ),
    )
    assert rows(dot_clean) == decided(), dot_clean["frame"]["explained"]


def test_parity_r3_counter_examples_keep_unknown_and_fail(
    release_core: Path, tmp_path: Path
) -> None:
    # Unclosed block comments and invalid UTF-8 bytes must keep every rule UNKNOWN.
    for tag, src in [
        ("unclosed_nested", "class Model {}\n/* a /* b */\n"),
        ("unclosed_trailing", "final x = 1 /* unclosed"),
        ("unclosed_after_closed", "/* ok */ /*"),
        ("unclosed_hiding_import", "class Model {} /* import '../data/repo.dart';"),
        ("bad_utf8_comment", b"// \xff\xfe\nclass Model {}\n"),
        ("bad_utf8_string", b"var s = '\xff';\n"),
        ("uppercase_raw_uri", "import R'a$b.dart';\nclass Model {}\n"),
    ]:
        res = verdict(
            release_core,
            project(tmp_path / tag, {**BASE, "lib/domain/model.dart": src}),
        )
        all_unknown(res)

    # Interpolated, empty, or malformed-escape URIs must keep domain rules UNKNOWN (never PASS).
    for tag, src in [
        ("interp_simple", "import '$a.dart';\nconst a = 'b';\nclass Model {}\n"),
        ("interp_braced", "import '${a}.dart';\nconst a = 'b';\nclass Model {}\n"),
        ("interp_nested", "import '${'foo'}.dart';\nclass Model {}\n"),
        ("interp_adjacent", "import '../data/' '$b.dart';\nconst b = 'repo';\n"),
        ("interp_cond", "import 'stub.dart' if (dart.library.io) '$x.dart';\n"),
        ("unknown_escape", "import 'a\\q.dart';\nclass Model {}\n"),
        ("empty_uri", "import '';\nclass Model {}\n"),
    ]:
        files = {**BASE, "lib/domain/stub.dart": "const s = 1;\n", "lib/domain/model.dart": src}
        res = verdict(release_core, project(tmp_path / tag, files))
        assert rows(res)["FORBID"] == "UNKNOWN", (tag, res["frame"]["explained"])
        assert res["status"] == "UNKNOWN" and res["exit_code"] == 3, tag

    # Valid forbidden imports with Unicode 14 emoji, annotations, or adjacent literal URIs FAIL.
    for tag, src in [
        ("unicode14_forbid", "import '../data/repo.dart';\n// \U0001fae0\nclass Model {}\n"),
        ("annotated_forbid", "@Deprecated('x')\nimport '../data/repo.dart';\nclass Model {}\n"),
        ("adjacent_forbid", "import /* c */ '../data/' 'repo.dart';\nclass Model {}\n"),
    ]:
        res = verdict(
            release_core,
            project(tmp_path / tag, {**BASE, "lib/domain/model.dart": src}),
        )
        assert rows(res)["FORBID"] == "FAIL", (tag, res["frame"]["explained"])
        assert rows(res)["CYCLES"] == "FAIL", tag
        assert rows(res)["REQUIRES"] == "FAIL", tag

    # Step B fixes: Unicode 15+ chars and `'${'/*'}'` pass clean; forbidden imports with them FAIL;
    # raw-string URIs with literal `$` resolve (never DartUriNotLiteral) and `\x0c` is non-blank.
    for tag, src in [
        ("unicode15_clean", "class Model { final s = '\U0001fae8'; }\n"),
        ("interp_comment_clean", "var s = '${'/*'}';\nclass Model {}\n"),
    ]:
        res = verdict(
            release_core,
            project(tmp_path / tag, {**BASE, "lib/domain/model.dart": src}),
        )
        assert rows(res) == decided(), (tag, res["frame"]["explained"])

    for tag, src in [
        ("unicode15_forbid", "import '../data/repo.dart';\n// \U0001fae8\nclass Model {}\n"),
        ("interp_comment_forbid", "import '../data/repo.dart';\nvar s = '${'/*'}';\n"),
        ("raw_uri_forbid", "import r'../data/repo.dart';\nclass Model {}\n"),
    ]:
        res = verdict(
            release_core,
            project(tmp_path / tag, {**BASE, "lib/domain/model.dart": src}),
        )
        assert rows(res)["FORBID"] == "FAIL", (tag, res["frame"]["explained"])

    raw_dollar_missing = verdict(
        release_core,
        project(
            tmp_path / "raw_dollar_missing",
            {**BASE, "lib/domain/model.dart": "import r'a$b.dart';\nclass Model {}\n"},
        ),
    )
    assert rows(raw_dollar_missing)["FORBID"] == "UNKNOWN"
    gaps_text = json.dumps(raw_dollar_missing["frame"]["collection_gaps"])
    assert "DartTargetMissing" in gaps_text
    assert "DartUriNotLiteral" not in gaps_text

    # Form feed (`\x0c\n`) is valid whitespace to tree-sitter-dart and passes cleanly.
    formfeed_clean = verdict(
        release_core,
        project(tmp_path / "formfeed_clean", {**BASE, "lib/domain/extra.dart": "\x0c\n"}),
    )
    assert rows(formfeed_clean) == decided(), formfeed_clean["frame"]["explained"]
