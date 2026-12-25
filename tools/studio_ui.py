# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Build the Studio assets, or verify a clean build with --check."""

from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import subprocess
import tomllib
from collections.abc import Iterable
from html.parser import HTMLParser
from pathlib import Path
from tempfile import TemporaryDirectory
from threading import Thread
from urllib.request import urlopen

ROOT = Path(__file__).resolve().parents[1]
ASSETS = ROOT / "src/archkeel/cli/assets"
STUDIO = ROOT / "src/studio"
MODULES = STUDIO / "node_modules"
BUNDLE = Path("explorer-app.js")
BUNDLE_CSS = BUNDLE.with_suffix(".css")
LICENSES = Path("explorer-react-flow-licenses.txt")


def toolchain() -> tuple[str, list[str]]:
    node = shutil.which("node")
    # On Windows, call the Node entry directly to preserve quotes in the esbuild define.
    esbuild = MODULES / ("esbuild/bin/esbuild" if os.name == "nt" else ".bin/esbuild")
    if node is None or not esbuild.is_file():
        raise FileNotFoundError("Install Node.js 22, then run `make studio-ui-generate`.")
    return node, [node, str(esbuild)] if os.name == "nt" else [str(esbuild)]


def generator_inputs() -> list[Path]:
    """The schemas and the generators of the generated modules: a change makes the assets stale."""
    return [
        ROOT / "schema/studio-map-page.schema.json",
        ROOT / "schema/archkeel-core-frame-2.schema.json",
        ROOT / "schema/archkeel-contract-6.schema.json",
        STUDIO / "generate-schema.mjs",
        STUDIO / "generate-contract.mjs",
        STUDIO / "standalone-esm.mjs",
        ROOT / "src/archkeel/exchange/core_edit_schema.py",
        ROOT / "tools/studio_ui.py",
    ]


def generated_outputs() -> list[Path]:
    return [
        STUDIO / "src/model/map-page.ts",
        STUDIO / "src/api/map-page-validate.ts",
        STUDIO / "src/design-interface/contract-6.ts",
        STUDIO / "src/design-interface/contract-validate.ts",
        STUDIO / "src/model/writer-edit.ts",
        STUDIO / "src/model/navigation-binding.ts",
        STUDIO / "src/api/navigation-binding-validate.ts",
    ]


def module_sources(sources: Iterable[Path]) -> list[Path]:
    """Select the source files that have standalone JavaScript outputs."""
    return sorted(
        file
        for file in sources
        if file.suffix in {".ts", ".tsx"} and not file.name.endswith(".d.ts")
    )


def assets_are_current() -> bool:
    """Compare each product with what it comes from, never with a sibling product.

    A generated module comes from the schemas and generators. The compiled output comes from every
    source file, the generated modules, the build files and the generators. Generators that run one
    after the other write at different times: that order alone says nothing about staleness.
    """
    source = STUDIO / "src"
    generated = set(generated_outputs())
    sources = [file for file in source.rglob("*") if file.is_file()]
    generators = generator_inputs()
    if not all(file.is_file() for file in (*generated, *generators)):
        return False
    newest_generator = max(file.stat().st_mtime_ns for file in generators)
    if any(file.stat().st_mtime_ns < newest_generator for file in generated):
        return False
    builders = (
        STUDIO / "tsconfig.json",
        STUDIO / "package-lock.json",
    )
    outputs = [ASSETS / file for file in (BUNDLE, BUNDLE_CSS, LICENSES)]
    outputs.extend(
        ASSETS / file.relative_to(source).with_suffix(".js") for file in module_sources(sources)
    )
    latest = max(file.stat().st_mtime_ns for file in (*sources, *builders, *generators))
    return all(file.is_file() and file.stat().st_mtime_ns >= latest for file in outputs)


