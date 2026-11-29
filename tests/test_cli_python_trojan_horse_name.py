# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-1052: a declaration names a gap site by its name, through the release core.

Consumer: a CI job that reads the row of each rule and the exit code. Contract 3.20.0 lets a
`trojan_horse_reach` record name its site by `name` instead of a form. A matched declaration lets
the rules
decide and says "PASS under N declared reaches"; a moved site, a twin site and a binding that
another module can reach are named defects and apply nothing. Python 3.12 runs the truth of each
plant: the declared reach must not hide an import that really happens.
"""

from __future__ import annotations

import json
import re
import subprocess
import sys
import time
from pathlib import Path
from typing import Any

from core_support import runtime_status, runtime_statuses
from test_cli_native_python_imports import command, rows
from test_cli_python_gap_effects import ON_FILES
from test_cli_python_trojan_horse_reach import (
    assert_doors_pass_with_open_windows,
    declaration,
    scanned,
    with_statement,
)

VERSION = "3.20.0"
MODEL = "src/app/service/model.py"
PAGE = "src/app/client/page.py"
# Pickle bytes that import `app.service.secret` and read `KEY`: a real import through `pickle`.
BLOB = "b'capp.service.secret\\nKEY\\n.'"


def named(**fields: Any) -> dict[str, Any]:
    record = declaration(id="D-NAME", name="__self__", line=1) | fields
    del record["trojan_horse"]
    return record


def pickle_declaration() -> dict[str, Any]:
    return named(id="D-PICKLE", name="pickle")


def run(
    root: Path, files: dict[str, str], declared: list[dict[str, Any]], binary: Path
) -> dict[str, Any]:
    return scanned(binary, root, files, declared, version=VERSION)


def imports_secret(root: Path) -> bool:
    code = (
        "import sys; sys.path.insert(0, 'src'); import app.client.page; "
        "print('app.service.secret' in sys.modules)"
    )
    done = subprocess.run(
        [sys.executable, "-I", "-c", code], cwd=root, capture_output=True, text=True, check=True
    )
    return done.stdout.strip() == "True"


def test_a_trojan_horse_string_is_declared_by_name_and_the_pass_says_so(
    release_core: Path, tmp_path: Path
) -> None:
    files = {MODEL: "KEY = '__self__'\n"}
    undeclared = run(tmp_path / "a", files, [], release_core)
    assert "UNKNOWN" in set(rows(undeclared).values()), undeclared

    result = run(tmp_path / "b", files, [named()], release_core)
    assert_doors_pass_with_open_windows(result)
    (row,) = result["frame"]["trojan_horse_reach"]
    assert row["trojan_horse"] == "__self__" and row["rationale"], row
    text = command(release_core, tmp_path / "b", "--text").stdout
    assert "PASS under 1 declared reach" in text, text


def test_a_moved_site_is_unmatched_and_a_twin_needs_a_count(
    release_core: Path, tmp_path: Path
) -> None:
    moved = run(tmp_path / "a", {MODEL: "KEY = '__self__'\n"}, [named(line=2)], release_core)
    kinds = {gap["kind"] for gap in moved["gaps"]}
    assert "trojan_horse_reach.unmatched" in kinds and moved["exit_code"] == 2, moved["gaps"]
    assert "PASS" not in {v for k, v in runtime_statuses(moved).items() if k not in ON_FILES}

    twin = {MODEL: "KEY = ('__self__', '__self__')\n"}
    one = run(tmp_path / "b", twin, [named()], release_core)
    assert "trojan_horse_reach.ambiguous" in {gap["kind"] for gap in one["gaps"]}, one["gaps"]
    two = run(tmp_path / "c", twin, [named(count=2)], release_core)
    assert_doors_pass_with_open_windows(two)
    three = run(tmp_path / "d", twin, [named(count=3)], release_core)
    assert "trojan_horse_reach.unmatched" in {gap["kind"] for gap in three["gaps"]}, three["gaps"]


def test_a_declared_import_that_another_module_reaches_by_attribute_applies_nothing(
    release_core: Path, tmp_path: Path
) -> None:
    declared = [pickle_declaration()]
    attribute = f"import app.service.model as model\nmodel.pickle.loads({BLOB})\n"
    for name, use in {
        "attribute": attribute,
        "from-import": f"from app.service.model import pickle\npickle.loads({BLOB})\n",
    }.items():
        root = tmp_path / name
        result = run(root, {MODEL: "import pickle\n", PAGE: use}, declared, release_core)
        # Python imports the forbidden module through the declared name.
        assert imports_secret(root)
        assert runtime_status(result["frame"], "CLIENT-NO-SECRET") != "PASS", name
        kinds = {gap["kind"] for gap in result["gaps"]}
        assert "trojan_horse_reach.invalid" in kinds, (name, result["gaps"])


def test_a_declared_import_that_no_module_reaches_applies(
    release_core: Path, tmp_path: Path
) -> None:
    declared = [pickle_declaration()]
    page = "import app.service.model as model\nVALUE = model.VALUE\n"
    files = {MODEL: "import pickle\nVALUE = 1\n", PAGE: page}
    result = run(tmp_path, files, declared, release_core)
    assert_doors_pass_with_open_windows(result)


def test_a_fail_that_rests_on_a_declared_load_says_so_and_an_observed_one_does_not(
    release_core: Path, tmp_path: Path
) -> None:
    declared = [named(module="app.client.page", line=2, loads=["app.service.secret"])]
    page = "import app.service.model as model\nKEY = '__self__'\n"
    result = run(tmp_path / "a", {PAGE: page}, declared, release_core)
    assert rows(result)["CLIENT-NO-SECRET"] == "FAIL", result
    assert result["frame"]["fail_from_declared_reach"] == {"CLIENT-NO-SECRET": ["D-NAME"]}
    text = command(release_core, tmp_path / "a", "--text").stdout
    assert "FAIL from a declared reach: CLIENT-NO-SECRET (declared by D-NAME)" in text, text

    seen = page + "import app.service.secret\n"
    result = run(tmp_path / "b", {PAGE: seen}, declared, release_core)
    assert rows(result)["CLIENT-NO-SECRET"] == "FAIL", result
    assert "fail_from_declared_reach" not in result["frame"], result["frame"]


def test_a_covers_list_clears_the_exposure_of_the_modules_it_names_and_no_other(
    release_core: Path, tmp_path: Path
) -> None:
    """AD-1056: `covers` names the modules whose use of the bound name the contract accepts."""
    harmless = "import app.service.model as model\nSIZE = len(model.pickle.dumps(1))\n"
    declared = [pickle_declaration() | {"covers": ["app.client"]}]
    covered = run(
        tmp_path / "covered", {MODEL: "import pickle\n", PAGE: harmless}, declared, release_core
    )
    assert not imports_secret(tmp_path / "covered"), "the covered use really loads nothing"
    assert_doors_pass_with_open_windows(covered)
    (row,) = covered["frame"]["trojan_horse_reach"]
    assert row["covered"] == ["app.client.page"] and row["covered_count"] == 1, row
    text = command(release_core, tmp_path / "covered", "--text").stdout
    assert "1 declarations cover 1 modules in all." in text, text
    assert "D-PICKLE covers 1 modules, trusted not to hand the bound name" in text, text

    # A module that `covers` does not name stays refused, and Python really imports the module.
    attribute = f"import app.service.model as model\nmodel.pickle.loads({BLOB})\n"
    other = [pickle_declaration() | {"covers": ["app.other"]}]
    root = tmp_path / "uncovered"
    refused = run(root, {MODEL: "import pickle\n", PAGE: attribute}, other, release_core)
    assert imports_secret(root)
    assert runtime_status(refused["frame"], "CLIENT-NO-SECRET") != "PASS", refused
    assert "trojan_horse_reach.invalid" in {gap["kind"] for gap in refused["gaps"]}, refused["gaps"]
    assert "covered" not in json.dumps(refused["frame"].get("trojan_horse_reach", [])), refused


def test_a_module_that_reads_any_attribute_by_a_computed_name_is_exposed(
    release_core: Path, tmp_path: Path
) -> None:
    """AD-1058: `getattr(m, 'pick' + 'le')`, `m.__dict__[n]` and `vars(m)[n]` reach the bound name.

    The importer builds the name at run time, so no attribute or text of it is in the scan. The
    declaration on `import pickle` is refused, and Python really imports the secret module.
    """
    declared = [pickle_declaration()]
    head = "import app.service.model as model\nn = 'pick' + 'le'\n"
    plants = {
        "getattr": f"{head}getattr(model, n).loads({BLOB})\n",
        "dict": f"{head}model.__dict__[n].loads({BLOB})\n",
        "vars": f"{head}vars(model)[n].loads({BLOB})\n",
        "getattribute": f"{head}model.__getattribute__(n).loads({BLOB})\n",
    }
    for name, use in plants.items():
        root = tmp_path / name
        result = run(root, {MODEL: "import pickle\n", PAGE: use}, declared, release_core)
        assert imports_secret(root), name
        assert runtime_status(result["frame"], "CLIENT-NO-SECRET") != "PASS", name
        assert "trojan_horse_reach.invalid" in {gap["kind"] for gap in result["gaps"]}, name
        assert "assuming" not in result["frame"], (name, result["frame"])


def test_a_plain_import_of_the_same_name_elsewhere_is_no_use_of_the_binding(
    release_core: Path, tmp_path: Path
) -> None:
    """AD-1058: another module's own `import pickle` is its own site, not a use of the binding."""
    other = "src/app/service/other.py"
    first = pickle_declaration()
    second = named(id="D-OTHER", name="pickle", module="app.service.other")
    files = {MODEL: "import pickle\n", other: "import pickle\nSIZE = 1\n"}
    result = run(tmp_path, files, [first, second], release_core)

    assert_doors_pass_with_open_windows(result)
    assert {row["id"] for row in result["frame"]["trojan_horse_reach"]} == {"D-PICKLE", "D-OTHER"}


