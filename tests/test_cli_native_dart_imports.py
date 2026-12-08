# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-468: Dart import rules through the release core and the default shell."""

from __future__ import annotations

import json
import os
import subprocess
from pathlib import Path
from typing import Any

import pytest
from corpus_support import commit_tree
from test_cli_core_only_scan import command
from test_cli_native_python_imports import RULE, rows, verdict
from v6_projects import project as v6_project
from v6_tree import node

PUBSPEC = "name: shop\nenvironment:\n  sdk: ^3.4.0\n"
BASE = {
    "pubspec.yaml": PUBSPEC,
    "lib/domain/model.dart": "class Model {}\n",
    "lib/data/repo.dart": "import 'package:shop/domain/model.dart';\n",
}
RULES = ["FORBID", "ASSIGN", "CYCLES", "REQUIRES", "FIXED-RUNTIME-LOAD", "WINDOWS-ACCEPTED"]
GRAPH = (
    "# Provenance\n\n<!-- archkeel-component-graph -->\n```mermaid\nflowchart LR\n"
    '    n_0["domain"]\n    n_1["data"]\n    n_1 --> n_0\n```\n'
)


def contract_rules() -> list[dict[str, Any]]:
    return [
        {
            **RULE,
            "id": "FORBID",
            "kind": "forbidden_dependency",
            "source": "shop.domain",
            "target": "shop.data",
            "include_type_checking": True,
        },
        {**RULE, "id": "ASSIGN", "kind": "complete_assignment", "source": "shop"},
        {**RULE, "id": "CYCLES", "kind": "no_component_cycles"},
        {**RULE, "id": "REQUIRES", "kind": "complete_requires"},
    ]


def project(root: Path, files: dict[str, str | bytes], *, extra: str = "") -> Path:
    """A marker-6 Dart project: the nodes `domain` and `data` own the two directories of `lib`."""
    # AD-466: the core binds each provenance file of the contract and its drawn graph.
    written = {"p": GRAPH, **files}
    grant = {
        "component": "domain",
        "rationale": "Use it.",
        "through": [],
        "modules": ["shop.domain.model"],
    }
    nodes = {
        "lib/domain": node("domain", modules=["shop.domain.model"]),
        "lib/data": node("data", requires=[grant]),
    }
    owned = {
        directory: found
        for directory, found in nodes.items()
        if any(name.startswith(directory + "/") for name in written)
    }
    tree = v6_project(root, "dart", written, rules=contract_rules(), nodes=owned)
    if extra:
        (tree / "archkeel.toml").write_text((tree / "archkeel.toml").read_text() + extra)
        commit_tree(tree)
    return tree


def _commit(root: Path) -> None:
    env = {
        **os.environ,
        "GIT_AUTHOR_NAME": "t",
        "GIT_AUTHOR_EMAIL": "t@t",
        "GIT_COMMITTER_NAME": "t",
        "GIT_COMMITTER_EMAIL": "t@t",
    }
    for step in (["init", "-q"], ["add", "-A"], ["commit", "-qm", "init"]):
        subprocess.run(["git", "-C", str(root), *step], check=True, env=env)


def decided() -> dict[str, str]:
    """Each rule PASS: the package map of a package without a local dependency is complete, so
    the cycle rule has its receipt (AD-800; before, AD-500 kept it UNKNOWN)."""
    return dict.fromkeys(RULES, "PASS")


def all_unknown(result: dict[str, Any]) -> None:
    assert rows(result) == dict.fromkeys(RULES, "UNKNOWN"), result["frame"]["explained"]
    assert result["status"] == "UNKNOWN" and result["exit_code"] == 2


@pytest.mark.parametrize("verb", ["validate", "report"])
def test_a_clean_dart_project_passes_each_import_rule(
    release_core: Path, tmp_path: Path, verb: str
) -> None:
    result = verdict(release_core, project(tmp_path, BASE), verb)
    assert rows(result) == decided(), result["frame"]["explained"]
    # AD-800: the survey proves its package map, so the cycle rule and the run pass.
    assert result["status"] == "PASS" and result["exit_code"] == 0


