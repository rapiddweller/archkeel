# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Dart window approval sites and library ownership."""

from pathlib import Path

from corpus_support import commit_tree
from test_cli_exact_runtime_window_approval import RULE, _approve, _sites
from test_cli_native_dart_imports import BASE as DART_BASE
from test_cli_native_dart_imports import project as dart_project
from test_cli_native_python_imports import verdict


def test_dart_two_calls_on_one_line_need_two_approvals(release_core: Path, tmp_path: Path) -> None:
    path = "lib/data/x.dart"
    code = "import 'dart:mirrors' as p;\nvoid f(Object a) {{ p.reflect(a); {} }}\n"
    root = dart_project(tmp_path, {**DART_BASE, path: code.format("")})
    frame = verdict(release_core, root)["frame"]
    sites = _sites(frame, path, "dart_mirror")
    assert len(sites) == 2  # The import and the first call.
    _approve(root, "dart_mirror", sites)
    (root / path).write_text(code.format("p.reflect(a);"))
    commit_tree(root)
    changed = verdict(release_core, root)["frame"]
    assert changed["rules"][RULE][1] == "FAIL"
    assert len(_sites(changed, path, "dart_mirror")) == 3
    assert sum("approval" in row for row in changed["windows"][RULE]) == 0


def test_dart_part_uses_its_library_owner(release_core: Path, tmp_path: Path) -> None:
    library = "lib/data/x.dart"
    part = "lib/data/p.dart"
    root = dart_project(
        tmp_path,
        {
            **DART_BASE,
            library: "import 'dart:mirrors' as p;\npart 'p.dart';",
            part: "part of 'x.dart';\nObject run(Object a) => p.reflect(a);",
        },
    )
    frame = verdict(release_core, root)["frame"]
    assert frame["rules"][RULE][1] == "FAIL"
    [directive] = _sites(frame, library, "dart_mirror")
    [operation] = _sites(frame, part, "dart_mirror")
    assert operation["caller"] == directive["caller"]
    _approve(root, "dart_mirror", [directive, operation])
    assert verdict(release_core, root)["frame"]["rules"][RULE][1] == "FAIL"

    (root / library).write_text("import 'dart:mirrors' as p;\n")
    commit_tree(root)
    unowned = verdict(release_core, root)["frame"]
    assert unowned["rules"][RULE][1] == "FAIL"
    [window] = unowned["windows"][RULE]
    assert window["runtime_site"] == directive
    assert window["rejected_approvals"][0]["reason"] == "human_authorization_missing"
    assert unowned["window_inventory"][RULE]["complete"] is False
    gaps = unowned["collection_gaps"]
    [owner_gap] = [gap for gap in gaps if gap["detail"].startswith("DartPartUnowned:")]
    assert owner_gap["subjects"] == [f"{part}:1"]
    [operation_gap] = [gap for gap in gaps if gap["subjects"] == [f"{part}:2"]]
    assert any(operation_gap["id"] in hold["gap_ids"] for hold in unowned["rule_holds"][RULE])
