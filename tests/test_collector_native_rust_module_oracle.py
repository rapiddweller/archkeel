# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-335: the module edges of the Rust collector equal the errors of `cargo check`.

Consumer: the entry criterion of slice 5b-2c. The oracle is the compiler. For a module `m` of
`native/`, delete the line `mod m;` from a copy and run `cargo check --all-features`. The files with
a name resolution error in the crate of `m` must be exactly the files with an edge into `m` or
into a module below it. A production scope is used (no `--tests`), as the request that excludes
test sources reads it. `make native-check` runs the seven modules below; a run over all 108
modules of `native/` was a one-off and is not part of the gate.
"""

from __future__ import annotations

import json
import shutil
import subprocess
import zlib
from pathlib import Path
from typing import Any

import pytest
from frozen_native import frozen_root as frozen_root

RESOLUTION_ERRORS = {
    "E0432",
    "E0433",
    "E0412",
    "E0425",
    "E0405",
    "E0422",
    "E0423",
    "E0531",
    "E0599",
}
MODULES = [
    "archkeel_rust_collector.paths",
    "archkeel_rust_collector.tokens",
    "archkeel_rust_collector.manifest",
    "archkeel_rust_collector.resolve",
    "archkeel_rust_collector.scan",
    "archkeel_typescript_collector.kinds",
    "archkeel_typescript_collector.sites",
]


def _facts(binary: Path, root: Path) -> dict[str, Any]:
    request = {
        "protocol_version": "9.0.0",
        "snapshot": {"root": str(root), "git_head": "0" * 40, "dirty": False},
        "scope": {"roots": ["native"], "namespace": "native", "exclude_test_sources": True},
        "resolver": {"language": "rust"},
    }
    done = subprocess.run([str(binary)], input=json.dumps(request).encode(), capture_output=True)
    assert done.returncode == 0, done.stderr
    return json.loads(zlib.decompress(done.stdout))["facts"]  # type: ignore[no-any-return]


def _crate(module: str) -> str:
    return ".".join(module.split(".")[:2])


@pytest.fixture(scope="module")
def facts(rust_binary: Path, frozen_root: Path) -> dict[str, Any]:
    if shutil.which("cargo") is None:
        pytest.skip("cargo is not installed; install Rust to run the oracle.")
    return _facts(rust_binary, frozen_root)


@pytest.fixture(scope="module")
def target(tmp_path_factory: pytest.TempPathFactory) -> Path:
    """One build directory for all runs: the registry crates compile once."""
    return tmp_path_factory.mktemp("target")
