# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The declared Studio and Shell HTTP contract equals the Shell, the asset build and the client.

The TypeScript side is read with the TypeScript compiler API, the Python side with `ast`.
No spelling of a quote can hide an operation or an import.
"""

import ast
import re
from pathlib import Path

import pytest
from ts_runner import read_syntax, toolchain_missing

from archkeel.cli import core_explorer_http

ROOT = Path(__file__).resolve().parents[1]
STUDIO = ROOT / "studio"
pytestmark = pytest.mark.skipif(toolchain_missing() is not None, reason=toolchain_missing() or "")


def _declared(block: str) -> set[str]:
    text = (STUDIO / "architecture.md").read_text(encoding="utf-8")
    body = re.search(rf"<!-- {block} -->(.*?)<!-- /{block} -->", text, re.S)
    assert body, f"architecture.md has no {block} block"
    return set(re.findall(r"^\| `([^`]+)`", body.group(1), re.M))


def _names(command: str, file: Path, work: Path) -> set[str]:
    """The names that the compiler API reads from `file`. An unreadable construct fails the test."""
    result = read_syntax(command, file, work)
    assert result["unreadable"] == 0, (
        f"{file.name}: {result['unreadable']} {command} that cannot be read"
    )
    names = result["names"]
    assert isinstance(names, list)
    return {str(name) for name in names}


def _runtime_imports(work: Path, root: Path = STUDIO / "src") -> set[str]:
    """The routes of the modules that `studio-api.ts` imports at run time: no type-only import."""
    seen: set[str] = set()
    pending = [root / "studio-api.ts"]
    while pending:
        source = pending.pop()
        for specifier in _names("imports", source, work):
            route = f"/{specifier}.js"
            if route not in seen:
                seen.add(route)
                pending.append(root / f"{specifier}.ts")
    return seen


def _externals() -> set[str]:
    """The `--external:*/<file>` options of the asset build, read as string constants."""
    tree = ast.parse((ROOT / "tools/studio_ui.py").read_text(encoding="utf-8"))
    prefix = "--external:*/"
    return {
        f"/{node.value.removeprefix(prefix)}"
        for node in ast.walk(tree)
        if isinstance(node, ast.Constant)
        and isinstance(node.value, str)
        and node.value.startswith(prefix)
    }


def differences(declared: set[str], actual: set[str]) -> tuple[set[str], set[str]]:
    """What the code serves without a declaration, and what is declared but not served."""
    return actual - declared, declared - actual


def test_declared_static_routes_equal_the_shell_routes() -> None:
    assert differences(_declared("studio-routes"), set(core_explorer_http._ROUTES)) == (
        set(),
        set(),
    )


def test_declared_operations_equal_the_shell_operations() -> None:
    assert differences(_declared("studio-operations"), set(core_explorer_http._OPERATIONS)) == (
        set(),
        set(),
    )


def test_every_runtime_module_and_external_import_has_a_route(tmp_path: Path) -> None:
    routes = set(core_explorer_http._ROUTES)
    assert _runtime_imports(tmp_path) == {
        "/map-page-validate.js",
        "/studio-api-source.js",
        "/type-shape.js",
    }
    assert _runtime_imports(tmp_path) <= routes
    assert _externals() == {"/studio-api.js"}
    assert _externals() <= routes


def test_every_operation_the_client_sends_is_declared(tmp_path: Path) -> None:
    operations = _names("operations", STUDIO / "src/studio-api.ts", tmp_path)
    assert len(operations) >= 9
    assert operations <= _declared("studio-operations") | {"stories"}
    source = (ROOT / "src/archkeel/cli/core_explorer_http.py").read_text(encoding="utf-8")
    assert '"/api/v1/story-chat"' in source
    assert '"/api/v1/story-chat"' in (STUDIO / "src/studio-api.ts").read_text(encoding="utf-8")


def test_a_route_that_is_not_declared_fails() -> None:
    routes = set(core_explorer_http._ROUTES)
    assert differences(_declared("studio-routes"), routes | {"/extra.js"}) == ({"/extra.js"}, set())
    assert differences(_declared("studio-routes") | {"/gone.js"}, routes) == (set(), {"/gone.js"})
    assert differences(
        _declared("studio-operations"), set(core_explorer_http._OPERATIONS) | {"leak"}
    ) == (
        {"leak"},
        set(),
    )


@pytest.mark.parametrize(
    "call",
    ["request('bogus')", 'request("bogus")', "request(`bogus`)"],
    ids=["single quote", "double quote", "template literal"],
)
def test_an_operation_in_any_quote_style_is_found(tmp_path: Path, call: str) -> None:
    client = tmp_path / "client.ts"
    client.write_text(f"export const fetchBogus = () => {call};\n", encoding="utf-8")
    assert _names("operations", client, tmp_path) == {"bogus"}


def test_an_operation_that_cannot_be_read_fails(tmp_path: Path) -> None:
    client = tmp_path / "client.ts"
    client.write_text(
        "const name = 'x';\nexport const fetchBogus = () => request(name);\n", encoding="utf-8"
    )
    with pytest.raises(AssertionError, match="cannot be read"):
        _names("operations", client, tmp_path)
    client.write_text(
        "export const fetchBogus = (n: string) => request(`op-${n}`);\n", encoding="utf-8"
    )
    with pytest.raises(AssertionError, match="cannot be read"):
        _names("operations", client, tmp_path)


def test_a_runtime_import_is_found_and_a_type_import_is_not(tmp_path: Path) -> None:
    src = tmp_path / "src"
    src.mkdir()
    (src / "studio-api.ts").write_text(
        "import type { A } from './a.js';\nimport { type B } from './b.js';\n"
        "import { c } from './c.js';\nimport d from './d.js';\nexport * from './e.js';\n",
        encoding="utf-8",
    )
    for name in "cde":
        (src / f"{name}.ts").write_text("export const x = 1;\n", encoding="utf-8")
    assert _runtime_imports(tmp_path, src) == {"/c.js", "/d.js", "/e.js"}
