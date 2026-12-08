# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The declared Studio and Shell HTTP contract equals the Shell, the asset build and the client.

The TypeScript side is read with the TypeScript compiler API, the Python side with `ast`.
No spelling of a quote can hide an operation or an import.
"""

import ast
import re
import tomllib
from pathlib import Path

import pytest
from ts_runner import read_syntax, toolchain_missing

from archkeel.cli import core_explorer_http

ROOT = Path(__file__).resolve().parents[1]
STUDIO = ROOT / "studio"
_SCOPE_CLASSES = ("internal", "boundary", "external", "untargeted")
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


@pytest.mark.usefixtures("studio_assets")
def test_the_api_module_is_one_self_contained_bundle_with_a_route() -> None:
    """The build marks `*/studio-api.js` external and bundles it once, with the helpers of ajv."""
    routes = set(core_explorer_http._ROUTES)
    assert {Path(route).name for route in _externals()} == {"studio-api.js"}
    assert "/api/studio-api.js" in routes
    built = (ROOT / "src/archkeel/cli/assets/api/studio-api.js").read_text(encoding="utf-8")
    assert not re.search(r"""from\s+["']\.""", built)
    # ajv names its helper in a string; a call of `require` would fail in the page.
    assert not re.search(r"""(?<![\w'"])require\(""", built)
    # Every other module of the client is inside the bundle: no route names one.
    assert not {route for route in routes if route.startswith(("/api/", "/model/"))} - {
        "/api/studio-api.js"
    }


def test_every_import_of_the_external_api_module_names_its_route() -> None:
    """The bundle keeps an external specifier as written and the page resolves it against `/`.

    `./studio-api.js` from a file in the `api` folder became `/studio-api.js`, which has no route:
    the module graph failed and the page stayed blank.
    """
    specifier = re.compile(r"""from\s+["']([^"']*studio-api\.js)["']""")
    found = {
        match
        for file in (STUDIO / "src").rglob("*.ts*")
        for match in specifier.findall(file.read_text(encoding="utf-8"))
    }
    assert found == {"../api/studio-api.js"}
    assert "/api/studio-api.js" in core_explorer_http._ROUTES


def test_studio_reads_no_page_global_and_owns_its_layout_engine() -> None:
    """The layout engine is a module of the Studio bundle; no classic script supplies a global."""
    named = [
        file.name
        for file in (STUDIO / "src").rglob("*.ts*")
        if "ArchkeelReportPlacement" in file.read_text(encoding="utf-8")
    ]
    assert named == []
    engine = (STUDIO / "src/uml/layout-engine.ts").read_text(encoding="utf-8")
    assert 'from "elkjs/lib/elk.bundled.js"' in engine
    page = (ROOT / "src/archkeel/cli/assets/explorer.html").read_text(encoding="utf-8")
    assert page.count("<script") == 1 and "explorer-app.js" in page


def test_the_page_admits_only_scripts_of_its_own_origin_and_holds_no_inline_script() -> None:
    """Replaces the hash check of the scripts of the retired report page."""
    policy = core_explorer_http._CSP
    rules = policy.split(";")
    script_rule = next(rule for rule in rules if rule.strip().startswith("script-src"))
    assert script_rule.split() == ["script-src", "'self'"]
    page = (ROOT / "src/archkeel/cli/assets/explorer.html").read_text(encoding="utf-8")
    assert not re.findall(r"<script(?![^>]*\bsrc=)", page)
    assert "onclick=" not in page and "javascript:" not in page


def test_every_operation_the_client_sends_is_declared(tmp_path: Path) -> None:
    operations = _names("operations", STUDIO / "src/api/studio-api.ts", tmp_path)
    assert len(operations) >= 9
    assert operations <= _declared("studio-operations") | {"stories"}
    source = (ROOT / "src/archkeel/cli/core_explorer_http.py").read_text(encoding="utf-8")
    assert '"/api/v1/story-chat"' in source
    assert '"/api/v1/story-chat"' in (STUDIO / "src/api/studio-api.ts").read_text(encoding="utf-8")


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


def test_the_wheel_artifact_list_names_every_built_module() -> None:
    project = tomllib.loads((ROOT / "pyproject.toml").read_text(encoding="utf-8"))
    artifacts = set(project["tool"]["hatch"]["build"]["artifacts"])
    forced = set(project["tool"]["hatch"]["build"]["targets"]["wheel"]["force-include"].values())
    built = {
        f"/src/archkeel/cli/assets/{filename}"
        for filename, _ in core_explorer_http._ROUTES.values()
        if filename.endswith(".js") and f"archkeel/cli/assets/{filename}" not in forced
    }
    assert "/src/archkeel/cli/assets/api/studio-api.js" in built
    assert built <= artifacts, built - artifacts
