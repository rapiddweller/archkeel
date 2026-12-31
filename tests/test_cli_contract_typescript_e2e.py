# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""End-to-end TypeScript v6 tests: Collector -> FACTS -> Model -> Eval -> Explorer/Shared Query."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest
from contract_projects import project, rule
from contract_tree import node
from core_support import run

from archkeel.cli import core_only
from archkeel.exchange.core_binding import ProjectRoot
from archkeel.explorer.publish import prepare as publisher
from archkeel.explorer.publish.current_store import check_store_identity
from archkeel.explorer.query.dispatch import query

PROVIDER_TS = "app.src.provider.api_x2e_ts"
PROVIDER_TSX = "app.src.provider.api_x2e_tsx"
CONSUMER_TS = "app.src.consumer.main_x2e_ts"

RICH_TSX = """\
export interface Props { label: string; }
export interface Item { id: string; active: boolean; }
export interface Element { type: string; }
export enum Role { Admin = "admin", Guest = "guest" }

export class Service {
  private secret: string;
  constructor(secret: string) { this.secret = secret; }
  async ping(input: string): Promise<string> { return `${this.secret}:${input}`; }
}

function internal(x: number): number { return x + 1; }
export function greet(name: string, count: number, active: boolean): string {
  return `${name}:${internal(count)}:${active}`;
}
export async function fetchSummary(limit: number): Promise<string> { return String(limit); }
export function listTags(items: string[], fallback: string | null): string[] {
  return fallback ? [...items, fallback] : items;
}
export const Button = (props: Props): Element => ({ type: props.label });
export const API_VERSION: string = "v1";
"""


def _op(
    name: str,
    binding: str,
    params: list[tuple[str, Any]],
    returns: Any,
    *,
    is_async: bool = False,
) -> dict[str, Any]:
    entry: dict[str, Any] = {
        "name": name,
        "binding": binding,
        "signature": {
            "parameters": [{"name": k, "type": t} for k, t in params],
            "returns": returns,
        },
    }
    if is_async:
        entry["async"] = True
    return entry


def _validate_ts(
    tmp_path: Path,
    name: str,
    files: dict[str, str],
    *,
    rules: list[dict[str, Any]],
    nodes: dict[str, dict[str, Any]],
) -> tuple[Path, int, dict[str, Any]]:
    root = project(tmp_path / name, "typescript", files, rules=rules, nodes=nodes)
    code, envelope = run("validate", "--root", str(root))
    return root, code, envelope


def _signature_provider_node(module: str, *, include_ctor: bool = False) -> dict[str, Any]:
    methods = [
        _op("ping", f"{module}.Service:ping", [("input", "text")], "text", is_async=True),
    ]
    if include_ctor:
        methods.append(
            _op("constructor", f"{module}.Service:constructor", [("secret", "text")], "unit")
        )
    ops = [
        _op(
            "greet",
            f"{module}:greet",
            [("name", "text"), ("count", "number"), ("active", "bool")],
            "text",
        ),
        _op(
            "fetchSummary",
            f"{module}:fetchSummary",
            [("limit", "number")],
            "text",
            is_async=True,
        ),
        _op(
            "listTags",
            f"{module}:listTags",
            [("items", {"list": "text"}), ("fallback", {"optional": "text"})],
            {"list": "text"},
        ),
        _op("Button", f"{module}:Button", [("props", "Props")], "Element"),
    ]
    types = [
        {
            "kind": "record",
            "name": "Props",
            "binding": f"{module}:Props",
            "fields": [{"name": "label", "type": "text"}],
        },
        {
            "kind": "record",
            "name": "Item",
            "binding": f"{module}:Item",
            "fields": [{"name": "id", "type": "text"}, {"name": "active", "type": "bool"}],
        },
        {
            "kind": "enumeration",
            "name": "Role",
            "binding": f"{module}:Role",
            "values": ["Admin", "Guest"],
        },
        {
            "kind": "opaque",
            "name": "Service",
            "binding": f"{module}:Service",
            "methods": methods,
        },
        {"kind": "opaque", "name": "Element"},
    ]
    return node(
        "provider",
        provides=[{"id": "api", "operations": ops}],
        types=types,
        constants=[{"name": "API_VERSION", "binding": f"{module}:API_VERSION", "type": "text"}],
    )


