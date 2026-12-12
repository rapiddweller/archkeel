# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-428: import verdicts need publication proof, not a profile permission."""

from __future__ import annotations

import json
import subprocess
from collections.abc import Callable
from pathlib import Path
from typing import Any

import pytest
from rust_repository import component, repository
from rust_repository import rule as crate_rule
from test_cli_core_only_scan import command
from v6_projects import project
from v6_projects import rule as v6_rule
from v6_tree import node

CLIENT = "app.src.client.client_x2e_ts"
API = "app.src.service.api_x2e_ts"
IMPL = "app.src.service.impl_x2e_ts"
# The flat names of the old plant, as the module that each one is in the v6 tree.
MODULES = {
    "app.client": CLIENT,
    "app.api": API,
    "app.impl": IMPL,
    "app.other": "app.src.other_x2e_ts",
}
SERVICE = "src/service/.archkeel.json"
ROOT_NODE = ".archkeel.json"


def forbid(**fields: Any) -> dict[str, Any]:
    """The rule that forbids `client` the module `impl`, type imports included."""
    return {
        **v6_rule("FORBID", "forbidden_dependency"),
        "source": CLIENT,
        "target": IMPL,
        "include_type_checking": True,
        **fields,
    }


def edit(root: Path, name: str, change: Callable[[dict[str, Any]], None]) -> None:
    """Change the node file `name` in place."""
    path = root / name
    value = json.loads(path.read_text())
    change(value)
    path.write_text(json.dumps(value))


def scan(
    built: Path, root: Path, source: str, *, public: str = "app.api", grant: str | None = None
) -> dict[str, Any]:
    """The component `client` (`src/client`) imports the component `service` (`src/service`).

    The import paths of `source` start at `./`; they reach the files of `service`. `public` is the
    module that `service` publishes and `grant` the module that the interface rule lets reach
    `impl` as a module object.
    """
    rule = v6_rule("INTERFACE", "interface_boundary")
    if grant:
        rule["module_object_grants"] = [{"source_module": MODULES[grant], "target_module": IMPL}]
    project(
        root,
        "typescript",
        {
            "src/client/client.ts": source.replace('"./', '"../service/'),
            "src/service/api.ts": "export const Published = 1; export const _private = 2;\n",
            "src/service/impl.ts": "export const Secret = 1;\n",
            "tsconfig.json": (
                Path(__file__).parents[1] / "fixtures/H-typescript/tsconfig.json"
            ).read_text(),
        },
        rules=[rule],
        nodes={
            "src/client": node("client"),
            "src/service": node("service", modules=[MODULES[public]]),
        },
    )
    return run_core(built, root)


def run_core(built: Path, root: Path) -> dict[str, Any]:
    head = subprocess.check_output(["git", "-C", str(root), "rev-parse", "HEAD"], text=True).strip()
    request = {
        "protocol": "archkeel-core-scan-2",
        "mode": "verification",
        "root": str(root),
        "config": "archkeel.toml",
        "git_head": head,
        "dirty": bool(
            subprocess.check_output(["git", "-C", str(root), "status", "--porcelain"], text=True)
        ),
    }
    done = subprocess.run(
        [str(built / "archkeel-core"), "scan"],
        input=json.dumps(request),
        text=True,
        capture_output=True,
        check=False,
    )
    assert done.returncode in (0, 3), done.stderr
    reply = json.loads(done.stdout)
    frame: dict[str, Any] = reply["frame"]
    assert "rules" in frame, json.dumps(frame)
    assert "INTERFACE" in frame["rules"], frame
    return frame


@pytest.mark.parametrize(
    ("source", "public", "grant", "expected"),
    [
        ('import { Published } from "./api";', "app.api", None, "PASS"),
        ('import "./api";', "app.api", None, "PASS"),
        ('import "./impl";', "app.api", "app.client", "PASS"),
        ('import { _private } from "./api";', "app.api", None, "FAIL"),
        ('import { Published } from "./api";', "app.impl", None, "FAIL"),
        ('import "./impl";', "app.api", None, "FAIL"),
        ('import "./impl";', "app.api", "app.other", "FAIL"),
        ('import { Secret } from "./impl";', "app.api", "app.client", "FAIL"),
    ],
)
@pytest.mark.usefixtures("typescript_compiler")
def test_direct_imports_and_exact_module_object_grants(
    built: Path, tmp_path: Path, source: str, public: str, grant: str | None, expected: str
) -> None:
    frame = scan(built, tmp_path, source, public=public, grant=grant)
    assert frame["rules"]["INTERFACE"][1] == expected, frame