def test_dart_refuses_symbol_rules(release_core: Path, tmp_path: Path) -> None:
    root = project(tmp_path, BASE)
    path = root / ".archkeel.json"
    contract = json.loads(path.read_text())
    contract["rules"].append(
        {**RULE, "id": "TYPES", "kind": "boundary_types", "source": "shop.domain"}
    )
    path.write_text(json.dumps(contract))
    result = command(release_core, root, "--json", verb="validate")
    assert result.returncode == 2
    assert "TYPES" in result.stdout
    assert "removed in 5.0" in result.stdout


def test_an_isolate_import_without_a_uri_loader_is_a_window(
    release_core: Path, tmp_path: Path
) -> None:
    files = {**BASE, "lib/data/x.dart": "import 'dart:isolate';\n"}
    result = verdict(release_core, project(tmp_path, files))
    assert rows(result)["WINDOWS-ACCEPTED"] == "FAIL"
    assert result["status"] == "FAIL" and result["exit_code"] == 1
    windows = result["frame"]["windows"]["WINDOWS-ACCEPTED"]
    window = next(window for window in windows if "dart:isolate" in window["cause"])
    assert any(
        {"path": "lib/data/x.dart", "line": 1}.items() <= result["frame"]["locations"][site].items()
        for site in window["evidence"]
    )


@pytest.mark.parametrize("deferred", [False, True])
def test_a_forbidden_dart_import_fails_with_its_file(
    release_core: Path, tmp_path: Path, deferred: bool
) -> None:
    directive = "import '../data/repo.dart'"
    source = f"{directive};\nclass Model {{}}\n"
    if deferred:
        source = f"{directive} deferred as repo;\nFuture<void> load() => repo.loadLibrary();\n"
    files = {**BASE, "lib/domain/model.dart": source}
    result = verdict(release_core, project(tmp_path, files))
    assert rows(result)["FORBID"] == "FAIL"
    assert rows(result)["CYCLES"] == "FAIL"
    assert rows(result)["REQUIRES"] == "FAIL"
    assert rows(result)["FIXED-RUNTIME-LOAD"] == "PASS"
    assert "lib/domain/model.dart" in json.dumps(result["frame"]["violations"]) + json.dumps(
        result["frame"]["locations"]
    )


@pytest.mark.parametrize(("cycle", "expected"), [(False, "PASS"), (True, "FAIL")])
def test_component_cycles_have_a_receipt_for_a_single_dart_package(
    release_core: Path, tmp_path: Path, cycle: bool, expected: str
) -> None:
    # AD-800: the package map of a package with no local dependency is complete, so the cycle
    # rule has its receipt. Truth: `dart analyze` accepts both trees.
    files = {
        **BASE,
        "lib/domain/model.dart": (
            "import '../data/repo.dart';\nclass Model { Repo? repo; }\n"
            if cycle
            else "class Model {}\n"
        ),
        "lib/data/repo.dart": "import '../domain/model.dart';\nclass Repo { Model? model; }\n",
    }
    result = verdict(release_core, project(tmp_path, files))
    assert rows(result)["CYCLES"] == expected, result["frame"]["explained"]


def test_a_part_in_the_component_of_its_library_passes(release_core: Path, tmp_path: Path) -> None:
    files = {
        **BASE,
        "lib/data/repo.dart": "import 'package:shop/domain/model.dart';\npart 'repo_part.dart';\n",
        "lib/data/repo_part.dart": "part of 'repo.dart';\n",
    }
    result = verdict(release_core, project(tmp_path, files))
    assert rows(result) == decided(), result["frame"]["explained"]


def test_a_part_file_in_another_directory_reads_pass_for_each_rule(
    release_core: Path, tmp_path: Path
) -> None:
    """Flagged: a part file of another component read UNKNOWN in the flat contract; it reads PASS.

    A Dart part file holds no `import` directive (the part owns the imports of its library), so it
    adds no edge, and a v6 node owns a directory, not a library. The file belongs to the library
    `lib/data/repo.dart`; its directory node `domain` does not decide the library's edges.
    Not claimed: UNKNOWN for a part file that lies in the directory of another component.
    """
    files = {
        **BASE,
        "lib/data/repo.dart": "import 'package:shop/domain/model.dart';\n"
        "part '../domain/repo_part.dart';\n",
        "lib/domain/repo_part.dart": "part of '../data/repo.dart';\n",
    }
    result = verdict(release_core, project(tmp_path, files))
    assert rows(result) == decided(), result["frame"]["explained"]


