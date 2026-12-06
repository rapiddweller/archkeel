# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-428: import verdicts need publication proof, not a profile permission."""

from __future__ import annotations

import json
import subprocess
from pathlib import Path
from typing import Any

import pytest
from core_support import EMPTY_GRAPH
from rust_repository import repository
from test_cli_core_only_scan import command


def scan(
    built: Path, root: Path, source: str, *, public: str = "app.api", grant: str | None = None
) -> dict[str, Any]:
    (root / "src").mkdir(exist_ok=True)
    (root / "src/client.ts").write_text(source)
    (root / "src/api.ts").write_text("export const Published = 1; export const _private = 2;\n")
    (root / "src/impl.ts").write_text("export const Secret = 1;\n")
    # AD-466: the rules cite the page `p`; a cited file that does not exist refuses the contract.
    (root / "p").write_text(EMPTY_GRAPH)
    (root / "tsconfig.json").write_text(
        (Path(__file__).parents[1] / "fixtures/H-typescript/tsconfig.json").read_text()
    )
    template = json.loads(
        (Path(__file__).parents[1] / "fixtures/H-typescript/architecture-contract.json").read_text()
    )
    components = []
    for label, modules in (("client", ["app.client"]), ("service", ["app.api", "app.impl"])):
        component = {**template["components"][0], "id": f"COMP-{label.upper()}", "label": label}
        component.update(
            packages=[m.replace("app.", "app.src.") + "_x2e_ts" for m in modules],
            requires=[],
            provenance=["p"],
        )
        component.pop("public", None)
        if label == "service":
            module, separator, name = public.partition(":")
            component["public"] = [
                module.replace("app.", "app.src.") + "_x2e_ts" + separator + name
            ]
        components.append(component)
    rule: dict[str, Any] = {
        "id": "INTERFACE",
        "kind": "interface_boundary",
        "rationale": "Use the public interface.",
        "provenance": ["p"],
        "decided_by": "architect",
    }
    if grant:
        rule["module_object_grants"] = [
            {
                "source_module": grant.replace("app.", "app.src.") + "_x2e_ts",
                "target_module": "app.src.impl_x2e_ts",
            }
        ]
    (root / "architecture-contract.json").write_text(
        json.dumps(
            {
                "schema_version": "3.14.0",
                "components": components,
                "rules": [rule],
            }
        )
    )
    (root / "archkeel.toml").write_text(
        '[scan]\nlanguage = "typescript"\nroots = ["src"]\nnamespace = "app"\n'
        'contract = "architecture-contract.json"\n'
    )
    for args in (
        ["init", "-q"],
        [
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.com",
            "commit",
            "--allow-empty",
            "-qm",
            "Create test root",
        ],
    ):
        subprocess.run(["git", "-C", str(root), *args], check=True, capture_output=True)
    return run_core(built, root)


def run_core(built: Path, root: Path) -> dict[str, Any]:
    head = subprocess.check_output(["git", "-C", str(root), "rev-parse", "HEAD"], text=True).strip()
    request = {
        "protocol": "archkeel-core-scan-2",
        "mode": "verification",
        "root": str(root),
        "config": "archkeel.toml",
        "git_head": head,
        "dirty": True,
    }
    done = subprocess.run(
        [str(built / "archkeel-core"), "scan"],
        input=json.dumps(request),
        text=True,
        capture_output=True,
        check=False,
    )
    assert done.returncode in (0, 3), done.stderr
    frame = json.loads(done.stdout)["frame"]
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
def test_direct_imports_and_exact_module_object_grants(
    built: Path, tmp_path: Path, source: str, public: str, grant: str | None, expected: str
) -> None:
    frame = scan(built, tmp_path, source, public=public, grant=grant)
    assert frame["rules"]["INTERFACE"][1] == expected, frame