def test_the_module_may_use_its_binding_only_as_an_attribute_base(
    release_core: Path, tmp_path: Path
) -> None:
    """AD-1058: `pickle.dumps(...)` in the module keeps the declaration; each other load refuses."""
    base = "import pickle\n"
    for name, model, applied in [
        ("base", base + "def f(b):\n    return pickle.loads(b)\n", True),
        ("value", base + "HELPER = pickle\n", False),
    ]:
        result = run(tmp_path / name, {MODEL: model}, [pickle_declaration()], release_core)
        kinds = {gap["kind"] for gap in result["gaps"]}
        assert ("trojan_horse_reach.invalid" not in kinds) == applied, (name, kinds)


def anchored(**fields: Any) -> dict[str, Any]:
    """A declaration of the string `__self__` that is anchored by its scope (AD-1480)."""
    return named(scope="", line=1) | fields


def kinds(result: dict[str, Any]) -> set[str]:
    return {gap["kind"] for gap in result["gaps"]}


def hashed(
    root: Path, files: dict[str, str], record: dict[str, Any], binary: Path
) -> dict[str, Any]:
    """`record` with the statement hash that the collector states for its site."""
    return with_statement(binary, root, files, record, VERSION)


def test_an_edit_above_an_anchored_site_keeps_the_declaration_and_an_old_one_stops(
    release_core: Path, tmp_path: Path
) -> None:
    """The line is a hint when the record has a scope and a hash; with a line only it is exact."""
    original = {MODEL: "KEY = '__self__'\n"}
    record = hashed(tmp_path / "p", original, anchored(), release_core)
    edited = {MODEL: "# one line\n\n\nKEY = '__self__'\n"}
    moved = run(tmp_path / "a", edited, [record], release_core)
    assert_doors_pass_with_open_windows(moved)
    assert "trojan_horse_reach.unmatched" not in kinds(moved)
    (row,) = moved["frame"]["trojan_horse_reach"]
    assert row["id"] == "D-NAME"

    old = run(tmp_path / "b", edited, [named(line=1)], release_core)
    assert "trojan_horse_reach.unmatched" in kinds(old) and old["exit_code"] == 2
    assert "PASS" not in {v for k, v in runtime_statuses(old).items() if k not in ON_FILES}