def test_a_part_file_that_spawns_an_isolate_still_fails_the_window_rule(
    release_core: Path, tmp_path: Path
) -> None:
    """Control for the part-file PASS above: a part file has no `import`, so the window of its
    `Isolate.spawn` is the `dart:isolate` import of its library. WINDOWS-ACCEPTED FAILs there;
    the other rules stay PASS (per rule). `forbidden_construct` has no Dart form in 5.0, so the
    part-file construct plant has no verdict to pin."""
    files = {
        **BASE,
        "lib/data/repo.dart": "import 'dart:isolate';\n"
        "import 'package:shop/domain/model.dart';\n"
        "part '../domain/repo_part.dart';\n",
        "lib/domain/repo_part.dart": "part of '../data/repo.dart';\n"
        "void go() { Isolate.spawn(run, 1); }\nvoid run(int x) {}\n",
    }
    result = verdict(release_core, project(tmp_path, files))
    assert rows(result) == {**decided(), "WINDOWS-ACCEPTED": "FAIL"}, result["frame"]["explained"]
    assert (result["status"], result["exit_code"]) == ("FAIL", 1)
    [window] = result["frame"]["windows"]["WINDOWS-ACCEPTED"]
    assert "dart:isolate" in window["cause"]
    [site] = [result["frame"]["locations"][item] for item in window["evidence"]]
    assert (site["path"], site["line"]) == ("lib/data/repo.dart", 1)


DENSE = "var x = [" + "1," * 70_000 + "];\n"
GAPS: dict[str, dict[str, str]] = {
    "DartTargetMissing": {"lib/data/x.dart": "import 'gone.dart';\n"},
    "DartTargetNotSelected": {
        "lib/data/x.dart": "import '../../tool/t.dart';\n",
        "tool/t.dart": "",
    },
    "DartTargetOutside": {"lib/data/x.dart": "import '../../../x.dart';\n"},
    "DartTargetIsPart": {
        "lib/data/x.dart": "part 'p.dart';\n",
        "lib/data/p.dart": "part of 'x.dart';\n",
        "lib/data/y.dart": "import 'p.dart';\n",
    },
    "DartTargetUnparsed": {"lib/data/x.dart": "class {", "lib/data/y.dart": "import 'x.dart';\n"},
    "DartUnsupportedUri": {"lib/data/x.dart": "import 'http://x/a.dart';\n"},
    "DartUriNotLiteral": {"lib/data/x.dart": "import '$a.dart';\nconst a = 'b';\n"},
    "DartMirrors": {"lib/data/x.dart": "import 'dart:mirrors';\n"},
    "DartIsolate": {
        "lib/data/x.dart": "import 'dart:isolate';\nvoid f() { Isolate.spawnUri(uri, [], null); }\n"
    },
    "DartPartUnowned": {"lib/data/p.dart": "part of 'repo.dart';\n"},
    "DartPartNotPart": {"lib/data/x.dart": "part 'y.dart';\n", "lib/data/y.dart": ""},
    "DartPartConflict": {
        "lib/data/x.dart": "part 'p.dart';\n",
        "lib/data/y.dart": "part 'p.dart';\n",
        "lib/data/p.dart": "part of 'x.dart';\n",
    },
    # AD-800: a workspace that the survey cannot read, and a pubspec that it reads only word by
    # word, keep a whole-scope gap.
    "DartWorkspace": {"pubspec.yaml": PUBSPEC + "workspace:\n  - pkgs/a\n"},
    "DartPathDependency": {
        "pubspec.yaml": PUBSPEC + 'dependencies:\n  core:\n    "pa\\x74h": ../core\n'
    },
    "DartLocalPackage": {
        "pubspec.yaml": PUBSPEC + "dependencies:\n  core:\n    path: ../core\n",
        "lib/data/x.dart": "import 'package:core/c.dart';\n",
    },
    "DartUndeclaredPackage": {
        "pubspec.yaml": PUBSPEC + "dependencies:\n  core:\n    path: ../core\n",
        "lib/data/x.dart": "import 'package:meta/meta.dart';\n",
    },
    "DartNestedPackage": {"lib/data/inner/pubspec.yaml": "name: inner\n"},
    "DartPackageConfig": {"package_config.json": "{}"},
    "DartParseBudget": {"lib/data/x.dart": DENSE},
}


