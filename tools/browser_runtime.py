# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Generate or check the Explorer's Flow runtime from its parts (issue 1723).

The Explorer source is the folder `explorer/flow/`: one file for each responsibility. The parts
share one closure, so the runtime joins them in manifest order inside one function: the
page keeps one script and one hash. A part holds its function declarations and the statements of
its responsibility; a statement that runs at load keeps its place in this order.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ASSETS = ROOT / "native/report/assets/explorer"
TOOLS = ROOT / "tools/browser-runtime"


MANIFEST = ASSETS / "flow.assembly.json"


def source() -> tuple[Path, bytes]:
    """Return the artifact path and assembly, with the original bytes of each part."""
    manifest = json.loads(MANIFEST.read_text(encoding="utf-8"))
    parts = (
        manifest["separator"]
        .encode()
        .join((ROOT / path).read_bytes() for path in manifest["parts"])
    )
    assembled = manifest["prefix"].encode() + parts + manifest["suffix"].encode()
    if b"</script" in assembled.lower() or b"<!--" in assembled:
        raise ValueError("The assembled script is not safe to embed in HTML")
    return ROOT / manifest["artifact"], assembled


def runtime(source: bytes) -> bytes:
    """Return the reproducible minified runtime and its source digest."""
    result = subprocess.run(
        [
            "node",
            str(TOOLS / "node_modules/terser/bin/terser"),
            "--config-file",
            str(TOOLS / "options.json"),
        ],
        input=source,
        capture_output=True,
        check=True,
    )
    footer = (
        f"// Generated from flow/; source-sha256={hashlib.sha256(source).hexdigest()}\n"
        "// Owner: tools/browser_runtime.py. Edit a part of flow/; make browser-runtime-generate.\n"
        "// Check: tests/test_report_generated_assets.py\n"
    )
    return result.stdout + b"\n" + footer.encode()


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    path, generated = source()
    if args.check:
        if path.read_bytes() != generated:
            raise SystemExit("flow.runtime.js is stale; run python tools/browser_runtime.py")
    else:
        path.write_bytes(generated)


if __name__ == "__main__":
    main()