@pytest.mark.parametrize("publication", [None, []], ids=["absent", "empty"])
def test_typescript_unpublished_provider_fails(
    built: Path, tmp_path: Path, publication: list[str] | None
) -> None:
    scan(built, tmp_path, 'import { Published } from "./api";')
    path = tmp_path / "architecture-contract.json"
    contract = json.loads(path.read_text())
    provider = contract["components"][1]
    if publication is None:
        provider.pop("public")
    else:
        provider["public"] = publication
    path.write_text(json.dumps(contract))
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
def test_a_public_barrel_publishes_what_it_writes(
    built: Path, tmp_path: Path, publication: str
) -> None:
    # AD-2390: an export statement is import-level syntax. The re-export is a door inside the
    # component of the barrel; the client crosses only through the public module.
    scan(built, tmp_path, 'import { Published } from "./api";')
    (tmp_path / "src/api.ts").write_text(publication)
    frame = run_core(built, tmp_path)
    assert frame["rules"]["INTERFACE"][1] == "PASS", frame
    assert "unread import binding" not in json.dumps(frame), frame


def test_an_export_star_holds_nothing_beside_a_public_import(built: Path, tmp_path: Path) -> None:
    scan(built, tmp_path, 'import { Published } from "./api";')
    (tmp_path / "src/api.ts").write_text('export * from "./impl";')
    frame = run_core(built, tmp_path)
    assert frame["rules"]["INTERFACE"][1] == "PASS", frame
    assert "INTERFACE" not in frame["unknown_kinds"], frame


def test_fail_retains_import_evidence_beside_a_gap(built: Path, tmp_path: Path) -> None:
    frame = scan(
        built, tmp_path, 'import { _private } from "./api"; import * as hidden from "./impl";'
    )
    assert frame["rules"]["INTERFACE"][1] == "FAIL", frame
    assert frame["violations"], frame


def test_excluded_types_and_forbidden_imports_are_not_subjects(built: Path, tmp_path: Path) -> None:
    scan(built, tmp_path, 'import type { Secret } from "./impl";')
    path = tmp_path / "architecture-contract.json"
    contract = json.loads(path.read_text())
    contract["rules"][0]["include_type_checking"] = False
    path.write_text(json.dumps(contract))
    assert run_core(built, tmp_path)["rules"]["INTERFACE"][1] == "PASS"
    (tmp_path / "src/client.ts").write_text('import "./impl";')
    contract["rules"].append(
        {
            **contract["rules"][0],
            "id": "FORBID",
            "kind": "forbidden_dependency",
            "source": "app.src.client_x2e_ts",
            "target": "app.src.impl_x2e_ts",
        }
    )
    path.write_text(json.dumps(contract))
    frame = run_core(built, tmp_path)
    assert frame["rules"]["INTERFACE"][1] == "PASS", frame
    assert frame["rules"]["FORBID"][1] == "FAIL", frame


@pytest.mark.parametrize("source", ['import "../impl";', ""])
def test_an_unowned_file_with_or_without_imports_holds_the_interface(
    built: Path, tmp_path: Path, source: str
) -> None:
    scan(built, tmp_path, 'import { Published } from "./api";')
    extra = tmp_path / "src/client/extra.ts"
    extra.parent.mkdir()
    extra.write_text(source)
    path = tmp_path / "architecture-contract.json"
    contract = json.loads(path.read_text())
    contract["components"][0]["requires"] = [
        {"component": "service", "rationale": "Use the public service."}
    ]
    contract["rules"].append(
        {**contract["rules"][0], "id": "REQUIRES", "kind": "complete_requires"}
    )
    path.write_text(json.dumps(contract))
    frame = run_core(built, tmp_path)
    for rule in ("INTERFACE", "REQUIRES"):
        assert frame["rules"][rule][1] == "UNKNOWN", frame
        assert "a module has not exactly one owner" in frame["explained"][rule], frame


@pytest.mark.parametrize("scope", ["app.src.client_x2e_ts", "app.src"])
def test_duplicate_and_nested_ownership_hold_the_interface(
    built: Path, tmp_path: Path, scope: str
) -> None:
    scan(built, tmp_path, 'import { Published } from "./api";')
    path = tmp_path / "architecture-contract.json"
    contract = json.loads(path.read_text())
    contract["components"].append(
        {**contract["components"][0], "id": "COMP-OTHER", "label": "other", "packages": [scope]}
    )
    path.write_text(json.dumps(contract))
    frame = run_core(built, tmp_path)
    assert frame["rules"]["INTERFACE"][1] == "UNKNOWN", frame
    assert "a module has not exactly one owner" in frame["explained"]["INTERFACE"], frame