# AD-634: these gaps state an effect on the code of every library: the files and their names
# stay known, so the rule on the files has its verdict.
EVERY_LIBRARY = {"DartWorkspace", "DartPathDependency", "DartPackageConfig"}
# These sites in `shop.data.x` leave the code of that library unknown. `FORBID` reads the edges
# of `shop.domain` only, so it decides too. Each other gap can put code or a file in a library
# that it does not name: it holds each rule.
OWN_LIBRARY = {
    "DartTargetMissing",
    "DartTargetNotSelected",
    "DartTargetOutside",
    "DartUnsupportedUri",
    "DartUriNotLiteral",
    "DartMirrors",
    "DartIsolate",
    "DartLocalPackage",
    "DartUndeclaredPackage",
}


@pytest.mark.parametrize("name", sorted(GAPS))
def test_each_survey_gap_holds_each_rule_that_reads_it(
    release_core: Path, tmp_path: Path, name: str
) -> None:
    result = verdict(release_core, project(tmp_path, {**BASE, **GAPS[name]}))
    if name in EVERY_LIBRARY | OWN_LIBRARY:
        expected = {
            **dict.fromkeys(RULES, "UNKNOWN"),
            "ASSIGN": "PASS",
            "FIXED-RUNTIME-LOAD": "PASS",
            "WINDOWS-ACCEPTED": "PASS",
        }
        if name in OWN_LIBRARY:
            expected["FORBID"] = "PASS"
        if name in {"DartMirrors", "DartIsolate"}:
            expected.update(dict.fromkeys(("FORBID", "CYCLES", "REQUIRES"), "PASS"))
            expected["WINDOWS-ACCEPTED"] = "FAIL"
        assert rows(result) == expected, result["frame"]["explained"]
        if name in {"DartMirrors", "DartIsolate"}:
            assert result["status"] == "FAIL" and result["exit_code"] == 1
        else:
            assert result["status"] == "UNKNOWN" and result["exit_code"] == 2
    else:
        all_unknown(result)
    assert name in json.dumps(result["frame"]["collection_gaps"]), result["frame"]["scope"]


def test_the_gap_plants_cover_each_survey_gap_name() -> None:
    record = Path(__file__).parents[1] / "docs/architecture/decisions"
    text = next(record.glob("ad-454-*.md")).read_text()
    named = {line.split("`")[1] for line in text.splitlines() if line.startswith("| `Dart")}
    assert named == set(GAPS)


@pytest.mark.parametrize("exclude", [False, True])
def test_dart_test_scope_is_explicit_and_visible(
    release_core: Path, tmp_path: Path, exclude: bool
) -> None:
    files = {
        **BASE,
        "lib/domain/model_test.dart": "import '../data/repo.dart';\n",
        "lib/domain/latest.dart": "class Latest {}\n",
        "lib/domain/test/helper.dart": "class Helper {}\n",
    }
    extra = "exclude_test_sources = true\n" if exclude else ""
    root = project(tmp_path, files, extra=extra)
    result = verdict(release_core, root)
    assert rows(result)["FORBID"] == ("PASS" if exclude else "FAIL")
    paths = result["frame"].get("excluded_sources", [])
    expected = ["lib/domain/model_test.dart", "lib/domain/test/helper.dart"] if exclude else []
    assert paths == expected
    if exclude:
        text = command(release_core, root, "--text").stdout
        assert "Excluded test sources:" in text
        assert all(path in text for path in paths)
        page = root / "report.html"
        report = command(release_core, root, "--output", str(page), verb="report")
        assert report.returncode == 0, report.stdout + report.stderr
        html = page.read_text()
        assert "Excluded test sources:" in html
        assert all(path in html for path in paths)


def test_dart_import_into_excluded_test_is_unknown(release_core: Path, tmp_path: Path) -> None:
    files = {
        **BASE,
        "lib/domain/model.dart": "import '../data/repo_test.dart';\nclass Model {}\n",
        "lib/data/repo_test.dart": "class Repo {}\n",
    }
    root = project(tmp_path, files, extra="exclude_test_sources = true\n")
    result = verdict(release_core, root)
    assert rows(result)["FORBID"] == "UNKNOWN"
    assert result["status"] == "UNKNOWN"
    assert "lib/data/repo_test.dart" in json.dumps(result["frame"]["collection_gaps"])


