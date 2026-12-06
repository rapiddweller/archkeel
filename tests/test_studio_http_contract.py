# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The declared Studio and Shell HTTP contract equals the Shell, the asset build and the client."""

import re
from pathlib import Path

from archkeel.cli import core_explorer_http

ROOT = Path(__file__).resolve().parents[1]
STUDIO = ROOT / "studio"


def _declared(block: str) -> set[str]:
    text = (STUDIO / "architecture.md").read_text(encoding="utf-8")
    body = re.search(rf"<!-- {block} -->(.*?)<!-- /{block} -->", text, re.S)
    assert body, f"architecture.md has no {block} block"
    return set(re.findall(r"^\| `([^`]+)`", body.group(1), re.M))


def _runtime_imports() -> set[str]:
    """The routes of the modules that `studio-api.ts` imports at run time: no `import type`."""
    seen: set[str] = set()
    pending = [STUDIO / "src/studio-api.ts"]
    while pending:
        source = pending.pop()
        for specifier in re.findall(
            r'^import (?!type)[^;]*? from "\./([^"]+)\.js";', source.read_text("utf-8"), re.M
        ):
            route = f"/{specifier}.js"
            if route not in seen:
                seen.add(route)
                pending.append(STUDIO / "src" / f"{specifier}.ts")
    return seen


def _externals() -> set[str]:
    text = (ROOT / "tools/studio_ui.py").read_text(encoding="utf-8")
    return {f"/{name}" for name in re.findall(r'--external:\*/([^"]+)"', text)}


def _client_operations() -> set[str]:
    text = (STUDIO / "src/studio-api.ts").read_text(encoding="utf-8")
    return set(re.findall(r'request\("([a-z_]+)"', text))


def differences(declared: set[str], actual: set[str]) -> tuple[set[str], set[str]]:
    """What the code serves without a declaration, and what is declared but not served."""
    return actual - declared, declared - actual


def test_declared_static_routes_equal_the_shell_routes() -> None:
    assert differences(_declared("studio-routes"), set(core_explorer_http._ROUTES)) == (set(), set())


def test_declared_operations_equal_the_shell_operations() -> None:
    assert differences(_declared("studio-operations"), set(core_explorer_http._OPERATIONS)) == (set(), set())


def test_every_runtime_module_and_external_import_has_a_route() -> None:
    routes = set(core_explorer_http._ROUTES)
    assert _runtime_imports() == {"/studio-api-source.js", "/type-shape.js"}
    assert _runtime_imports() <= routes
    assert _externals() == {"/studio-api.js"}
    assert _externals() <= routes


def test_every_operation_the_client_sends_is_declared() -> None:
    declared = _declared("studio-operations") | {"stories"}
    assert _client_operations() <= declared
    source = (ROOT / "src/archkeel/cli/core_explorer_http.py").read_text(encoding="utf-8")
    assert '"/api/v1/story-chat"' in source
    assert '"/api/v1/story-chat"' in (STUDIO / "src/studio-api.ts").read_text(encoding="utf-8")


def test_a_route_that_is_not_declared_fails() -> None:
    routes = set(core_explorer_http._ROUTES)
    assert differences(_declared("studio-routes"), routes | {"/extra.js"}) == ({"/extra.js"}, set())
    assert differences(_declared("studio-routes") | {"/gone.js"}, routes) == (set(), {"/gone.js"})
    assert differences(_declared("studio-operations"), set(core_explorer_http._OPERATIONS) | {"leak"}) == (
        {"leak"}, set(),
    )
