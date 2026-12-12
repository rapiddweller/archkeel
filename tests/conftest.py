# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
import os
import shutil
import subprocess
from pathlib import Path

import oracle_support
import pytest
from core_support import built as built
from core_support import core_binary as core_binary
from core_support import ensure_target_dir
from core_support import release_core as release_core
from filelock import FileLock

ROOT = Path(__file__).parents[1]


@pytest.fixture
def typescript_compiler(monkeypatch: pytest.MonkeyPatch) -> Path:
    compiler = ROOT / "tools/browser-runtime/node_modules/typescript/lib/typescript.js"
    assert compiler.is_file(), "run make browser-runtime-install"
    monkeypatch.setenv("ARCHKEEL_ALLOW_TYPESCRIPT", "1")
    monkeypatch.setenv("ARCHKEEL_TYPESCRIPT_COMPILER", str(compiler))
    return compiler


def pytest_configure(config: pytest.Config) -> None:
    """AD-1048: an oracle test never skips in CI, and each selected oracle runs once."""
    config.pluginmanager.register(oracle_support, "oracle_support")
    for tool in ("python312", "python314", "cargo", "node", "dart"):
        config.addinivalue_line("markers", f"oracle_{tool}: compares a verdict with {tool}")


@pytest.fixture(autouse=True)
def no_machine_environment(monkeypatch: pytest.MonkeyPatch) -> None:
    """A test sees no setting of the machine that runs it.

    It must never append to the CI job summary (CI test jobs showed such rows), and a `make core` it
    starts must not wait for a slot of the developer's shared build lock.
    """
    monkeypatch.delenv("GITHUB_STEP_SUMMARY", raising=False)
    monkeypatch.delenv("ARCHKEEL_HEAVY_LOCK", raising=False)


STUDIO_TEST_PREFIXES = ("test_explorer_", "test_design_")


@pytest.fixture(autouse=True)
def studio_tests_need_assets(request: pytest.FixtureRequest) -> None:
    """A Studio test serves or reads the built bundle, so it depends on the asset build.

    A marker added after collection cannot add a fixture, so an autouse fixture asks for it.
    """
    if request.path.name.startswith(STUDIO_TEST_PREFIXES):
        request.getfixturevalue("studio_assets")


@pytest.fixture(scope="session")
def studio_assets() -> None:
    """Build the Studio assets once, even when pytest starts several workers."""
    from tools.studio_ui import assets_are_current, toolchain

    try:
        toolchain()
    except FileNotFoundError as error:
        if os.environ.get("CI"):
            pytest.fail(str(error), pytrace=False)
        pytest.skip(str(error))
    artifacts = ROOT / "test-artifacts"
    artifacts.mkdir(exist_ok=True)
    with FileLock(str(artifacts / ".pytest-studio-assets.lock")):
        if assets_are_current():
            return
        done = subprocess.run(
            ["uv", "run", "--locked", "python", "tools/studio_ui.py"],
            cwd=ROOT,
            check=False,
        )
        if done.returncode:
            pytest.fail("The Studio asset build failed. See the compiler output.", pytrace=False)


def install_rust_toolchain(cargo: str) -> None:
    """Install the toolchain that native/rust-toolchain.toml pins, under the build lock.

    rustup installs a missing toolchain at the first `cargo` call. Two such calls at the same time
    fail to rename the same download, so a test that runs `cargo` without the lock calls this first.
    """
    native = ROOT / "src" / "native"
    ensure_target_dir(native)
    with FileLock(str(native / "target" / ".pytest-native-build.lock")):
        done = subprocess.run(
            [cargo, "--version"], cwd=native, capture_output=True, text=True, check=False
        )
    assert done.returncode == 0, done.stderr


def build_native_copy(
    factory: pytest.TempPathFactory,
    label: str,
    features: tuple[str, ...] = (),
    *,
    binary: str,
    example: str | None = None,
) -> Path:
    """Build the debug collector and copy it for this worker (AD-316).

    All workers of all test sessions on this checkout share one build lock. The lock covers the
    build and the copy: a worker never copies the file while another worker builds. The `dump`
    feature has a target directory of its own, because it changes the binary. A copy that fails
    after a good build is tried once more, and the second error is the one that shows.
    """
    cargo = shutil.which("cargo")
    # A Rust toolchain is required only for changes in native/; CI always has one.
    if cargo is None and os.environ.get("CI"):
        pytest.fail("CI must provide cargo for the native TypeScript collector tests.")
    if cargo is None:
        pytest.skip("cargo is not installed; install Rust to test changes in native/.")
    native = ROOT / "src" / "native"
    target = native / "target"
    command = [cargo, "build", "--manifest-path", str(native / "Cargo.toml"), "--locked"]
    if example is not None:
        command += ["-p", binary, "--example", example]
    if features:
        target = target / "dump"
        command += ["--features", ",".join(features), "--target-dir", str(target)]
    name = (example or binary) + (".exe" if os.name == "nt" else "")
    output = target / "debug"
    if example is not None:
        output /= "examples"
    copy = factory.mktemp(label) / name
    ensure_target_dir(native)
    with FileLock(str(native / "target" / ".pytest-native-build.lock")):
        for attempt in (1, 2):
            built = subprocess.run(
                command,
                # The working directory selects the toolchain that native/rust-toolchain.toml pins.
                cwd=native,
                capture_output=True,
                text=True,
                check=False,
            )
            assert built.returncode == 0, built.stderr
            try:
                shutil.copy2(output / name, copy)
            except FileNotFoundError:
                if attempt == 2:
                    raise
            else:
                break
    return copy