def test_excluded_invalid_and_colliding_paths_are_visible(
    release_core: Path, tmp_path: Path
) -> None:
    files = {
        **BASE,
        "lib/domain/a-test.dart": "class A {}\n",
        "lib/domain/a_test.dart": "class TestA {}\n",
        "lib/domain/test/9helper.dart": "class Helper {}\n",
    }
    root = project(tmp_path, files, extra="exclude_test_sources = true\n")
    result = verdict(release_core, root)
    assert result["status"] == "PASS", result["frame"].get("collection_gaps")
    assert result["frame"]["excluded_sources"] == [
        "lib/domain/a_test.dart",
        "lib/domain/test/9helper.dart",
    ]
    text = command(release_core, root, "--text").stdout
    assert all(path in text for path in result["frame"]["excluded_sources"])


def test_excluded_paths_with_the_same_name_keep_both_roots(
    release_core: Path, tmp_path: Path
) -> None:
    files = {
        **BASE,
        "lib/test/9helper.dart": "",
        "other/test/9helper.dart": "",
    }
    root = project(tmp_path, files, extra="exclude_test_sources = true\n")
    config = root / "archkeel.toml"
    config.write_text(config.read_text().replace('roots = ["lib"]', 'roots = ["lib", "other"]'))
    result = verdict(release_core, root)
    assert result["status"] == "PASS", result["frame"].get("collection_gaps")
    paths = ["lib/test/9helper.dart", "other/test/9helper.dart"]
    assert result["frame"]["excluded_sources"] == paths
    text = command(release_core, root, "--text").stdout
    assert all(path in text for path in paths)


@pytest.mark.skipif(os.name == "nt", reason="symbolic links need privileges on Windows")
def test_a_linked_directory_below_a_scan_root_makes_each_rule_unknown(
    release_core: Path, tmp_path: Path
) -> None:
    outside = tmp_path / "outside"
    (outside / "lib").mkdir(parents=True)
    (outside / "lib" / "hidden.dart").write_text("import 'package:shop/data/repo.dart';\n")
    root = tmp_path / "project"
    root.mkdir()
    (root / "lib" / "domain").mkdir(parents=True)
    (root / "lib" / "domain" / "linked").symlink_to(outside / "lib", target_is_directory=True)
    result = verdict(release_core, project(root, BASE))
    all_unknown(result)
    assert "source directory is a symlink" in json.dumps(result["frame"]["collection_gaps"])


def test_a_component_outside_the_namespace_makes_each_rule_unknown(
    release_core: Path, tmp_path: Path
) -> None:
    root = project(tmp_path, BASE)
    # A node outside `lib`: its directory lies outside the namespace of the scan.
    (root / "other").mkdir()
    (root / "other" / ".archkeel.json").write_text(json.dumps(node("other")))
    _commit_change(root)
    result = verdict(release_core, root)
    # Per rule: the four rules over components hold; the two rules over written effects do not.
    assert rows(result) == {
        "ASSIGN": "UNKNOWN",
        "CYCLES": "UNKNOWN",
        "FORBID": "UNKNOWN",
        "REQUIRES": "UNKNOWN",
        "FIXED-RUNTIME-LOAD": "PASS",
        "WINDOWS-ACCEPTED": "PASS",
    }, rows(result)
    assert "lies outside the scan roots" in json.dumps(result["frame"]["explained"])


def _commit_change(root: Path) -> None:
    env = {
        **os.environ,
        "GIT_AUTHOR_NAME": "t",
        "GIT_AUTHOR_EMAIL": "t@t",
        "GIT_COMMITTER_NAME": "t",
        "GIT_COMMITTER_EMAIL": "t@t",
    }
    for step in (["add", "-A"], ["commit", "-qm", "change"]):
        subprocess.run(["git", "-C", str(root), *step], check=True, env=env)


def test_a_dart_run_prints_that_the_code_is_valid(release_core: Path, tmp_path: Path) -> None:
    # AD-796, #1779: the resolver reads code that `dart analyze` accepts; each run says so.
    root = project(tmp_path, BASE)
    basis = "the Dart code is valid (dart analyze accepts it)"
    assert verdict(release_core, root)["frame"]["premise"] == basis
    text = command(release_core, root, "--text").stdout
    assert f"Assumption: {basis}" in text, text