# An empty `modules` list is refused by the v6 grammar (at least one entry), so "empty" and "absent"
# are one state: a provider without a publication.
@pytest.mark.usefixtures("typescript_compiler")
def test_typescript_unpublished_provider_fails(built: Path, tmp_path: Path) -> None:
    scan(built, tmp_path, 'import { Published } from "./api";')
    edit(tmp_path, SERVICE, lambda value: value.pop("modules"))
    frame = run_core(built, tmp_path)
    assert frame["rules"]["INTERFACE"][1] == "FAIL", frame


@pytest.mark.parametrize(
    "source",
    [
        'export * from "./impl";',
        'export { Secret as Published } from "./impl";',
        'import * as hidden from "./impl"; hidden.Secret;',
        'export { default } from "./impl";',
        'const hidden = require("./impl");',
        'const hidden = import("./impl");',
        'import type { Secret } from "./impl";',
    ],
)
@pytest.mark.usefixtures("typescript_compiler")
def test_an_unproved_crossing_never_passes(built: Path, tmp_path: Path, source: str) -> None:
    frame = scan(built, tmp_path, source)
    assert frame["rules"]["INTERFACE"][1] in {"UNKNOWN", "FAIL"}, frame


@pytest.mark.parametrize(
    "publication",
    [
        'export * from "./impl";',
        'export { Secret as Published } from "./impl";',
        'export { default as Published } from "./impl";',
        "export class Published {} export namespace Published {}",
    ],
)
@pytest.mark.usefixtures("typescript_compiler")
def test_a_public_barrel_publishes_what_it_writes(
    built: Path, tmp_path: Path, publication: str
) -> None:
    # AD-2390: an export statement is import-level syntax. The re-export is a door inside the
    # component of the barrel; the client crosses only through the public module.
    scan(built, tmp_path, 'import { Published } from "./api";')
    (tmp_path / "src/service/impl.ts").write_text(
        "export const Secret = 1; export const Published = Secret; export default Published;"
    )
    (tmp_path / "src/service/api.ts").write_text(publication)
    frame = run_core(built, tmp_path)
    assert frame["rules"]["INTERFACE"][1] == "PASS", frame
    assert "unread import binding" not in json.dumps(frame), frame


@pytest.mark.usefixtures("typescript_compiler")
def test_an_export_star_does_not_invent_a_missing_publication(built: Path, tmp_path: Path) -> None:
    scan(built, tmp_path, 'import { Published } from "./api";')
    (tmp_path / "src/service/api.ts").write_text('export * from "./impl";')
    frame = run_core(built, tmp_path)
    assert frame["rules"]["INTERFACE"][1] == "UNKNOWN", frame
    assert "Unresolved export: ../service/api:Published" in {
        gap["reason"] for gap in frame["collection_gaps"]
    }


@pytest.mark.usefixtures("typescript_compiler")
def test_fail_retains_import_evidence_beside_a_gap(built: Path, tmp_path: Path) -> None:
    frame = scan(
        built, tmp_path, 'import { _private } from "./api"; import * as hidden from "./impl";'
    )
    assert frame["rules"]["INTERFACE"][1] == "FAIL", frame
    assert frame["violations"], frame


@pytest.mark.usefixtures("typescript_compiler")
def test_excluded_types_and_forbidden_imports_are_not_subjects(built: Path, tmp_path: Path) -> None:
    scan(built, tmp_path, 'import type { Secret } from "./impl";')
    edit(tmp_path, ROOT_NODE, lambda value: value["rules"][0].update(include_type_checking=False))
    assert run_core(built, tmp_path)["rules"]["INTERFACE"][1] == "PASS"
    (tmp_path / "src/client/client.ts").write_text('import "../service/impl";')
    rule = forbid(include_type_checking=False)
    edit(tmp_path, ROOT_NODE, lambda value: value["rules"].append(rule))
    frame = run_core(built, tmp_path)
    # The flat plant read PASS: a pair that a whole-component forbidden rule decides was no
    # subject of the interface rule. v6 has no such pair (`dependency_pair` needs packages), so
    # the private import is a subject and the interface rule fails it too: stricter, never PASS.
    assert frame["rules"]["INTERFACE"][1] == "FAIL", frame
    assert frame["rules"]["FORBID"][1] == "FAIL", frame


@pytest.mark.parametrize("source", ['import "./service/impl";', ""])
@pytest.mark.usefixtures("typescript_compiler")
def test_a_file_of_the_root_component_is_a_subject_like_any_other(
    built: Path, tmp_path: Path, source: str
) -> None:
    # v6 owns every file by a directory, so no file is unowned: the root node owns `src/extra.ts`.
    scan(built, tmp_path, 'import { Published } from "./api";')
    (tmp_path / "src/extra.ts").write_text(source)
    frame = run_core(built, tmp_path)
    assert frame["rules"]["INTERFACE"][1] == ("FAIL" if source else "PASS"), frame