def _write_licenses(output: Path, metafile: Path) -> None:
    inputs: list[str] = list(json.loads(metafile.read_text(encoding="utf-8"))["inputs"])
    packages = {
        match[1]
        for path in inputs
        if (match := re.search(r"node_modules/((?:@[^/]+/)?[^/]+)/", path.replace("\\", "/")))
    }
    notices = []
    for package in sorted(packages):
        license_file = MODULES / package / "LICENSE"
        try:
            license_text = license_file.read_bytes().decode("utf-8")
        except FileNotFoundError:
            license_text = license_file.with_suffix(".md").read_bytes().decode("utf-8")
        notices.append(f"{package}\n{license_text.strip()}")
    (output / LICENSES).write_text("\n\n".join(notices) + "\n", encoding="utf-8", newline="\n")


def generate_schema_files(node: str, schema: str, types: Path, validator: Path, *part: str) -> None:
    """Write the types and validator of one schema, or of its definition `part` (AD-3419)."""
    subprocess.run(
        [
            node,
            str(STUDIO / "generate-schema.mjs"),
            str(ROOT / "schema" / schema),
            str(types),
            str(validator),
            *part,
        ],
        cwd=STUDIO,
        check=True,
    )


def generate_contract_files(node: str, types: Path, validator: Path) -> None:
    """Write the marker-6 interface and data-type types and validator from the frozen schema."""
    subprocess.run(
        [
            node,
            str(STUDIO / "generate-contract.mjs"),
            str(ROOT / "schema/archkeel-contract-6.schema.json"),
            str(types),
            str(validator),
        ],
        cwd=STUDIO,
        check=True,
    )


def generate_writer_edits(output: Path) -> None:
    """Give Studio the same operation names and fields as CLI and MCP.

    The forms narrow the nested payloads they can author. A new field definition
    must have a known TypeScript type before the generated module can compile.
    """
    from archkeel.exchange.core_edit_schema import EDIT_FIELDS
    from archkeel.exchange.core_schema import contract_definitions

    definitions = contract_definitions()
    lines = [
        "// Generated from core_edit_schema.py by tools/studio_ui.py.",
        "export type WriterEdit<Operation, DataType, Grant, Rule, Position, "
        "NodeDocumentWindowClass, Use> =",
    ]
    for op, fields in EDIT_FIELDS.items():
        members = [f'op: "{op}"']
        for field in fields:
            definition = definitions.get(field.definition, {})
            kind = field.definition
            if definition.get("type") == "string":
                options = definition.get("enum")
                kind = (
                    " | ".join(map(json.dumps, options)) if isinstance(options, list) else "string"
                )
            if field.array:
                kind = f"ReadonlyArray<{kind}>"
            if field.nullable:
                kind += " | null"
            members.append(f"{field.key}: {kind}")
        lines.append("  | { " + "; ".join(members) + " }")
    output.write_text("\n".join(lines) + ";\n", encoding="utf-8", newline="\n")


def generate_into(node: str, targets: list[Path]) -> None:
    """Write the generated modules; `targets` has the order of `generated_outputs`."""
    map_types, map_validator, contract_types, contract_validator, edits, binding, binding_check = (
        targets
    )
    generate_writer_edits(edits)
    generate_schema_files(node, "studio-map-page.schema.json", map_types, map_validator)
    frame = "archkeel-core-frame-2.schema.json"
    generate_schema_files(node, frame, binding, binding_check, "NavigationBinding")
    generate_contract_files(node, contract_types, contract_validator)


def stale_generated(node: str) -> list[Path]:
    """The tracked generated modules that differ from a fresh run of their generators.

    The modules are tracked so that a clean checkout holds every file that Studio imports. The
    generators stay the one source: a file that differs from them is stale.
    """
    tracked = generated_outputs()
    with TemporaryDirectory() as directory:
        fresh = [Path(directory) / f"{index}.ts" for index, _ in enumerate(tracked)]
        generate_into(node, fresh)
        return [
            old
            for old, new in zip(tracked, fresh, strict=True)
            if not old.is_file() or old.read_bytes() != new.read_bytes()
        ]