def test_a_disjoint_nested_package_has_one_owner(built: Path, tmp_path: Path) -> None:
    scan(built, tmp_path, 'import { Published } from "./api";')
    extra = tmp_path / "src/client/extra.ts"
    extra.parent.mkdir()
    extra.write_text('import "../api";')
    path = tmp_path / "architecture-contract.json"
    contract = json.loads(path.read_text())
    contract["components"].append(
        {
            **contract["components"][0],
            "id": "COMP-NESTED",
            "label": "nested",
            "packages": ["app.src.client"],
        }
    )
    path.write_text(json.dumps(contract))
    assert run_core(built, tmp_path)["rules"]["INTERFACE"][1] == "PASS"


def test_a_direct_private_import_fails_beside_an_unread_binding(
    built: Path, tmp_path: Path
) -> None:
    frame = scan(
        built, tmp_path, 'import { Secret } from "./impl"; import * as hidden from "./impl";'
    )
    assert frame["rules"]["INTERFACE"][1] == "FAIL", frame
    assert frame["violations"], frame


def test_a_path_alias_does_not_publish_a_private_name(built: Path, tmp_path: Path) -> None:
    scan(built, tmp_path, 'import { Published } from "./api";')
    config = tmp_path / "tsconfig.json"
    value = json.loads(config.read_text())
    value["compilerOptions"].update(baseUrl=".", paths={"@private": ["src/impl.ts"]})
    config.write_text(json.dumps(value))
    (tmp_path / "src/client.ts").write_text('import { Secret } from "@private";')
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
def test_a_module_object_grant_covers_only_the_module_object(
    built: Path, tmp_path: Path, implementation: str, source: str, expected: str
) -> None:
    scan(built, tmp_path, source, grant="app.client")
    (tmp_path / "src/impl.ts").write_text(implementation)
    frame = run_core(built, tmp_path)
    assert frame["rules"]["INTERFACE"][1] == expected, frame
    assert "unread import binding" not in json.dumps(frame), frame


def test_import_equals_to_a_private_component_fails_without_a_grant(
    built: Path, tmp_path: Path
) -> None:
    frame = scan(built, tmp_path, 'import hidden = require("./impl"); hidden.Secret;')
    assert frame["rules"]["INTERFACE"][1] == "FAIL", frame


def test_import_equals_to_a_forbidden_component_fails(built: Path, tmp_path: Path) -> None:
    scan(built, tmp_path, 'import hidden = require("./impl");', grant="app.client")
    path = tmp_path / "architecture-contract.json"
    contract = json.loads(path.read_text())
    grant = contract["rules"][0].pop("module_object_grants")
    contract["rules"].append(
        {
            **contract["rules"][0],
            "id": "FORBID",
            "kind": "forbidden_dependency",
            "source": "app.src.client_x2e_ts",
            "target": "app.src.impl_x2e_ts",
            "include_type_checking": True,
        }
    )
    contract["rules"][0]["module_object_grants"] = grant
    path.write_text(json.dumps(contract))
    frame = run_core(built, tmp_path)
    assert frame["rules"]["INTERFACE"][1] == "PASS", frame
    assert frame["rules"]["FORBID"][1] == "FAIL", frame


def test_a_forbidden_side_effect_import_fails_and_a_symbol_selector_is_refused(
    built: Path, release_core: Path, tmp_path: Path
) -> None:
    scan(built, tmp_path, 'import "./impl"; import { Published } from "./api";')
    path = tmp_path / "architecture-contract.json"
    contract = json.loads(path.read_text())
    forbidden = {
        **contract["rules"][0],
        "id": "FORBID",
        "kind": "forbidden_dependency",
        "source": "app.src.client_x2e_ts",
        "target": "app.src.impl_x2e_ts",
        "include_type_checking": True,
    }
    contract["rules"].append(forbidden)
    path.write_text(json.dumps(contract))
    frame = run_core(built, tmp_path)
    assert frame["scope"] == "complete", frame
    assert frame["rules"]["FORBID"][1] == "FAIL", frame
    assert frame["status"] == "FAIL", frame
    # AD-2390: a rule that needs a symbol fact is refused at load, so it cannot hide the import.
    contract["rules"].append({**forbidden, "id": "SYMBOL", "target_symbol": "Secret"})
    path.write_text(json.dumps(contract))
    # The shell maps the refusal of the one capability check to exit 2, as for Rust and Dart.
    done = command(release_core, tmp_path, "--json")
    assert done.returncode == 2, done.stdout
    assert "TypeScript is supported at import level in 5.0" in done.stdout, done.stdout
    assert "SYMBOL" in done.stdout, done.stdout