@pytest.fixture(scope="session")
def native_binary(tmp_path_factory: pytest.TempPathFactory) -> Path:
    """The raw facts adapter for the TypeScript oracles."""
    return build_native_copy(
        tmp_path_factory,
        "native",
        binary="archkeel-typescript-collector",
        example="typescript-facts-oracle",
    )


@pytest.fixture(scope="session")
def python_dump_binary(tmp_path_factory: pytest.TempPathFactory) -> Path:
    """The native Python collector with the test-only `dump` feature (AD-334)."""
    return build_native_copy(
        tmp_path_factory, "native-dump-python", ("dump",), binary="archkeel-python-collector"
    )


@pytest.fixture(scope="session")
def harness_core(tmp_path_factory: pytest.TempPathFactory) -> Path:
    """The debug core with the test feature `harness`: the `check` and `dual-run` request kinds,
    which a release binary does not have (#1095)."""
    return build_native_copy(
        tmp_path_factory, "native-harness", ("harness",), binary="archkeel-core"
    )


@pytest.fixture(scope="session")
def rust_binary(tmp_path_factory: pytest.TempPathFactory) -> Path:
    """The raw facts adapter for the Rust oracles."""
    return build_native_copy(
        tmp_path_factory,
        "native-rust",
        binary="archkeel-rust-collector",
        example="rust-facts-oracle",
    )


@pytest.hookimpl(optionalhook=True)
def pytest_testnodedown(error: object | None) -> None:
    # xdist can return success after a worker crashes during collection.
    if error is not None:
        pytest.exit(f"Test worker crashed: {error}", returncode=1)


def pytest_addoption(parser: pytest.Parser) -> None:
    parser.addoption(
        "--area",
        action="append",
        help="run only the test files of this area (tools/areas.py); repeat for more areas",
    )


_SHARED_SCOPES = frozenset({"class", "module", "package"})


def _shares_a_fixture(item: pytest.Item) -> bool:
    """True if the test uses a fixture that other tests of its file reuse in the same process.

    A session fixture runs once in each worker in all cases, so it does not count. An item without
    fixture data, for example a doctest, stays with its file.
    """
    info = getattr(item, "_fixtureinfo", None)
    if info is None:
        return True
    return any(
        definition.scope in _SHARED_SCOPES
        for definitions in info.name2fixturedefs.values()
        for definition in definitions
    )


# AD-674: a test that needs a debug build of the workspace (a copy of a collector or of the core) is
# marked `debug_build`. The PR gate leaves them out: it builds only the release core.
# The main tier runs them.
DEBUG_BUILD_FIXTURES = frozenset(
    {
        "built",
        "core_binary",
        "native_binary",
        "python_dump_binary",
        "harness_core",
        "rust_binary",
    }
)


@pytest.hookimpl(tryfirst=True)
def pytest_collection_modifyitems(config: pytest.Config, items: list[pytest.Item]) -> None:
    # Imported here: some tests copy this file alone into a temporary project.
    from tools.areas import AREAS, area_of, is_heavy, is_slow

    for item in items:
        if is_slow(item.path.name):
            item.add_marker(pytest.mark.slow)
        if is_heavy(item.path.name):
            item.add_marker(pytest.mark.heavy)
        if DEBUG_BUILD_FIXTURES & set(getattr(item, "fixturenames", ())):
            item.add_marker(pytest.mark.debug_build)
    wanted = config.getoption("area")
    if wanted is not None:
        for area in wanted:
            if area not in AREAS:
                raise pytest.UsageError(f"--area={area} is not an area in tools/areas.py")
        kept = [item for item in items if area_of(item.path.name) in wanted]
        if not kept:
            raise pytest.UsageError(f"--area={wanted} selects no tests")
        config.hook.pytest_deselected(items=[item for item in items if item not in kept])
        items[:] = kept
    # With --dist=loadgroup, a test without a group can run on any free worker. The tests of a file
    # that use a module, class or package fixture stay on one worker, so that the fixture runs once.
    # A whole file on one worker sets the least time of its job: one file took 17 minutes in Full.
    for item in items:
        if _shares_a_fixture(item):
            item.add_marker(pytest.mark.xdist_group(item.path.name))


def pytest_collection_finish(session: pytest.Session) -> None:
    """A requested area that holds no test after the marker filter fails, also beside a full one.

    This runs after `-m` has deselected tests, so an area whose tests are all slow, heavy or debug
    builds cannot pass as an area that ran (AD-1250).
    """
    from tools.areas import AREAS, area_of

    wanted = session.config.getoption("area")
    if wanted is None:
        return
    present = {area_of(item.path.name) for item in session.items}
    # pytest calls this hook in a `finally`: an unknown area was already refused above.
    empty = [area for area in wanted if area in AREAS and area not in present]
    if empty:
        raise pytest.UsageError(f"--area={empty} selects no tests after the marker filter")
