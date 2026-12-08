# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The declared Studio and Shell HTTP contract equals the Shell, the asset build and the client.

The TypeScript side is read with the TypeScript compiler API, the Python side with `ast`.
No spelling of a quote can hide an operation or an import.
"""

import ast
import json
import re
import subprocess
import tomllib
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from urllib.request import urlopen

import pytest
from ts_runner import read_syntax, toolchain_missing

from archkeel.cli import core_explorer_http
from archkeel.cli.core_explorer_http import _ExplorerServer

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


def _runtime_imports(work: Path, root: Path = STUDIO / "src") -> set[str]:
    """The routes of the modules that `studio-api.ts` imports at run time: no type-only import."""
    seen: set[str] = set()
    pending = [root / "api/studio-api.ts"]
    while pending:
        source = pending.pop()
        for specifier in _names("imports", source, work):
            # A specifier is relative to the importing file; the route is the path below `src`.
            target = (source.parent / specifier).resolve().relative_to(root.resolve())
            route = f"/{target}.js"
            if route not in seen:
                seen.add(route)
                pending.append(root / f"{target}.ts")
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
        "/api/map-page-validate.js",
        "/api/studio-api-map.js",
        "/api/studio-api-source.js",
        "/model/type-shape.js",
    }
    assert _runtime_imports(tmp_path) <= routes
    # The build marks `*/studio-api.js` external; its route is the path of the compiled module.
    assert {Path(route).name for route in _externals()} == {"studio-api.js"}
    assert "/api/studio-api.js" in routes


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


def test_studio_reads_no_global_of_the_page_and_the_loader_passes_the_layout() -> None:
    """The page loader owns `ArchkeelReportPlacement`; Studio gets the function through `mount`."""
    named = [
        file.name
        for file in (STUDIO / "src").rglob("*.ts*")
        if "ArchkeelReportPlacement" in file.read_text(encoding="utf-8")
    ]
    assert named == []
    loader = (ROOT / "native/report/assets/explorer/explorer-start.js").read_text(encoding="utf-8")
    assert "mount(host, (graph) => window.ArchkeelReportPlacement.layout(graph))" in loader
    assert '"/explorer-start.js"' in (ROOT / "src/archkeel/cli/core_explorer_http.py").read_text()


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


def test_a_runtime_import_is_found_and_a_type_import_is_not(tmp_path: Path) -> None:
    src = tmp_path / "src"
    (src / "api").mkdir(parents=True)
    (src / "api/studio-api.ts").write_text(
        "import type { A } from './a.js';\nimport { type B } from './b.js';\n"
        "import { c } from './c.js';\nimport d from './d.js';\nexport * from './e.js';\n",
        encoding="utf-8",
    )
    for name in "cde":
        (src / "api" / f"{name}.ts").write_text("export const x = 1;\n", encoding="utf-8")
    assert _runtime_imports(tmp_path, src) == {"/api/c.js", "/api/d.js", "/api/e.js"}


@pytest.mark.usefixtures("studio_assets")
def test_the_shell_serves_the_generated_map_validator(tmp_path: Path) -> None:
    built = ROOT / "src/archkeel/cli/assets/api/map-page-validate.js"
    with (
        _ExplorerServer(tmp_path / "unused.db", ROOT, None, 0) as server,
        ThreadPoolExecutor() as pool,
    ):
        running = pool.submit(server.serve_forever)
        try:
            url = f"http://127.0.0.1:{server.server_port}/api/map-page-validate.js"
            with urlopen(url, timeout=5) as reply:
                assert reply.headers["Content-Type"].startswith("text/javascript")
                served = reply.read()
        finally:
            server.shutdown()
            running.result(timeout=5)
    assert served == built.read_bytes()
    # The bytes are the validator of the schema: they accept a reply and refuse an extra key.
    module = tmp_path / "served-validator.mjs"
    module.write_bytes(served)
    counts = {key: {"drawn": 0, "underlying": 0, "not_drawn": 0} for key in _SCOPE_CLASSES}
    reply = {
        "snapshot": "s", "parent": "system", "view": "components", "items": [], "groups": [],
        "scope_chain": [], "stubs": [], "edges": [], "scope_counts": counts, "next_cursor": None,
        "total": 0, "group_total": 0, "stub_total": 0, "edge_total": 0, "scope_complete": True,
        "coverage": None, "module_overview": False, "module_total": None,
    }  # fmt: skip
    (tmp_path / "reply.json").write_text(json.dumps(reply), encoding="utf-8")
    script = (
        f'import validate from "{module.as_uri()}";'
        'import { readFileSync } from "node:fs";'
        f'const reply = JSON.parse(readFileSync("{tmp_path / "reply.json"}", "utf8"));'
        "console.log(JSON.stringify([validate(reply), validate({ ...reply, invented: 1 })]));"
    )
    result = subprocess.run(
        ["node", "--input-type=module", "-e", script], capture_output=True, text=True, check=False
    )
    assert result.stdout.strip() == "[true,false]", result.stderr


def test_the_wheel_artifact_list_names_every_built_module() -> None:
    project = tomllib.loads((ROOT / "pyproject.toml").read_text(encoding="utf-8"))
    artifacts = set(project["tool"]["hatch"]["build"]["artifacts"])
    forced = set(project["tool"]["hatch"]["build"]["targets"]["wheel"]["force-include"].values())
    built = {
        f"/src/archkeel/cli/assets/{filename}"
        for filename, _ in core_explorer_http._ROUTES.values()
        if filename.endswith(".js") and f"archkeel/cli/assets/{filename}" not in forced
    }
    assert "/src/archkeel/cli/assets/api/map-page-validate.js" in built
    assert built <= artifacts, built - artifacts
