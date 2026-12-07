# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Build the Studio assets, or type-check and verify a clean build with --check."""

from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import subprocess
import tomllib
from html.parser import HTMLParser
from pathlib import Path
from tempfile import TemporaryDirectory
from threading import Thread
from unittest.mock import patch
from urllib.request import urlopen

ROOT = Path(__file__).resolve().parents[1]
ASSETS = ROOT / "src/archkeel/cli/assets"
STUDIO = ROOT / "studio"
MODULES = STUDIO / "node_modules"
COMPILER = ROOT / "tools/browser-runtime/node_modules/typescript/bin/tsc"
BUNDLE = Path("explorer-app.js")
BUNDLE_CSS = BUNDLE.with_suffix(".css")
LICENSES = Path("explorer-react-flow-licenses.txt")


def toolchain() -> tuple[str, list[str]]:
    node = shutil.which("node")
    # On Windows, call the Node entry directly to preserve quotes in the esbuild define.
    esbuild = MODULES / ("esbuild/bin/esbuild" if os.name == "nt" else ".bin/esbuild")
    if node is None or not COMPILER.is_file() or not esbuild.is_file():
        raise FileNotFoundError("Install Node.js 22, then run `make studio-ui-generate`.")
    return node, [node, str(esbuild)] if os.name == "nt" else [str(esbuild)]


def generator_inputs() -> list[Path]:
    """The schemas and the generators of the generated modules: a change makes the assets stale."""
    return [
        ROOT / "schema/studio-map-page.schema.json",
        ROOT / "schema/archkeel-contract-6.schema.json",
        STUDIO / "generate-schema.mjs",
        STUDIO / "generate-contract.mjs",
        STUDIO / "portable-validator.mjs",
    ]


def generated_outputs() -> list[Path]:
    return [
        STUDIO / "src/generated/map-page.ts",
        STUDIO / "src/map-page-validate.ts",
        STUDIO / "src/generated/contract-6.ts",
        STUDIO / "src/contract-validate.ts",
    ]


def assets_are_current() -> bool:
    """Compare each product with what it comes from, never with a sibling product.

    A generated module comes from the schemas and generators. The compiled output comes from every source file,
    the generated modules, the build files and the generators. Generators that run one after the other write
    their modules at different times: that order alone says nothing about staleness.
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
        Path(__file__),
        ROOT / "tools/browser-runtime/package-lock.json",
    )
    outputs = [ASSETS / file for file in (BUNDLE, BUNDLE_CSS, LICENSES)]
    outputs.extend(
        ASSETS / file.relative_to(source).with_suffix(".js")
        for file in sources
        if file.suffix in {".ts", ".tsx"} and not file.name.endswith(".d.ts")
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


def generate_schema_files(node: str) -> None:
    """Write the map types and validator from the one schema (AD-3419); neither is versioned."""
    (STUDIO / "src/generated").mkdir(exist_ok=True)
    subprocess.run(
        [
            node,
            str(STUDIO / "generate-schema.mjs"),
            str(ROOT / "schema/studio-map-page.schema.json"),
            str(STUDIO / "src/generated/map-page.ts"),
            str(STUDIO / "src/map-page-validate.ts"),
        ],
        cwd=STUDIO,
        check=True,
    )


def generate_contract_files(node: str) -> None:
    """Write the marker-6 interface and data-type types and validator from the frozen schema."""
    subprocess.run(
        [
            node,
            str(STUDIO / "generate-contract.mjs"),
            str(ROOT / "schema/archkeel-contract-6.schema.json"),
            str(STUDIO / "src/generated/contract-6.ts"),
            str(STUDIO / "src/contract-validate.ts"),
        ],
        cwd=STUDIO,
        check=True,
    )


def compile_into(output: Path) -> None:
    node, esbuild = toolchain()
    generate_schema_files(node)
    generate_contract_files(node)
    subprocess.run(
        [node, str(COMPILER), "--project", str(STUDIO), "--outDir", str(output)],
        check=True,
    )
    with TemporaryDirectory() as directory:
        metafile = Path(directory) / "esbuild.json"
        subprocess.run(
            [
                *esbuild,
                "src/app/main.tsx",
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
    from archkeel.cli import core_explorer_http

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
    with patch.object(core_explorer_http, "_ASSETS", output):
        server = core_explorer_http._ExplorerServer(output / "unused.db", ROOT, None, 0)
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