def _publish_snapshot(root: Path, core: Path, cache: Path) -> tuple[Path, ProjectRoot]:
    project_root = ProjectRoot.of(root, None)
    path, _ = publisher._prepare_snapshot(project_root, core, observed=False, code_cache=None)
    return path, project_root


def test_public_operations_and_visibility_boundary(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Exported declared ops PASS, non-exported helpers PASS, undeclared leaked exports FAIL."""
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    rules = [rule("INTERFACE-BOUNDARY", "interface_boundary")]
    ops = [{"name": "greet", "binding": f"{PROVIDER_TS}:greet"}]
    provider = node("provider", provides=[{"id": "api", "operations": ops}])
    consumer = node(
        "consumer",
        requires=[{"component": "provider", "rationale": "Call greet.", "through": ["api.greet"]}],
    )
    nodes = {"src/provider": provider, "src/consumer": consumer}

    clean_files = {
        "src/provider/api.ts": (
            "function internal(x: number): number { return x + 1; }\n"
            "export function greet(name: string): string { return `${name}:${internal(1)}`; }\n"
        ),
        "src/consumer/main.ts": (
            'import { greet } from "../provider/api";\nexport const out = greet("world");\n'
        ),
    }
    _, code, ok = _validate_ts(tmp_path, "clean", clean_files, rules=rules, nodes=nodes)
    assert code == 0, ok
    assert ok["frame"]["status"] == "PASS", ok["frame"]
    assert ok["frame"]["rules"]["INTERFACE-BOUNDARY"] == ["interface_boundary", "PASS"]

    leaked_files = {
        "src/provider/api.ts": (
            clean_files["src/provider/api.ts"]
            + 'export function leak(): string { return "leaked"; }\n'
        ),
        "src/consumer/main.ts": (
            'import { greet, leak } from "../provider/api";\n'
            'export const out = greet("world") + leak();\n'
        ),
    }
    _, code, bad = _validate_ts(tmp_path, "leaked", leaked_files, rules=rules, nodes=nodes)
    assert code == 1, bad
    assert bad["frame"]["rules"]["INTERFACE-BOUNDARY"] == ["interface_boundary", "FAIL"]
    assert any(
        row["source"] == CONSUMER_TS
        and row["target"] == f"{PROVIDER_TS}:leak"
        and row["cause"] == "missing provider publication"
        for row in bad["frame"]["details"]["INTERFACE-BOUNDARY"]
    ), bad["frame"]["details"]["INTERFACE-BOUNDARY"]


@pytest.mark.parametrize(
    ("params", "omittable", "expected"),
    [
        ("this: Date, x?: number", False, "FAIL"),
        ("this: Date, x?: number", True, "PASS"),
        ("x?: number", False, "FAIL"),
        ("x?: number", True, "PASS"),
        ("x: number = 1", True, "PASS"),
        ("x: number = 1", False, "FAIL"),
        ("...x: number[]", True, "UNKNOWN"),
    ],
)
def test_argument_omission(
    release_core: Path,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    params: str,
    omittable: bool,
    expected: str,
) -> None:
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    op = _op("load", f"{PROVIDER_TS}:load", [("x", "number")], "text")
    op["signature"]["parameters"][0]["omittable"] = omittable
    provider = node("provider", provides=[{"id": "api", "operations": [op]}])
    _, _, result = _validate_ts(
        tmp_path,
        "optional",
        {"src/provider/api.ts": f'export function load({params}): string {{ return ""; }}\n'},
        rules=[rule("SIG", "signature_conformity")],
        nodes={"src/provider": provider},
    )
    frame = result["frame"]
    assert frame["rules"]["SIG"][1] == expected
    if expected == "FAIL":
        assert "declared required, measured optional" in frame["details"]["SIG"][0]["target"]
    if expected == "UNKNOWN":
        assert "variadic" in frame["rule_holds"]["SIG"][0]["reason"]


@pytest.mark.parametrize("method", [False, True])
@pytest.mark.parametrize("signatures", [["x: number"], ["", "x: number"]])
@pytest.mark.parametrize("omittable", [True, False])
def test_only_public_overloads_describe_the_call(
    release_core: Path,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    method: bool,
    signatures: list[str],
    omittable: bool,
) -> None:
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    owner = f"{PROVIDER_TS}.Service" if method else PROVIDER_TS
    op = _op("load", f"{owner}:load", [("x", "number")], "text")
    op["signature"]["parameters"][0]["omittable"] = omittable
    prefix = "" if method else "export function "
    code = "".join(f"{prefix}load({params}): string;\n" for params in signatures)
    code += f'{prefix}load(x?: number): string {{ return ""; }}\n'
    if method:
        code = f"export class Service {{\n{code}}}\n"
    provider = node("provider", provides=[{"id": "api", "operations": [op]}])
    _, _, result = _validate_ts(
        tmp_path,
        "overload",
        {"src/provider/api.ts": code},
        rules=[rule("SIG", "signature_conformity")],
        nodes={"src/provider": provider},
    )
    frame = result["frame"]
    assert frame["rules"]["SIG"][1] == "UNKNOWN", (frame["rule_holds"], frame["details"])


@pytest.mark.parametrize(
    ("source", "params"),
    [
        (
            'export const load: (x: number) => string = (x?: number): string => "";',
            [("x", "number")],
        ),
        (
            'export function load(x?: number, y: number): string { return ""; }',
            [("x", "number"), ("y", "number")],
        ),
    ],
)
def test_omission_needs_a_valid_public_signature(
    release_core: Path,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    source: str,
    params: list[tuple[str, str]],
) -> None:
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    op = _op("load", f"{PROVIDER_TS}:load", params, "text")
    op["signature"]["parameters"][0]["omittable"] = True
    _, _, result = _validate_ts(
        tmp_path,
        "binding",
        {"src/provider/api.ts": source},
        rules=[rule("SIG", "signature_conformity")],
        nodes={"src/provider": node("provider", provides=[{"id": "api", "operations": [op]}])},
    )
    assert result["frame"]["rules"]["SIG"][1] == "UNKNOWN"


@pytest.mark.parametrize("annotation", ["null", "undefined"])
def test_finding_quotes_the_annotation(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch, annotation: str
) -> None:
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    op = _op("read", f"{PROVIDER_TS}:read", [], "text")
    provider = node("provider", provides=[{"id": "api", "operations": [op]}])
    source = f"export function read(): {annotation} {{ return {annotation}; }}\n"
    _, _, result = _validate_ts(
        tmp_path,
        annotation,
        {"src/provider/api.ts": source},
        rules=[rule("SIG", "signature_conformity")],
        nodes={"src/provider": provider},
    )
    frame = result["frame"]
    assert frame["rules"]["SIG"][1] == "FAIL"
    assert f"measured {annotation}" in str(frame["details"]["SIG"])


def test_typescript_signatures_pass_fail_and_unannotated_unknown(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Matching TS annotations PASS, mismatched FAIL, unannotated params/returns stay UNKNOWN."""
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    rules = [rule("SIG", "signature_conformity")]
    nodes = {"src/provider": _signature_provider_node(PROVIDER_TSX)}

    _, code, passed = _validate_ts(
        tmp_path, "sig-pass", {"src/provider/api.tsx": RICH_TSX}, rules=rules, nodes=nodes
    )
    assert code == 0, passed
    assert passed["frame"]["status"] == "PASS", passed["frame"]
    assert passed["frame"]["rules"]["SIG"] == ["signature_conformity", "PASS"]

    mismatch_src = RICH_TSX.replace(
        "export function greet(name: string, count: number, active: boolean): string",
        "export function greet(name: number, count: number, active: boolean): string",
    )
    _, code, failed = _validate_ts(
        tmp_path, "sig-fail", {"src/provider/api.tsx": mismatch_src}, rules=rules, nodes=nodes
    )
    assert code == 1, failed
    assert failed["frame"]["rules"]["SIG"] == ["signature_conformity", "FAIL"]
    assert any(
        row["source"] == "provider.api.greet"
        and "signature text compared" in row["cause"]
        and "declared text, measured number" in row["target"]
        for row in failed["frame"]["details"]["SIG"]
    ), failed["frame"]["details"]["SIG"]

    unannotated_param = RICH_TSX.replace(
        "export function greet(name: string, count: number, active: boolean): string",
        "export function greet(name, count: number, active: boolean): string",
    )
    _, code, unknown_param = _validate_ts(
        tmp_path,
        "sig-unannotated-param",
        {"src/provider/api.tsx": unannotated_param},
        rules=rules,
        nodes=nodes,
    )
    assert code == 3, unknown_param
    assert unknown_param["frame"]["rules"]["SIG"] == ["signature_conformity", "UNKNOWN"]
    assert "annotation missing: name" in json.dumps(unknown_param["frame"]["rule_holds"]["SIG"])

    unannotated_ret = RICH_TSX.replace(
        "export function greet(name: string, count: number, active: boolean): string",
        "export function greet(name: string, count: number, active: boolean)",
    )
    _, code, unknown_ret = _validate_ts(
        tmp_path,
        "sig-unannotated-ret",
        {"src/provider/api.tsx": unannotated_ret},
        rules=rules,
        nodes=nodes,
    )
    assert code == 3, unknown_ret
    assert unknown_ret["frame"]["rules"]["SIG"] == ["signature_conformity", "UNKNOWN"]
    assert "annotation shape missing: return" in json.dumps(
        unknown_ret["frame"]["rule_holds"]["SIG"]
    )

    # A name that the compiler cannot bind (no React types here) is never matched by its text.
    unbound = RICH_TSX.replace("Props): Element =>", "Props): JSX.Element =>")
    _, code, unbound_name = _validate_ts(
        tmp_path, "sig-unbound-name", {"src/provider/api.tsx": unbound}, rules=rules, nodes=nodes
    )
    assert code == 3, unbound_name
    assert unbound_name["frame"]["rules"]["SIG"] == ["signature_conformity", "UNKNOWN"]
    assert "type identity not proven: return `JSX.Element`" in json.dumps(
        unbound_name["frame"]["rule_holds"]["SIG"]
    )

    # TS constructors forbid return annotations, so declaring one stays honestly UNKNOWN.
    _, code, ctor_unknown = _validate_ts(
        tmp_path,
        "sig-ctor-unknown",
        {"src/provider/api.tsx": RICH_TSX},
        rules=rules,
        nodes={"src/provider": _signature_provider_node(PROVIDER_TSX, include_ctor=True)},
    )
    assert code == 3, ctor_unknown
    assert ctor_unknown["frame"]["rules"]["SIG"] == ["signature_conformity", "UNKNOWN"]


def test_records_enums_opaque_fields_and_grant_uses_honest_verdict(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Record/enum/opaque mismatches FAIL SIG; grant.uses stays UNKNOWN without dep symbols."""
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)

    broken_types = (
        RICH_TSX.replace("active: boolean;", "active: string;")
        .replace('Guest = "guest" }', 'Guest = "guest", Member = "member" }')
        .replace("private secret: string;", "public exposed: string;\n  private secret: string;")
        .replace(
            'export const API_VERSION: string = "v1";',
            "export const API_VERSION: number = 1;",
        )
    )
    _, code, bad_types = _validate_ts(
        tmp_path,
        "types-fail",
        {"src/provider/api.tsx": broken_types},
        rules=[rule("SIG", "signature_conformity")],
        nodes={"src/provider": _signature_provider_node(PROVIDER_TSX)},
    )
    assert code == 1, bad_types
    assert bad_types["frame"]["rules"]["SIG"] == ["signature_conformity", "FAIL"]
    targets = {row["source"]: row["target"] for row in bad_types["frame"]["details"]["SIG"]}
    assert "provider.Item" in targets and "field active" in targets["provider.Item"]
    assert "provider.Role" in targets and "variant Member" in targets["provider.Role"]
    assert "provider.Service" in targets and "field exposed" in targets["provider.Service"]
    assert "provider.API_VERSION" in targets

    ops = [{"name": "greet", "binding": f"{PROVIDER_TS}:greet"}]
    provider = node(
        "provider",
        provides=[{"id": "api", "operations": ops}],
        types=[
            {
                "kind": "record",
                "name": "Item",
                "binding": f"{PROVIDER_TS}:Item",
                "fields": [{"name": "id", "type": "text"}, {"name": "active", "type": "bool"}],
            }
        ],
    )
    consumer = node(
        "consumer",
        requires=[
            {
                "component": "provider",
                "rationale": "Read Item.id through greet.",
                "through": ["api.greet"],
                "uses": [{"type": "Item", "members": ["id"]}],
            }
        ],
    )
    uses_files = {
        "src/provider/api.ts": (
            "export interface Item { id: string; active: boolean; }\n"
            "export function greet(item: Item): string { return item.id; }\n"
        ),
        "src/consumer/main.ts": (
            'import { greet, type Item } from "../provider/api";\n'
            'const item: Item = { id: "1", active: true };\n'
            "export const out = greet(item);\n"
        ),
    }
    _, code, uses_run = _validate_ts(
        tmp_path,
        "grant-uses",
        uses_files,
        rules=[rule("REQ", "complete_requires")],
        nodes={"src/provider": provider, "src/consumer": consumer},
    )
    # The TypeScript collector marks dependency_symbols Unsupported, so REQ stays UNKNOWN.
    assert code == 3, uses_run
    assert uses_run["frame"]["rules"]["REQ"] == ["complete_requires", "UNKNOWN"]
    assert uses_run["frame"]["rule_holds"].get("REQ"), uses_run["frame"]["rule_holds"]


def test_published_typescript_snapshot_surfaces_symbols_and_findings_in_explorer_queries(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Published TypeScript snapshots surface symbols and findings via explorer_queries."""
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    mismatch_src = RICH_TSX.replace(
        "export function greet(name: string, count: number, active: boolean): string",
        "export function greet(name: number, count: number, active: boolean): string",
    )
    root = project(
        tmp_path / "explorer-ts",
        "typescript",
        {"src/provider/api.tsx": mismatch_src},
        rules=[rule("SIG", "signature_conformity")],
        nodes={"src/provider": _signature_provider_node(PROVIDER_TSX)},
    )
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    snapshot, _ = _publish_snapshot(root, release_core, tmp_path / "cache")
    checked = check_store_identity(snapshot, root, release_core)
    identity = None if checked is None else checked.identity()

    def ask(op: str, **args: Any) -> dict[str, Any]:
        return query(snapshot, root, op, args, current=identity)

    overview = ask("overview")
    assert overview["artifact"]["kind"] == "verification"
    assert overview["coverage"]["complete"] is True

    def search_one(name: str, kind: str) -> dict[str, Any]:
        items = ask("search", text=name)["items"]
        return next(
            item for item in items if item.get("display_name") == name and item["kind"] == kind
        )

    greet = search_one("greet", "function")
    assert greet["visibility_detail"]["kind"] == "public" and greet["returns"] == "string"
    assert [(p["name"], p["annotation"]) for p in greet["parameters"]] == [
        ("name", "number"),
        ("count", "number"),
        ("active", "boolean"),
    ]
    assert search_one("internal", "function")["visibility_detail"]["kind"] == "private"

    item = search_one("Item", "class")
    assert item["class_kind"] == "protocol"
    assert {a["name"]: a["annotation"] for a in item["attributes"]} == {
        "id": "string",
        "active": "boolean",
    }

    role = search_one("Role", "class")
    assert role["class_kind"] == "enum" and role["enum_members"] == ["Admin", "Guest"]
    assert search_one("Service", "class")["class_kind"] == "class"

    ping = search_one("ping", "method")
    assert ping["method_kind"] == "instance" and ping["returns"] == "Promise<string>"
    assert search_one("Button", "function")["returns"] == "Element"

    verdict = ask("verdict")
    findings = ask("findings", limit=50)
    verification = ask("verification", limit=50)["verification"]
    assert verdict["status"] == "FAIL" and verdict["exit_code"] == 1
    assert len(findings["items"]) == len(verification["findings"]) == 1
    row = findings["items"][0]
    assert row["rule"] == "SIG" and row["source"] == "provider.api.greet"
    assert "declared text, measured number" in row["target"]
    assert "signature text compared" in row["cause"] and row["locations"]


def test_typescript_numeric_parameter_fails_integer_contract(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """TypeScript `number` (`numeric`) must fail an `integer` parameter contract."""
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    op = _op("fetchSummary", f"{PROVIDER_TS}:fetchSummary", [("limit", "integer")], "text")
    rules = [rule("SIG", "signature_conformity")]
    nodes = {"src/provider": node("provider", provides=[{"id": "api", "operations": [op]}])}
    source = "export function fetchSummary(limit: number): string { return String(limit); }\n"
    _, code, bad = _validate_ts(
        tmp_path, "numeric-integer", {"src/provider/api.ts": source}, rules=rules, nodes=nodes
    )
    assert code == 1, bad
    frame = bad["frame"]
    assert frame["rules"]["SIG"] == ["signature_conformity", "FAIL"]
    assert any(
        row["source"] == "provider.api.fetchSummary"
        and row["target"] == "parameter limit: declared integer, measured number"
        for row in frame["details"]["SIG"]
    ), frame["details"]["SIG"]

    _, code, missing = _validate_ts(
        tmp_path,
        "missing-integer",
        {"src/provider/api.ts": source.replace("limit: number", "limit")},
        rules=rules,
        nodes=nodes,
    )
    assert code == 3, missing
    assert missing["frame"]["rules"]["SIG"] == ["signature_conformity", "UNKNOWN"]
    assert any(
        hold["kind"] == "signature.unmeasured"
        and "provider.api.fetchSummary: annotation missing: limit" in hold["reason"]
        for hold in missing["frame"]["rule_holds"]["SIG"]
    )


def test_dart_remains_refused_for_symbol_level_capabilities(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Dart remains import-level in 5.0 and refuses symbol-level contracts before collection."""
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    port_ops = [{"name": "run", "binding": "shop.lib.data.local:local"}]
    root = project(
        tmp_path / "dart-refused",
        "dart",
        {
            "pubspec.yaml": "name: shop\n",
            "lib/data/local.dart": "int local() => 1;\n",
            "lib/main.dart": "import 'data/local.dart';\nint main() => local();\n",
        },
        scan='language = "dart"\nroots = ["lib"]\nnamespace = "shop"\n',
        rules=[rule("REQ", "complete_requires")],
        nodes={
            "lib/data": node("data", provides=[{"id": "ports", "operations": port_ops}]),
            "lib": node(
                "app_lib",
                requires=[{"component": "data", "rationale": "Use run.", "through": ["ports.run"]}],
            ),
        },
    )
    code, envelope = run("validate", "--root", str(root))
    assert code == 2, envelope
    assert envelope.get("outcome") == "command_refused" and envelope["status"] is None
    assert "Dart is supported at import level" in json.dumps(envelope["refusal"])