def test_a_record_with_a_scope_and_no_statement_is_invalid_and_never_applies(
    release_core: Path, tmp_path: Path
) -> None:
    """A name in a scope does not show that the code of the site is the code that was reviewed."""
    original = {MODEL: "def build():\n    return eval('1+1')\n"}
    edited = {MODEL: "def build():\n    return eval(input())\n"}
    record = declaration(id="D-EVAL", scope="build", line=2)
    for case, files in (("a", original), ("b", edited)):
        result = run(tmp_path / case, files, [record], release_core)
        assert "trojan_horse_reach.invalid" in kinds(result), case
        assert result["exit_code"] == 2, case
        assert "PASS" not in {
            v for k, v in runtime_statuses(result).items() if k not in ON_FILES
        }, case
        (gap,) = [g for g in result["gaps"] if g["kind"] == "trojan_horse_reach.invalid"]
        assert "Add the `statement`" in gap["reason"], gap["reason"]
    # A record with a line only keeps today's exact-line behavior.
    exact = declaration(id="D-EVAL", line=2)
    result = run(tmp_path / "c", original, [exact], release_core)
    assert "trojan_horse_reach.invalid" not in kinds(result), result["gaps"]


def test_a_site_in_another_function_is_a_named_gap_and_never_a_pass(
    release_core: Path, tmp_path: Path
) -> None:
    files = {MODEL: "def build():\n    return '__self__'\n"}
    # The declaration anchors the module level; the site is in `build`.
    result = run(tmp_path / "a", files, [anchored(statement="0" * 16)], release_core)
    assert "trojan_horse_reach.unmatched" in kinds(result) and result["exit_code"] == 2
    assert "PASS" not in {v for k, v in runtime_statuses(result).items() if k not in ON_FILES}
    (gap,) = [g for g in result["gaps"] if g["kind"] == "trojan_horse_reach.unmatched"]
    assert "scope build" in gap["reason"], gap["reason"]
    # The anchor of the function applies, wherever its line is.
    record = hashed(tmp_path / "p", files, anchored(scope="build", line=40), release_core)
    again = run(tmp_path / "b", files, [record], release_core)
    assert_doors_pass_with_open_windows(again)