def compile_into(output: Path) -> None:
    node, esbuild = toolchain()
    generate_into(node, generated_outputs())
    # Checkout tests import standalone ESM modules at their original relative paths.
    source = STUDIO / "src"
    modules = module_sources(file for file in source.rglob("*") if file.is_file())
    subprocess.run(
        [
            *esbuild,
            *(path.relative_to(STUDIO).as_posix() for path in modules),
            "--format=esm",
            "--target=es2022",
            "--outbase=src",
            f"--outdir={output}",
        ],
        cwd=STUDIO,
        check=True,
    )
    # The client module is one bundle: the generated validators need installed helper packages.
    subprocess.run(
        [
            *esbuild,
            "src/api/studio-api.ts",
            "--bundle",
            "--format=esm",
            "--target=es2022",
            f"--outfile={output / 'api/studio-api.js'}",
        ],
        cwd=STUDIO,
        check=True,
    )
    with TemporaryDirectory() as directory:
        metafile = Path(directory) / "esbuild.json"
        subprocess.run(
            [
                *esbuild,
                "src/application/main.tsx",
                "--bundle",
                "--format=esm",
                "--target=es2022",
                "--minify",
                '--define:process.env.NODE_ENV="production"',
                "--external:*/studio-api.js",
                f"--metafile={metafile}",
                f"--outfile={output / BUNDLE}",
            ],
            cwd=STUDIO,
            check=True,
        )
        _write_licenses(output, metafile)


class _PageAssets(HTMLParser):
    def __init__(self) -> None:
        super().__init__()
        self.urls: set[str] = set()

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        if tag in {"link", "script"}:
            self.urls.update(value for key, value in attrs if key in {"href", "src"} and value)


def _check_routes(output: Path) -> None:
    from archkeel.explorer.http import server as core_explorer_http

    # Use the package files and the real routes. The checkout can contain stale output.
    for source in ASSETS.iterdir():
        if (
            source.is_file()
            and source.suffix != ".js"
            and source.name not in {BUNDLE_CSS.name, LICENSES.name}
        ):
            shutil.copyfile(source, output / source.name)
    project = tomllib.loads((ROOT / "pyproject.toml").read_text(encoding="utf-8"))
    mapped: dict[str, str] = project["tool"]["hatch"]["build"]["targets"]["wheel"]["force-include"]
    for original, filename in mapped.items():
        if Path(filename).parent == Path("archkeel/cli/assets"):
            shutil.copyfile(ROOT / original, output / Path(filename).name)
    # Pass the staged asset directory directly rather than monkey-patching module state.
    server = core_explorer_http.open_server(output / "unused.db", ROOT, 0, assets_dir=output)
    with server:
        page = _PageAssets()
        page.feed(server.assets["/"][0].decode("utf-8"))
        thread = Thread(target=server.serve_forever)
        thread.start()
        try:
            for url in sorted(page.urls):
                if not url.startswith("/") or url.startswith("//"):
                    raise ValueError(f"Studio HTML references an asset outside the server: {url}")
                with urlopen(f"http://127.0.0.1:{server.server_port}{url}", timeout=5) as reply:
                    reply.read()
        finally:
            server.shutdown()
            thread.join()


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--check", action="store_true", help="Check a build in a temporary folder.")
    mode.add_argument("--output", type=Path, default=ASSETS, help="Set the asset output folder.")
    args = parser.parse_args()
    try:
        if args.check:
            stale = stale_generated(toolchain()[0])
            if stale:
                names = ", ".join(str(path.relative_to(ROOT)) for path in stale)
                raise ValueError(f"stale generated file: {names}; run `make studio-ui-generate`")
            with TemporaryDirectory() as directory:
                output = Path(directory)
                compile_into(output)
                _check_routes(output)
        else:
            compile_into(args.output.resolve())
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        raise SystemExit(f"Studio assets: {error}") from None


if __name__ == "__main__":
    main()