@pytest.mark.usefixtures("typescript_compiler")
def test_a_nested_component_owns_the_files_below_its_directory(built: Path, tmp_path: Path) -> None:
    scan(built, tmp_path, 'import { Published } from "./api";')
    extra = tmp_path / "src/client/nested/extra.ts"
    extra.parent.mkdir()
    extra.write_text('import "../../service/api";')
    (extra.parent / ROOT_NODE).write_text(json.dumps(node("nested")))
    assert run_core(built, tmp_path)["rules"]["INTERFACE"][1] == "PASS"


@pytest.mark.usefixtures("typescript_compiler")
def test_a_direct_private_import_fails_beside_an_unread_binding(
    built: Path, tmp_path: Path
) -> None:
    frame = scan(
        built, tmp_path, 'import { Secret } from "./impl"; import * as hidden from "./impl";'
    )
    assert frame["rules"]["INTERFACE"][1] == "FAIL", frame
    assert frame["violations"], frame


@pytest.mark.usefixtures("typescript_compiler")
def test_a_path_alias_does_not_publish_a_private_name(built: Path, tmp_path: Path) -> None:
    scan(built, tmp_path, 'import { Published } from "./api";')
    config = tmp_path / "tsconfig.json"
    value = json.loads(config.read_text())
    value["compilerOptions"].update(baseUrl=".", paths={"@private": ["src/service/impl.ts"]})
    config.write_text(json.dumps(value))
    (tmp_path / "src/client/client.ts").write_text('import { Secret } from "@private";')
    frame = run_core(built, tmp_path)
    assert frame["rules"]["INTERFACE"][1] == "UNKNOWN", frame


@pytest.mark.parametrize(
    ("implementation", "source", "expected"),
    [
        # A module object of `impl` is a door to its whole export set; the grant covers it.
        # `import x = require("m")` is a declaration, a written door like `import ... from`.
        (
            "const hidden = { Secret: 1 }; export = hidden;",
            'import hidden = require("./impl"); hidden.Secret;',
            "PASS",
        ),
        # A named import is a symbol door; a module-object grant never covers it.
        (
            "export class Secret {} export namespace Secret {}",
            'import { Secret } from "./impl";',
            "FAIL",
        ),
    ],
)
@pytest.mark.usefixtures("typescript_compiler")
def test_a_module_object_grant_covers_only_the_module_object(
    built: Path, tmp_path: Path, implementation: str, source: str, expected: str
) -> None:
    scan(built, tmp_path, source, grant="app.client")
    (tmp_path / "src/service/impl.ts").write_text(implementation)
    frame = run_core(built, tmp_path)
    assert frame["rules"]["INTERFACE"][1] == expected, frame
    assert "unread import binding" not in json.dumps(frame), frame


@pytest.mark.usefixtures("typescript_compiler")
def test_import_equals_to_a_private_component_fails_without_a_grant(
    built: Path, tmp_path: Path
) -> None:
    frame = scan(built, tmp_path, 'import hidden = require("./impl"); hidden.Secret;')
    assert frame["rules"]["INTERFACE"][1] == "FAIL", frame


@pytest.mark.usefixtures("typescript_compiler")
def test_import_equals_to_a_forbidden_component_fails(built: Path, tmp_path: Path) -> None:
    scan(built, tmp_path, 'import hidden = require("./impl");', grant="app.client")
    edit(tmp_path, ROOT_NODE, lambda value: value["rules"].append(forbid()))
    frame = run_core(built, tmp_path)
    assert frame["rules"]["INTERFACE"][1] == "PASS", frame
    assert frame["rules"]["FORBID"][1] == "FAIL", frame


@pytest.mark.usefixtures("typescript_compiler")
def test_a_forbidden_side_effect_import_fails_and_a_symbol_selector_decides(
    built: Path, release_core: Path, tmp_path: Path
) -> None:
    scan(built, tmp_path, 'import "./impl"; import { Published } from "./api";')
    edit(tmp_path, ROOT_NODE, lambda value: value["rules"].append(forbid()))
    frame = run_core(built, tmp_path)
    assert frame["scope"] == "complete", frame
    assert frame["rules"]["FORBID"][1] == "FAIL", frame
    assert frame["status"] == "FAIL", frame
    # TS `dependency_symbols` is unsupported, so `target_symbol` rules refuse at preflight.
    symbol = forbid(id="SYMBOL", target_symbol="Secret")
    edit(tmp_path, ROOT_NODE, lambda value: value["rules"].append(symbol))
    done = command(release_core, tmp_path, "--json")
    assert done.returncode == 2, done.stdout
    assert "TypeScript does not support these rule kinds" in done.stdout, done.stdout
    assert "SYMBOL" in done.stdout, done.stdout


