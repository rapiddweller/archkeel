# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Build the core of this checkout once and run the product entry with it.

Consumer: each test that sends a real project through the default path. The shell finds the core
of its own install; a test names the binary that it built, so that a stale build of another
profile cannot answer.
"""

from __future__ import annotations

import contextlib
import io
import json
import os
import shutil
import subprocess
from collections.abc import Iterator
from pathlib import Path
from typing import Any

import pytest
from corpus_support import case, materialized
from filelock import FileLock
from frozen_native import live_files

from archkeel.cli import core_only

ROOT = Path(__file__).resolve().parents[1]
NATIVE = ROOT / "src" / "engine"
SUFFIX = ".exe" if os.name == "nt" else ""


def build_environment() -> dict[str, str]:
    """The environment of every build of the shared `src/engine/target`, the same for all of them.

    The build script reads `ARCHKEEL_VERSION` and cargo relinks the binary when it changes, so an
    exported value, or a builder with another value, would replace the core under a worker that
    runs it. The version is set here, the same as the default of a local build (#1182).
    """
    return {**os.environ, "ARCHKEEL_VERSION": "0+unknown"}


# A corpus case that the core decides with PASS.
HONEST = "probe/sources-test-an-honest-project-gives-pass-in-both-producers-honest"
# A provenance page with one marked component graph and no edge (AD-466): the graph of a contract
# with one component, or with components that do not import each other.
EMPTY_GRAPH = "# Provenance\n\n<!-- archkeel-component-graph -->\n```mermaid\nflowchart LR\n```\n"


def runtime_status(frame: dict[str, Any], rule: str) -> str:
    """Check a runtime probe on both the door row and the window findings."""
    kind, status = frame["rules"][rule]
    links = frame.get("rule_windows", {}).get(rule, {}).get("ids", ())
    if status != "PASS" or not links:
        return status
    assert kind != "windows_accepted" and frame["status"] != "PASS", frame
    # AD-2260 rule 9: an unapproved window makes its acceptance rule FAIL (UNKNOWN: unmeasured).
    cited = {
        window["id"]: frame["rules"][acceptance][1]
        for acceptance, windows in frame["windows"].items()
        if frame["rules"][acceptance][0] == "windows_accepted"
        and frame["rules"][acceptance][1] != "PASS"
        for window in windows
    }
    assert cited.keys() >= set(links), frame
    return "FAIL" if "FAIL" in {cited[key] for key in links} else "UNKNOWN"


def runtime_statuses(result: dict[str, Any]) -> dict[str, str]:
    """Read the door and window decision for all rules of a runtime probe."""
    frame = result.get("frame", {})
    return {rule: runtime_status(frame, rule) for rule in frame.get("rules", {})}


def copy_cited(root: Path, source: Path, contract: str) -> None:
    """Copy each document that the contract `contract` of `source` cites as provenance.

    AD-466: a scan reads its cited documents, so a copy of a tree that a test scans must hold them.
    """
    document = json.loads((source / contract).read_text(encoding="utf-8"))
    cited = {
        path
        for item in [*document.get("components", []), *document.get("rules", [])]
        for path in item.get("provenance", [])
        if not path.startswith("https://")  # An issue is no document of the tree.
    }
    for path in cited:
        (root / path).parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(source / path, root / path)


def copy_native(root: Path, source: Path = ROOT) -> None:
    """Copy `src/engine/` of `source` without its build, and the files outside it that it needs.

    A scan of the copy needs the documents that its contract cites; this copy is for a build only.
    """
    shutil.copytree(
        source / "src" / "engine", root / "src" / "engine", ignore=shutil.ignore_patterns("target")
    )
    # The workspace includes files outside it (`schema/`, the driver of `tools/rustc-facts`).
    # Without them it cannot compile, and a scan of the copy loses the compiler facts (#2127).
    for name in live_files(source):
        if not name.startswith("src/engine/"):
            (root / name).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(source / name, root / name)


def _cargo() -> str:
    cargo = shutil.which("cargo")
    if cargo is None and os.environ.get("CI"):
        pytest.fail("CI must provide cargo for the core tests.")
    if cargo is None:
        pytest.skip("cargo is not installed; install Rust to test changes in native/.")
    return cargo


CACHE_TAG = (
    "Signature: 8a477f597d28d172789f06886806bc55\n"
    "# This file is a cache directory tag created by cargo.\n"
)


def ensure_target_dir(native: Path) -> None:
    """Give `src/engine/target` the `CACHEDIR.TAG` that cargo writes when it creates the directory.

    A test that makes the directory first for the build lock leaves it untagged, and so does an
    older checkout. The core then counts the build output as source and refuses a scan of this
    checkout over its work budget. A missing tag is added; an existing tag is kept.
    """
    target = native / "target"
    target.mkdir(exist_ok=True)
    with contextlib.suppress(FileExistsError), (target / "CACHEDIR.TAG").open("x") as tag:
        tag.write(CACHE_TAG)


def _build(*arguments: str, timeout: int = 1200) -> None:
    ensure_target_dir(NATIVE)
    command = [_cargo(), "build", "--locked", "-q", "-p", "archkeel-core", *arguments]
    # All workers of all test sessions on this checkout share one build lock.
    with FileLock(str(NATIVE / "target" / ".pytest-native-build.lock")):
        done = subprocess.run(
            command,
            cwd=NATIVE,
            env=build_environment(),
            capture_output=True,
            text=True,
            check=False,
            timeout=timeout,
        )
    assert done.returncode == 0, done.stderr


def _copy_core(binary: Path, factory: pytest.TempPathFactory) -> Path:
    copied = factory.mktemp("core-binaries")
    shutil.copy2(binary, copied)
    # The core looks for its call resolver in its own directory.
    helper = NATIVE / "target" / "release" / f"pyrefly{SUFFIX}"
    if helper.is_file():
        shutil.copy2(helper, copied)
    return copied


def _copy_built(factory: pytest.TempPathFactory) -> Path:
    prebuilt = NATIVE / "target" / "release" / f"archkeel-core{SUFFIX}"
    if (binary := prebuilt_core(prebuilt)) is not None:
        return _copy_core(binary, factory)
    target = NATIVE / "target" / "shell"
    _build("--target-dir", str(target))
    with FileLock(str(NATIVE / "target" / ".pytest-native-build.lock")):
        binary = target / "debug" / f"archkeel-core{SUFFIX}"
        check_build_tree(binary)
        return _copy_core(binary, factory)


@pytest.fixture(scope="session")
def built(tmp_path_factory: pytest.TempPathFactory) -> Path:
    """A private copy of the core; another test can relink the shared build."""
    return _copy_built(tmp_path_factory)


def check_build_tree(binary: Path) -> None:
    """Reject a core from another checkout snapshot before the test runs a scan."""
    try:
        done = subprocess.run(
            [str(binary), "--check-build-tree", str(NATIVE)],
            capture_output=True,
            text=True,
            check=False,
            timeout=15,
        )
    except (OSError, subprocess.TimeoutExpired) as error:
        pytest.fail(f"{binary}: cannot check build identity: {error}; run `make core`")
    if done.returncode:
        pytest.fail(
            f"{binary}: build identity check failed; run `make core`\n{done.stderr.rstrip()}"
        )


def prebuilt_core(binary: Path) -> Path | None:
    """The release core when `make` built it for this session (#1205, AD-674), else None.

    `ARCHKEEL_REQUIRE_PREBUILT` is set by the test targets of the Makefile, which depend on
    `make core`, and by the PR gate, which downloads the core of main. A test then never builds
    the shared core:
    a missing binary is a failure of the gate, not a reason to rebuild it under other tests.
    """
    if not os.environ.get("ARCHKEEL_REQUIRE_PREBUILT"):
        return None
    if not binary.is_file():
        pytest.fail(f"{binary} is missing: run `make core` before the tests (#1205)")
    check_build_tree(binary)
    return binary


@pytest.fixture(scope="session")
def release_core() -> Path:
    """The release core: the build that a measurement of time or memory must use."""
    binary = NATIVE / "target" / "release" / f"archkeel-core{SUFFIX}"
    if (prebuilt := prebuilt_core(binary)) is not None:
        return prebuilt
    _build("--release")
    check_build_tree(binary)
    return binary


@pytest.fixture(scope="session")
def core_binary(built: Path) -> Path:
    """The debug core. A test names it as the core of the install for its runs."""
    return built / f"archkeel-core{SUFFIX}"


@contextlib.contextmanager
def case_root(name: str) -> Iterator[Path]:
    with materialized(case(name)) as root:
        yield root.resolve()


def run(*arguments: str) -> tuple[int, dict[str, Any]]:
    """Run the product entry in this process with `--json`; return the exit code and document."""
    output = io.StringIO()
    with contextlib.redirect_stdout(output):
        code = core_only.run([*arguments, "--json"])
    return code, json.loads(output.getvalue())
