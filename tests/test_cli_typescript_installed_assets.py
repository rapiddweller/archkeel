# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""An installed package and a plain asset are no gap; a linked workspace package stays one.

Each plant adds `src/a/app.ts` to a TypeScript project that gives PASS. Under `moduleResolution`
bundler a package may name an export condition (`react-server`) that the scan does not observe.
A package that is a real directory inside `node_modules` is the dependency whatever the
condition says. A package that is a link out of `node_modules` is project source, so the gap stays.
A style, image or font file that exists in the tree carries no code; a missing one is unresolved.
Not claimed: `.json`, `.wasm` and `.node` imports (they carry code or data the scan must read).
"""

from __future__ import annotations

import json
from typing import Any

import pytest
from test_cli_core_ts_config_dropped import (
    LINK,
    Files,
    _tsconfig,
    _validate,
)
from test_cli_core_ts_config_dropped import release as release  # the autouse core fixture

LINKED = "Installed package links to workspace source: packages/react/index.d.ts"
BASE: Files = {
    "tsconfig.json": _tsconfig(
        {"compilerOptions": {"module": "ES2022", "moduleResolution": "bundler"}}
    )
}
CONDITIONED = {
    "name": "react",
    "version": "1.0.0",
    "exports": {".": {"react-server": "./server.js", "default": "./index.js"}},
}


def _reasons(document: dict[str, Any]) -> list[str]:
    frame = document["frame"]
    return [gap.get("reason", "") for gap in frame.get("collection_gaps", []) + frame["gaps"]]


def _app(line: str) -> Files:
    return {"src/a/app.ts": f"{line}\nexport const x = 1;\n"}


def _package(where: str) -> Files:
    return {
        f"{where}/package.json": json.dumps(CONDITIONED),
        f"{where}/index.js": "exports.x = 1;\n",
        f"{where}/index.d.ts": "export const x: number;\n",
    }


def test_a_real_installed_package_is_external_whatever_the_export_condition() -> None:
    files = {**BASE, **_app("import { x } from 'react';"), **_package("node_modules/react")}
    code, document = _validate(files)
    assert LINKED not in _reasons(document), document["frame"]["gaps"]
    assert not any("react" in reason for reason in _reasons(document))
    assert code == 0 and document["status"] == "PASS"


def test_an_installed_loader_does_not_affect_either_importer() -> None:
    files = {
        **BASE,
        **_app("import 'pkg';"),
        "src/a/other.ts": "import 'pkg';",
        "node_modules/pkg/package.json": '{"name":"pkg","main":"index.js"}',
        "node_modules/pkg/index.js": "void module[key];",
    }
    code, document = _validate(files)
    assert code == 0 and document["status"] == "PASS"
    assert not _reasons(document)


def test_a_linked_workspace_package_keeps_its_gap_and_never_passes() -> None:
    files = {
        **BASE,
        **_app("import { x } from 'react';"),
        **_package("packages/react"),
        "node_modules/react": f"{LINK}../packages/react",
    }
    code, document = _validate(files)
    assert LINKED in _reasons(document)
    assert code != 0 and document["status"] != "PASS"


def test_an_installed_declaration_cannot_hide_a_workspace_runtime_target() -> None:
    files = {
        **BASE,
        **_app("import 'pkg';"),
        "node_modules/pkg/package.json": '{"name":"pkg","types":"index.d.ts","main":"index.js"}',
        "node_modules/pkg/index.d.ts": "export const x: number;",
        "node_modules/pkg/index.js": f"{LINK}../../packages/pkg/index.js",
        "packages/pkg/index.js": "exports.x = 1;",
    }
    code, document = _validate(files)
    assert (code, document["status"]) == (3, "UNKNOWN")
    assert "Installed package links to workspace source: packages/pkg/index.js" in _reasons(
        document
    )


def test_a_missing_package_is_an_unresolved_module() -> None:
    code, document = _validate({**BASE, **_app("import { x } from 'react';")})
    assert "Unresolved module: react" in _reasons(document)
    assert document["status"] != "PASS" and code != 0


@pytest.mark.parametrize("name", ["app.css", "app.scss", "logo.svg", "logo.png", "ph.jpg"])
@pytest.mark.parametrize("extra", ["", "bundler = true\n"])
def test_an_existing_plain_asset_is_no_gap(name: str, extra: str) -> None:
    files = {**BASE, **_app(f"import './{name}';"), f"src/a/{name}": "x\n"}
    code, document = _validate(files, extra)
    assert not any(name in reason for reason in _reasons(document)), _reasons(document)
    assert code == 0 and document["status"] == "PASS"


@pytest.mark.parametrize("name", ["app.css", "logo.woff2", "pic.gif"])
def test_a_missing_plain_asset_holds_the_run(name: str) -> None:
    code, document = _validate({**BASE, **_app(f"import './{name}';")})
    assert f"Unresolved module: ./{name}" in _reasons(document)
    assert document["status"] != "PASS" and code != 0


@pytest.mark.parametrize("name", ["data.json", "native.node", "mod.wasm"])
def test_a_code_or_data_file_is_not_a_plain_asset(name: str) -> None:
    files = {**BASE, **_app(f"import './{name}';"), f"src/a/{name}": "{}\n"}
    _, document = _validate(files)
    assert document["status"] != "PASS", name