def test_two_sites_in_one_scope_need_the_count_and_a_change_of_their_number_is_a_gap(
    release_core: Path, tmp_path: Path
) -> None:
    def twin(number: int) -> dict[str, str]:
        body = "".join("    '__self__'\n" for _ in range(number))
        return {MODEL: f"def build():\n{body}"}

    probe = anchored(scope="build", line=90, count=2)
    declared = [hashed(tmp_path / "p", twin(2), probe, release_core)]
    assert_doors_pass_with_open_windows(run(tmp_path / "a", twin(2), declared, release_core))
    three = run(tmp_path / "b", twin(3), declared, release_core)
    assert "trojan_horse_reach.ambiguous" in kinds(three)
    one = run(tmp_path / "c", twin(1), declared, release_core)
    assert "trojan_horse_reach.unmatched" in kinds(one)
    for result in (three, one):
        assert "PASS" not in {v for k, v in runtime_statuses(result).items() if k not in ON_FILES}


def test_a_deleted_site_and_a_new_one_elsewhere_do_not_share_a_declaration(
    release_core: Path, tmp_path: Path
) -> None:
    """The declared site is gone; another function now holds the same text."""
    original = {MODEL: "def build():\n    return '__self__'\n"}
    declared = [hashed(tmp_path / "p", original, anchored(scope="build", line=2), release_core)]
    first = run(tmp_path / "a", original, declared, release_core)
    assert_doors_pass_with_open_windows(first)
    second = {MODEL: "def other():\n    return '__self__'\n"}
    result = run(tmp_path / "b", second, declared, release_core)
    assert "trojan_horse_reach.unmatched" in kinds(result) and result["exit_code"] == 2
    assert "PASS" not in {v for k, v in runtime_statuses(result).items() if k not in ON_FILES}


