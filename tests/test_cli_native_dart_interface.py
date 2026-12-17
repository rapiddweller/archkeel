# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-749: the Dart interface rule reads the publication surface of each import.

Each plant is a Dart package that `dart analyze` accepts with no issue (Dart 3.12). The rule
decides from the names that each directive binds, without the names of every dependency.
"""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest
from contract_tree import node
from test_cli_native_dart_imports import PUBSPEC, project
from test_cli_native_python_imports import RULE, command, edit_json, rows, verdict

MODEL = "class Public {}\nclass Secret {}\n"
BOUNDARY = {**RULE, "id": "BOUNDARY", "kind": "interface_boundary"}
SYMBOL = {
    **RULE,
    "id": "SYMBOL",
    "kind": "forbidden_dependency",
    "source": "shop.data",
    "target": "shop.domain",
    "target_symbol": "Other",
    "include_type_checking": True,
}


def use(directive: str, name: str = "Public") -> str:
    return f"{directive}\n{name} make() => {name}();\n"


# Each plant: the files besides `pubspec.yaml`, the `public` list of `domain`, the package of
# `domain`, the extra rules, and the verdict of BOUNDARY.
PLANTS: dict[str, tuple[dict[str, str], list[str], str, list[dict[str, Any]], str]] = {
    # A `show` name that the component lists passes; any other name fails.
    "show-public": (
        {"lib/data/repo.dart": use("import 'package:shop/domain/model.dart' show Public;")},
        ["shop.domain.model:Public"],
        "shop.domain",
        [],
        "PASS",
    ),
    "show-secret": (
        {
            "lib/data/repo.dart": use(
                "import 'package:shop/domain/model.dart' show Secret;", "Secret"
            )
        },
        ["shop.domain.model:Public"],
        "shop.domain",
        [],
        "FAIL",
    ),
    "show-both": (
        {
            "lib/data/repo.dart": use(
                "import 'package:shop/domain/model.dart' show Public, Secret;"
            )
            + "Secret other() => Secret();\n"
        },
        ["shop.domain.model:Public"],
        "shop.domain",
        [],
        "FAIL",
    ),
    "prefix-secret": (
        {
            "lib/data/repo.dart": use(
                "import 'package:shop/domain/model.dart' as m show Secret;", "m.Secret"
            )
        },
        ["shop.domain.model:Public"],
        "shop.domain",
        [],
        "FAIL",
    ),
    "deferred-secret": (
        {
            "lib/data/repo.dart": "import 'package:shop/domain/model.dart'\n"
            "    deferred as m show Secret;\n"
            "Future<Object> make() async { await m.loadLibrary(); return m.Secret(); }\n"
        },
        ["shop.domain.model:Public"],
        "shop.domain",
        [],
        "FAIL",
    ),
    # The combinators apply in their order: `hide` before `show` removes the name. `dart analyze`
    # warns (`multiple_combinators`, `unused_shown_name`), and a use of `Secret` is an error.
    "hide-then-show": (
        {
            "lib/data/repo.dart": use(
                "import 'package:shop/domain/model.dart' hide Secret show Public, Secret;"
            )
        },
        ["shop.domain.model:Public"],
        "shop.domain",
        [],
        "PASS",
    ),
    # Without `show` the import binds each name of the library, and the survey reads no use of
    # them (4.0.1 AD-97): PASS when the module is listed, FAIL when no name of it can be public.
    "whole-listed": (
        {"lib/data/repo.dart": use("import 'package:shop/domain/model.dart';")},
        ["shop.domain.model"],
        "shop.domain",
        [],
        "PASS",
    ),
    "whole-unlisted": (
        {
            "lib/domain/api.dart": "export 'model.dart' show Public;\n",
            "lib/data/repo.dart": use("import 'package:shop/domain/model.dart';", "Secret"),
        },
        ["shop.domain.api:Public"],
        "shop.domain",
        [],
        "FAIL",
    ),
    # Kept gap: a `module:name` entry may be each name that the importer uses.
    "whole-named-entry": (
        {"lib/data/repo.dart": use("import 'package:shop/domain/model.dart';")},
        ["shop.domain.model:Public"],
        "shop.domain",
        [],
        "UNKNOWN",
    ),
    # Kept gap: the library re-exports, so a name of another module may be public.
    "whole-through-export": (
        {
            "lib/src/domain/api.dart": "export 'model.dart' show Public;\n",
            "lib/src/domain/model.dart": MODEL,
            "lib/data/repo.dart": use("import 'package:shop/src/domain/api.dart';"),
        },
        ["shop.src.domain.model:Public"],
        "shop.src.domain",
        [],
        "UNKNOWN",
    ),
    # A facade passes by its own entry: the first hop of the route.
    "facade-listed": (
        {
            "lib/domain/api.dart": "export 'model.dart' show Public;\n",
            "lib/data/repo.dart": use("import 'package:shop/domain/api.dart' show Public;"),
        },
        ["shop.domain.api:Public"],
        "shop.domain",
        [],
        "PASS",
    ),
    # Kept gap: the survey does not follow a route through an `export`, so a first hop that the
    # component does not list may still reach a listed later hop.
    "facade-route-open": (
        {
            "lib/src/domain/api.dart": "export 'model.dart' show Secret;\n",
            "lib/src/domain/model.dart": MODEL,
            "lib/data/repo.dart": use(
                "import 'package:shop/src/domain/api.dart' show Secret;", "Secret"
            ),
        },
        ["shop.src.domain.model:Public"],
        "shop.src.domain",
        [],
        "UNKNOWN",
    ),
    # A library outside `lib/src/` publishes each name that it exports (AD-608 for Dart).
    "publication-unlisted": (
        {"lib/domain/api.dart": "export 'model.dart' show Secret;\n"},
        ["shop.domain.model:Public", "shop.domain.api:Public"],
        "shop.domain",
        [],
        "FAIL",
    ),
    "publication-in-src": (
        {
            "lib/src/domain/api.dart": "export 'model.dart' show Secret;\n",
            "lib/src/domain/model.dart": MODEL,
        },
        ["shop.src.domain.model:Public"],
        "shop.src.domain",
        [],
        "PASS",
    ),
    # Kept gap: an `export` without `show` publishes names that the survey does not list.
    "publication-glob": (
        {"lib/domain/api.dart": "export 'model.dart';\n"},
        ["shop.domain.model:Public", "shop.domain.api:Public"],
        "shop.domain",
        [],
        "UNKNOWN",
    ),
}


def files(name: str) -> dict[str, str]:
    """The files of a plant, `pubspec.yaml`, the domain model and a data library included."""
    own, _, package, _, _ = PLANTS[name]
    model = f"lib/{package.removeprefix('shop.').replace('.', '/')}/model.dart"
    return {"pubspec.yaml": PUBSPEC, model: MODEL, "lib/data/repo.dart": "class Repo {}\n", **own}


def build(tmp_path: Path, name: str, rules: list[dict[str, Any]] | None = None) -> Path:
    """The plant as a marker-6 tree: the node `domain` publishes the listed modules as ports, and
    the node `data` is granted the same ports. A directory is the unit of a node, so `domain` is
    the directory of its package."""
    _, public, package, extra, _ = PLANTS[name]
    root = project(tmp_path, files(name))
    directory = "lib/" + package.removeprefix("shop.").replace(".", "/")
    ports = {"modules": public} if public else {}
    (root / directory).mkdir(parents=True, exist_ok=True)
    (root / directory / ".archkeel.json").write_text(json.dumps(node("domain", **ports)))
    edit_json(
        root,
        "lib/data/.archkeel.json",
        lambda data: data["requires"][0].update(modules=public),
    )
    edit_json(root, ".archkeel.json", lambda data: data.update(rules=rules or [BOUNDARY, *extra]))
    return root


@pytest.mark.parametrize("publication", [None, []], ids=["absent", "empty"])
def test_dart_unpublished_provider_fails(
    release_core: Path, tmp_path: Path, publication: list[str] | None
) -> None:
    root = build(tmp_path, "whole-listed")
    control = verdict(release_core, root)
    assert rows(control)["BOUNDARY"] == "PASS", control["frame"]  # the listed module is a port
    # The domain publishes nothing: no `modules` port, and the grant names no port.
    edit_json(root, "lib/domain/.archkeel.json", lambda data: data.pop("modules", None))
    edit_json(root, "lib/data/.archkeel.json", lambda data: data["requires"][0].pop("modules"))
    result = verdict(release_core, root)
    assert rows(result)["BOUNDARY"] == "FAIL", result["frame"]


SYMBOL_LEVEL = sorted(name for name, plant in PLANTS.items() if any(":" in e for e in plant[1]))
MODULE_LEVEL = sorted(set(PLANTS) - set(SYMBOL_LEVEL))


@pytest.mark.parametrize("name", SYMBOL_LEVEL)
def test_a_symbol_level_publication_is_refused_by_name(
    release_core: Path, tmp_path: Path, name: str
) -> None:
    """Not claimed: what a `show` or `hide` combinator binds, against a list of public names.
    Dart is import level only (AD-2390), and a port is a module path, so each plant that lists a
    name (`module:Name`) has no v6 verdict. The entry is refused by name, with no frame."""
    public = PLANTS[name][1]
    result = command(release_core, build(tmp_path, name), "--json", verb="validate")
    assert result.returncode == 2, result.stdout
    document = json.loads(result.stdout)
    assert document["outcome"] == "command_refused" and "frame" not in document
    # The refusal names the first entry that it reads.
    assert public[0] in result.stdout, result.stdout


@pytest.mark.parametrize("name", MODULE_LEVEL)
def test_the_dart_interface_rule_reads_the_module_ports(
    release_core: Path, tmp_path: Path, name: str
) -> None:
    expected = PLANTS[name][4]
    result = verdict(release_core, build(tmp_path, name))
    assert rows(result)["BOUNDARY"] == expected, result["frame"]["explained"]


def test_dart_refuses_a_target_symbol_rule_at_load(release_core: Path, tmp_path: Path) -> None:
    """AD-2390: Dart is import level only, so a rule that needs a symbol fact is refused."""
    root = build(tmp_path, "whole-listed", rules=[BOUNDARY, SYMBOL])
    result = command(release_core, root, "--json", verb="validate")
    assert result.returncode == 2, result.stdout
    assert "SYMBOL" in result.stdout, result.stdout