INTERFACE_RULE = (crate_rule("INTERFACE", "interface_boundary"),)


def crates(publication: list[str] | None) -> tuple[dict[str, Any], ...]:
    """The two crates of the fixture; `base` publishes `publication` (none: nothing)."""
    base = component("base", "base_crate")
    base.pop("public", None)
    if publication:
        base["public"] = publication
    return (base, component("app", "app", ("base",)))


def test_rust_decides_the_rule_and_names_a_component_without_public(
    built: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("ARCHKEEL_ALLOW_BUILD", "1")
    root = repository(
        tmp_path / "project",
        built / "archkeel-core",
        components=crates(None),
        rules=INTERFACE_RULE,
    )
    frame = run_core(built, root)
    # AD-2260 rule 4: a component without `public` publishes nothing to its callers.
    assert frame["rules"]["INTERFACE"][1] == "FAIL", frame
    details = frame["details"]["INTERFACE"]
    assert any(row["target"] == "native.base_crate:make" for row in details), details


# An empty publication is the absent one in v6 (a node lists no operation), so the two flat `[]`
# cases are the `None` cases. Under strict AD-608, an empty public interface forbids `pub` items
# at a library crate root (`lib.rs`), so `base` and `app` keep internal items non-public unless
# declared.
@pytest.mark.parametrize(
    ("publication", "crossing", "base_public", "expected"),
    [
        (None, True, True, "FAIL"),
        (None, False, False, "PASS"),
        (None, False, True, "FAIL"),
        (["native.base_crate:make"], True, True, "PASS"),
    ],
)
def test_rust_publication_controls(
    built: Path,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    publication: list[str] | None,
    crossing: bool,
    base_public: bool,
    expected: str,
) -> None:
    monkeypatch.setenv("ARCHKEEL_ALLOW_BUILD", "1")
    files = {
        "crates/base/src/lib.rs": "pub fn make() {}\n"
        if base_public
        else "#[allow(dead_code)]\nfn make() {}\n",
        "crates/app/src/lib.rs": (
            "use base_crate::make;\n#[allow(dead_code)]\nfn run() { make(); }\n"
        )
        if crossing
        else "#[allow(dead_code)]\nfn run() {}\n",
    }
    root = repository(
        tmp_path / "project",
        built / "archkeel-core",
        files=files,
        components=crates(publication),
        rules=INTERFACE_RULE,
    )
    frame = run_core(built, root)
    assert frame["rules"]["INTERFACE"][1] == expected, frame
    if expected == "FAIL" and not crossing:
        assert any(
            row["target"] == "native.base_crate:make"
            and row["cause"] == "publication outside the public interface"
            for row in frame["details"]["INTERFACE"]
        ), frame["details"]["INTERFACE"]


@pytest.mark.parametrize("case", ["no_public", "same_component"])
@pytest.mark.usefixtures("typescript_compiler")
def test_unpublished_and_non_subject_imports(built: Path, tmp_path: Path, case: str) -> None:
    # The flat cases `unowned_source` and `unowned_target` cannot exist: every file has an owner
    # in v6 (the root node owns what no directory node owns).
    scan(built, tmp_path, 'import "./impl";')
    if case == "no_public":
        edit(tmp_path, SERVICE, lambda value: value.pop("modules"))
    else:
        (tmp_path / "src/client/.archkeel.json").unlink()
        (tmp_path / SERVICE).unlink()
    expected = {"no_public": "FAIL", "same_component": "PASS"}[case]
    assert run_core(built, tmp_path)["rules"]["INTERFACE"][1] == expected


@pytest.mark.usefixtures("typescript_compiler")
def test_a_failed_import_names_its_source_target_symbol_and_location(
    built: Path, tmp_path: Path
) -> None:
    frame = scan(built, tmp_path, 'import { Secret } from "./impl";')
    assert frame["rules"]["INTERFACE"][1] == "FAIL", frame
    (row,) = frame["details"]["INTERFACE"]
    assert (row["source"], row["target"]) == (CLIENT, f"{IMPL}:Secret")
    assert row["cause"] == "missing provider publication"
    (evidence,) = row["evidence"]
    location = frame["locations"][evidence]
    assert (location["path"], location["line"]) == ("src/client/client.ts", 1)