FORMULA = "def build():\n    return eval('1+1')\n"


def evaluated(**fields: Any) -> dict[str, Any]:
    """A declaration of the `eval` of `build` that is anchored by its scope (AD-1480)."""
    return declaration(id="D-EVAL", scope="build", line=2, **fields)


def stated(root: Path, files: dict[str, str], binary: Path) -> str:
    """The hash that the collector states for the `eval` site, read from the unmatched row."""
    result = run(root, files, [evaluated(statement="0" * 16)], binary)
    (gap,) = [g for g in result["gaps"] if g["kind"] == "trojan_horse_reach.unmatched"]
    match = re.search(r"statement ([0-9a-f]{16})", gap["reason"])
    assert match, gap["reason"]
    return match.group(1)


def test_a_statement_hash_survives_an_edit_above_and_a_blank_edit_of_the_site(
    release_core: Path, tmp_path: Path
) -> None:
    files = {MODEL: FORMULA}
    hashed = stated(tmp_path / "a", files, release_core)
    declared = [evaluated(statement=hashed)]
    assert_doors_pass_with_open_windows(run(tmp_path / "b", files, declared, release_core))
    above = {MODEL: "# one\n\n\n" + FORMULA}
    assert_doors_pass_with_open_windows(run(tmp_path / "c", above, declared, release_core))
    spaced = {MODEL: "def build():\n    return eval(  '1+1'  # same\n    )\n"}
    assert_doors_pass_with_open_windows(run(tmp_path / "d", spaced, declared, release_core))


def test_an_edit_of_the_declared_site_makes_the_declaration_unmatched(
    release_core: Path, tmp_path: Path
) -> None:
    """e2: `eval('1+1')` is declared; the site becomes `eval(input())`. e3: the site is deleted
    and another `eval(input())` appears in the same function. Neither is a PASS."""
    hashed = stated(tmp_path / "a", {MODEL: FORMULA}, release_core)
    declared = [evaluated(statement=hashed)]
    edited = {
        "e2": "def build():\n    return eval(input())\n",
        "e3": "def build():\n    x = 1\n    return eval(input())\n",
        "args": "def build():\n    return eval('1+2')\n",
        "moved": "def other():\n    return eval('1+1')\n",
    }
    for name, text in edited.items():
        result = run(tmp_path / name, {MODEL: text}, declared, release_core)
        assert "trojan_horse_reach.unmatched" in kinds(result), name
        assert result["exit_code"] == 2, name
        assert "PASS" not in {
            v for k, v in runtime_statuses(result).items() if k not in ON_FILES
        }, name
    # A record without a hash keeps the match by scope: nothing widens for an old contract.
    legacy = run(tmp_path / "old", {MODEL: edited["e2"]}, [evaluated()], release_core)
    assert "trojan_horse_reach.unmatched" not in kinds(legacy)