def test_rust_decides_the_rule_and_names_a_component_without_public(
    built: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("ARCHKEEL_ALLOW_BUILD", "1")
    root = repository(tmp_path / "project", built / "archkeel-core", type_reach=True)
    path = root / "architecture-contract.json"
    contract = json.loads(path.read_text())
    contract["rules"] = [
        {
            "id": "INTERFACE",
            "kind": "interface_boundary",
            "rationale": "Use the public interface.",
            "provenance": ["p"],
            "decided_by": "architect",
        }
    ]
    path.write_text(json.dumps(contract))
    (root / "p").write_text(EMPTY_GRAPH)
    frame = run_core(built, root)
    # AD-2260 rule 4: a component without `public` publishes nothing to its callers.
    assert frame["rules"]["INTERFACE"][1] == "FAIL", frame
    details = frame["details"]["INTERFACE"]
    assert any(row["target"] == "native.base_crate:make" for row in details), details


@pytest.mark.parametrize(
    ("publication", "crossing", "expected"),
    [
        (None, True, "FAIL"),
        ([], True, "FAIL"),
        (None, False, "PASS"),
        ([], False, "PASS"),
        (["native.base_crate:make"], True, "PASS"),
    ],
)
def test_rust_publication_controls(
    built: Path,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    publication: list[str] | None,
    crossing: bool,
    expected: str,
) -> None:
    monkeypatch.setenv("ARCHKEEL_ALLOW_BUILD", "1")
    files = {} if crossing else {"crates/app/src/lib.rs": "pub fn run() {}\n"}
    root = repository(tmp_path / "project", built / "archkeel-core", files=files, type_reach=True)
    path = root / "architecture-contract.json"
    contract = json.loads(path.read_text())
    contract["rules"] = [
        {
            "id": "INTERFACE",
            "kind": "interface_boundary",
            "rationale": "Use the public interface.",
            "provenance": ["p"],
            "decided_by": "architect",
        }
    ]
    if publication is not None:
        contract["components"][0]["public"] = publication
    path.write_text(json.dumps(contract))
    (root / "p").write_text(EMPTY_GRAPH)
    frame = run_core(built, root)
    assert frame["rules"]["INTERFACE"][1] == expected, frame


@pytest.mark.parametrize(
    "case", ["no_public", "same_component", "unowned_source", "unowned_target"]
)
def test_unpublished_and_non_subject_imports(built: Path, tmp_path: Path, case: str) -> None:
    scan(built, tmp_path, 'import "./impl";')
    path = tmp_path / "architecture-contract.json"
    contract = json.loads(path.read_text())
    client, service = contract["components"]
    if case == "no_public":
        service.pop("public")
    elif case == "same_component":
        service["packages"].extend(client["packages"])
        contract["components"] = [service]
    elif case == "unowned_source":
        contract["components"] = [service]
    else:
        contract["components"] = [client]
    path.write_text(json.dumps(contract))
    expected = {"no_public": "FAIL", "same_component": "PASS"}.get(case, "UNKNOWN")
    assert run_core(built, tmp_path)["rules"]["INTERFACE"][1] == expected


def test_a_failed_import_names_its_source_target_symbol_and_location(
    built: Path, tmp_path: Path
) -> None:
    frame = scan(built, tmp_path, 'import { Secret } from "./impl";')
    assert frame["rules"]["INTERFACE"][1] == "FAIL", frame
    (row,) = frame["details"]["INTERFACE"]
    assert (row["source"], row["target"]) == ("app.src.client_x2e_ts", "app.src.impl_x2e_ts:Secret")
    assert row["cause"] == "missing provider publication"
    (evidence,) = row["evidence"]
    assert frame["locations"][evidence] == {"path": "src/client.ts", "line": 1}