def test_a_hash_covers_an_annotation_text_and_a_statement_outside_a_call(
    release_core: Path, tmp_path: Path
) -> None:
    """The hash must pin the code of each site, not only of a call (review of AD-1480)."""
    long_comment = "# " + "x" * 400 + "\n"
    cases = {
        "annotation": (
            long_comment + "def build(x: \"eval('1+1')\"):\n    return x\n",
            long_comment + 'def build(x: "eval(input())"):\n    return x\n',
            {"trojan_horse": "eval"},
            "",
        ),
        "assign": (
            "__path__ = ['safe']\n",
            "__path__ = ['other']\n",
            {"name": "__path__"},
            "",
        ),
    }
    for name, (before, after, key, scope) in cases.items():
        record = declaration(id="D-X", scope=scope, line=1, **key)
        if "name" in key:
            del record["trojan_horse"]
        probe = run(
            tmp_path / f"{name}-p",
            {MODEL: before},
            [record | {"statement": "0" * 16}],
            release_core,
        )
        found = [g for g in probe["gaps"] if g["kind"] == "trojan_horse_reach.unmatched"]
        assert found, (name, probe["gaps"])
        match = re.search(r"statement ([0-9a-f]{16})", found[0]["reason"])
        assert match, (name, found[0]["reason"])
        declared = [record | {"statement": match.group(1)}]
        same = run(tmp_path / f"{name}-s", {MODEL: before}, declared, release_core)
        assert "trojan_horse_reach.unmatched" not in kinds(same), name
        edited = run(tmp_path / f"{name}-e", {MODEL: after}, declared, release_core)
        assert "trojan_horse_reach.unmatched" in kinds(edited), name
        assert "PASS" not in {
            v for k, v in runtime_statuses(edited).items() if k not in ON_FILES
        }, name


DUNDER = "class C:\n    pass\n\n\ndef safe():\n    pass\n\n\nC.__call__ = {}\n"
GETATTR = "def {}(obj, key):\n    return getattr(obj, key)\n"


def test_a_site_that_the_walk_did_not_scope_is_named_by_its_line_only(
    release_core: Path, tmp_path: Path
) -> None:
    """The collector builds some sites without a scope or a statement (review of AD-1480). A record
    that names a scope or a hash never applies to them; a record with an exact line still does."""
    stated = [named(name="setattr", scope="", line=9, statement="0" * 16)]
    for case, rhs in (("a", "safe"), ("b", "other")):
        result = run(tmp_path / case, {MODEL: DUNDER.format(rhs)}, stated, release_core)
        assert "trojan_horse_reach.unmatched" in kinds(result), case
        assert "PASS" not in {
            v for k, v in runtime_statuses(result).items() if k not in ON_FILES
        }, case
    exact = [named(name="setattr", line=9)]
    result = run(tmp_path / "d", {MODEL: DUNDER.format("safe")}, exact, release_core)
    assert "trojan_horse_reach.unmatched" not in kinds(result), result["gaps"]


def test_a_computed_attribute_that_moved_between_functions_is_not_matched_by_scope(
    release_core: Path, tmp_path: Path
) -> None:
    declared = [named(name="getattr", scope="", line=2, statement="0" * 16)]
    for case, name in (("a", "safe"), ("b", "other")):
        result = run(tmp_path / case, {MODEL: GETATTR.format(name)}, declared, release_core)
        assert "trojan_horse_reach.unmatched" in kinds(result), case
        assert "PASS" not in {
            v for k, v in runtime_statuses(result).items() if k not in ON_FILES
        }, case
    # The old line still names the site; a move to another line does not.
    exact = [named(name="getattr", line=2)]
    moved = {MODEL: "\n\n" + GETATTR.format("other")}
    assert "trojan_horse_reach.unmatched" not in kinds(
        run(tmp_path / "c", {MODEL: GETATTR.format("safe")}, exact, release_core)
    )
    assert "trojan_horse_reach.unmatched" in kinds(run(tmp_path / "d", moved, exact, release_core))


def test_a_statement_with_thousands_of_sites_is_hashed_once(
    release_core: Path, tmp_path: Path
) -> None:
    """Review of AD-1480: 8,000 sites in one statement took 23.5 s, plain strings 0.68 s."""
    sites = "KEYS = [" + ", ".join(["'__self__'"] * 8000) + "]\n"
    plain = "KEYS = [" + ", ".join(["'self'"] * 8000) + "]\n"
    clock = time.monotonic
    start = clock()
    run(tmp_path / "plain", {MODEL: plain}, [], release_core)
    control = clock() - start
    start = clock()
    run(tmp_path / "sites", {MODEL: sites}, [], release_core)
    assert clock() - start < control * 5 + 5
