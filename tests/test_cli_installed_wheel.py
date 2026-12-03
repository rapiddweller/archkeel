# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-436: a platform wheel, installed alone, gives the verdict of its own core.

Consumer: a user who installs the wheel and has no checkout. `make native-wheel` builds the wheel
of each target of the matrix and gives it in `ARCHKEEL_NATIVE_WHEEL`. Without the variable the
test builds the wheel of this host from the release core of the checkout. Each run starts the
`archkeel` command of a new environment that is not below the checkout.
"""

from __future__ import annotations

import hashlib
import json
import os
import shutil
import subprocess
import sys
from collections.abc import Iterator
from pathlib import Path
from typing import Any

import pytest
import rust_repository
from core_support import HONEST, NATIVE, ROOT, SUFFIX, case_root
from filelock import FileLock

from archkeel.cli.native_scan import SCAN_PROTOCOL, identity
from tools.fixture_tree import fixture_tree

NAME = f"archkeel-core{SUFFIX}"
WINDOWS = os.name == "nt"


def _uv(*arguments: str, **environment: str) -> None:
    uv = shutil.which("uv")
    assert uv is not None, "the installed-wheel tests need uv"
    kept = {
        key: value
        for key, value in os.environ.items()
        if key not in {"ARCHKEEL_BUNDLE_NATIVE", "HATCH_BUILD_NO_HOOKS", "VIRTUAL_ENV"}
    }
    done = subprocess.run(
        [uv, *arguments], env={**kept, **environment}, capture_output=True, text=True, check=False
    )
    assert done.returncode == 0, done.stderr


@pytest.fixture(scope="module")
def reference(request: pytest.FixtureRequest, tmp_path_factory: pytest.TempPathFactory) -> Path:
    """The release core of the checkout: the binary that the wheel must carry."""
    if os.environ.get("ARCHKEEL_NATIVE_WHEEL"):
        # The wheel hook built it in the target directory of the checkout.
        return NATIVE / "target" / "release" / NAME
    built: Path = request.getfixturevalue("release_core")
    # A copy under the build lock: a build of another test session can replace the file.
    with FileLock(str(NATIVE / "target" / ".pytest-native-build.lock")):
        directory = tmp_path_factory.mktemp("core")
        for language in ("rust", "typescript"):
            shutil.copy2(built.with_name(f"archkeel-{language}-collector{SUFFIX}"), directory)
        return Path(shutil.copy2(built, directory / NAME))


@pytest.fixture(scope="module")
def wheel(reference: Path, tmp_path_factory: pytest.TempPathFactory) -> Path:
    given = os.environ.get("ARCHKEEL_NATIVE_WHEEL")
    if given:
        return Path(given).resolve()
    output = tmp_path_factory.mktemp("wheel")
    source = tmp_path_factory.mktemp("wheel-source")
    for name in ("src", "schema", "skills", "native/report/assets"):
        shutil.copytree(
            ROOT / name, source / name, ignore=shutil.ignore_patterns("__pycache__", "_version.py")
        )
    shutil.copy2(ROOT / "pyproject.toml", source)
    shutil.copy2(ROOT / "README.md", source)
    shutil.copy2(ROOT / "native/hatch_build.py", source / "native")
    _uv(
        *("build", "--wheel", "--no-sources", "--out-dir", str(output), str(source)),
        ARCHKEEL_BUNDLE_NATIVE=str(reference),
        SETUPTOOLS_SCM_PRETEND_VERSION="0.0.0",
    )
    assert not (source / "src/archkeel/_version.py").exists()
    (built,) = output.glob("*.whl")
    return built


class Installed:
    """One new environment that holds only the wheel."""

    def __init__(self, wheel: Path, directory: Path) -> None:
        assert not directory.resolve().is_relative_to(ROOT), directory
        venv = directory / "venv"
        _uv("venv", "--python", sys.executable, str(venv))
        # A copy, not a link: a test changes the installed files.
        install = ("pip", "install", "--no-deps", "--link-mode", "copy", "--python", str(venv))
        _uv(*install, str(wheel))
        scripts = venv / ("Scripts" if WINDOWS else "bin")
        self.command = scripts / f"archkeel{SUFFIX}"
        (self.core,) = venv.rglob(f"archkeel/_native/{NAME}")
        self.digest = self.core.with_name(NAME + ".sha256")
        # The environment of a user: no checkout on the import path, and no tool directory.
        self.environment = {
            key: value for key, value in os.environ.items() if key not in {"PYTHONPATH", "PATH"}
        }
        system = Path(os.environ.get("SystemRoot", "")) / "System32"
        places = (system,) if WINDOWS else (Path("/usr/bin"), Path("/bin"))
        self.environment["PATH"] = os.pathsep.join(str(path) for path in places if path.is_dir())

    def run(
        self, *arguments: str, cwd: Path | None = None, path: Path | None = None
    ) -> subprocess.CompletedProcess[str]:
        """Run the installed `archkeel`, in `cwd` and with `path` first on `PATH`."""
        environment = dict(self.environment)
        if path is not None:
            environment["PATH"] = os.pathsep.join([str(path), environment["PATH"]])
        return subprocess.run(
            [str(self.command), *arguments],
            cwd=cwd or self.command.parent,
            env=environment,
            capture_output=True,
            text=True,
            encoding="utf-8",
            check=False,
        )

    def validate(
        self, root: Path, form: str = "--json", cwd: Path | None = None, path: Path | None = None
    ) -> subprocess.CompletedProcess[str]:
        return self.run("validate", "--root", str(root), form, cwd=cwd, path=path)

    def refusal(self, root: Path) -> dict[str, Any]:
        """The typed refusal of `validate`: exit 2, UNKNOWN, no frame and no verdict."""
        done = self.validate(root)
        assert done.returncode == 2, (done.stdout, done.stderr)
        assert "Traceback" not in done.stderr, done.stderr
        result = json.loads(done.stdout)
        assert set(result) == {"command", "outcome", "status", "exit_code", "refusal"}, result
        assert result["status"] == "UNKNOWN" and result["exit_code"] == 2, result
        text = self.validate(root, "--text")
        assert text.returncode == 2, (text.stdout, text.stderr)
        assert "REFUSED -> exit 2" in text.stdout.splitlines()[0], text.stdout
        assert result["refusal"]["kind"] not in text.stdout
        assert "PASS" not in text.stdout
        refusal: dict[str, Any] = result["refusal"]
        return refusal


@pytest.fixture(scope="module")
def installed(wheel: Path, tmp_path_factory: pytest.TempPathFactory) -> Installed:
    return Installed(wheel, tmp_path_factory.mktemp("installed"))


@pytest.fixture
def changed(wheel: Path, tmp_path: Path) -> Installed:
    """An environment of its own, for a test that changes the installed files."""
    return Installed(wheel, tmp_path / "changed")


@pytest.fixture
def crate(reference: Path, tmp_path: Path) -> Path:
    """A Rust project that the core decides with PASS."""
    return rust_repository.repository((tmp_path / "crate").resolve(), reference)


def _broken_crate(reference: Path, directory: Path) -> Path:
    # The app crate uses the base crate, and the contract does not allow it.
    parts = (
        rust_repository.component("base", "base_crate"),
        rust_repository.component("app", "app"),
    )
    return rust_repository.repository(directory.resolve(), reference, components=parts)


@pytest.fixture(params=["rust PASS", "rust FAIL", "typescript UNKNOWN"])
def project(
    request: pytest.FixtureRequest, reference: Path, tmp_path: Path
) -> Iterator[tuple[Path, str]]:
    """A project in its own Git repository, and the verdict that the core gives for it."""
    language, verdict = request.param.split()
    if language == "typescript":
        # One rule needs a rule kind that the core does not decide, so the run is UNKNOWN.
        with case_root("fixture/H-typescript") as root:
            yield root, verdict
    elif verdict == "PASS":
        yield rust_repository.repository((tmp_path / "crate").resolve(), reference), verdict
    else:
        yield _broken_crate(reference, tmp_path / "crate"), verdict


def test_the_installed_core_has_the_digest_that_the_wheel_records(
    wheel: Path, installed: Installed
) -> None:
    # A later checkout build can differ, so compare only the bytes carried by the wheel.
    carried = hashlib.sha256(installed.core.read_bytes()).hexdigest()
    assert installed.digest.read_text(encoding="ascii") == carried
    assert WINDOWS or os.access(installed.core, os.X_OK)
    version = installed.run("--version")
    assert version.returncode == 0, version.stderr
    assert version.stdout.strip() == f"archkeel {wheel.name.split('-')[1]}", version
    assert not (installed.core.parents[1] / "_version.py").exists()


@pytest.mark.parametrize(
    ("status", "code", "page"),
    [
        ("PASS", 0, None),
        ("FAIL", 1, "import app.service.model as model\nimport app.service.secret\n"),
        ("UNKNOWN", 2, "import app.service.model as model\nimport app.missing\n"),
        ("CONDITIONAL_PASS", 0, "import app.service.model as model\n"),
    ],
)
def test_the_installed_wheel_gives_its_cores_verdict_and_report(
    installed: Installed, tmp_path: Path, status: str, code: int, page: str | None
) -> None:
    if page is None:
        with case_root(HONEST) as root:
            _compare_wheel_and_core(installed, root, tmp_path, status, code)
    else:
        edit = {
            "path": "src/app/client/page.py",
            "old": "import app.service.model as model\n",
            "new": page,
        }
        with fixture_tree(ROOT / "fixtures/Q-approved-window", [edit]) as root:
            _compare_wheel_and_core(installed, root, tmp_path, status, code)


def _compare_wheel_and_core(
    installed: Installed, root: Path, tmp_path: Path, status: str, code: int
) -> None:
    request: dict[str, object] = {
        "protocol": SCAN_PROTOCOL,
        "root": str(root.resolve()),
        "config": "archkeel.toml",
        "discover_root": False,
    }
    claim = identity(root)
    assert claim is not None
    request["git_head"], request["dirty"] = claim
    core = subprocess.run(
        [str(installed.core), "scan"],
        input=json.dumps(request),
        cwd=root,
        env=installed.environment,
        capture_output=True,
        text=True,
        encoding="utf-8",
        check=False,
    )
    frame = json.loads(core.stdout)
    done = installed.validate(root)
    result = json.loads(done.stdout)
    assert (frame["status"], result["status"], done.returncode, result["exit_code"]) == (
        status,
        status,
        code,
        code,
    ), (core.stderr, result, done.stderr)
    assert result["frame"] == frame
    if status == "CONDITIONAL_PASS":
        rule = "WINDOWS-ACCEPTED"
        assert frame["rules"][rule][1] == "CONDITIONAL_PASS"
        [premise] = frame["premises"][rule]
        assert premise["approval"]["premise_id"] == premise["subject"] == "P-USER"
    target = tmp_path / "report.json"
    report = installed.run(
        "report", "--root", str(root), "--output", str(target), "--format", "json", "--json"
    )
    report_result = json.loads(report.stdout)
    assert (report_result["status"], report.returncode, report_result["exit_code"]) == (
        status,
        code,
        code,
    ), (report_result, report.stderr)
    assert report_result["frame"] == frame
    assert json.loads(target.read_text(encoding="utf-8")) == frame


@pytest.mark.skipif(not WINDOWS, reason="Windows redirected output")
def test_windows_redirected_text_is_utf8(
    installed: Installed, crate: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.delitem(installed.environment, "PYTHONIOENCODING", raising=False)
    monkeypatch.setitem(installed.environment, "PYTHONUTF8", "0")
    done = installed.validate(crate, "--text")
    assert done.returncode == 0, (done.stdout, done.stderr)
    assert " · " in done.stdout


def test_a_wheel_without_its_binary_or_digest_refuses(changed: Installed, crate: Path) -> None:
    saved = changed.digest.read_bytes()
    changed.digest.unlink()
    assert changed.refusal(crate)["kind"] == "core_binary_not_found"
    changed.digest.write_bytes(saved)
    changed.core.unlink()
    assert changed.refusal(crate)["kind"] == "core_binary_not_found"
    changed.digest.unlink()
    refusal = changed.refusal(crate)
    assert refusal["kind"] == "core_binary_not_found"
    assert "install a platform wheel of archkeel" in refusal["message"]


def test_a_wheel_with_a_wrong_digest_refuses(changed: Installed, crate: Path) -> None:
    recorded = changed.digest.read_text(encoding="ascii")
    changed.digest.write_text("0" * 64, encoding="ascii")
    refusal = changed.refusal(crate)
    assert refusal["kind"] == "core_error" and "digest does not match" in refusal["message"]
    # A changed binary with the recorded digest of the build.
    changed.digest.write_text(recorded, encoding="ascii")
    with changed.core.open("ab") as stream:
        stream.write(b"\0")
    refusal = changed.refusal(crate)
    assert refusal["kind"] == "core_error" and "digest does not match" in refusal["message"]


@pytest.mark.parametrize("worker", ["missing", "wrong-profile"])
def test_a_wheel_with_a_missing_or_wrong_typescript_worker_refuses(
    changed: Installed, worker: str
) -> None:
    ts = changed.core.with_name(f"archkeel-typescript-collector{SUFFIX}")
    if worker == "missing":
        ts.rename(ts.with_suffix(".set-aside"))
    else:
        rust = ts.with_name(f"archkeel-rust-collector{SUFFIX}")
        shutil.copyfile(rust, ts)
        ts.with_name(ts.name + ".sha256").write_text(
            hashlib.sha256(ts.read_bytes()).hexdigest(), encoding="ascii"
        )
    with case_root("fixture/H-typescript") as root:
        contract = root / "architecture-contract.json"
        data = json.loads(contract.read_text())
        data.pop("declarations")
        contract.write_text(json.dumps(data))
        done = changed.validate(root)
    result = json.loads(done.stdout)
    assert done.returncode == result["exit_code"] == 2
    assert result["status"] == "UNKNOWN"
    assert not result.get("frame", {}).get("rules")
    refusal = result["refusal"]
    if worker == "missing":
        assert refusal["kind"] == "core_binary_not_found"
    else:
        assert refusal["kind"] == "collection_refused"
        assert "TypeScript worker" in refusal["message"]


@pytest.mark.skipif(WINDOWS, reason="Windows has no executable bit")
def test_a_wheel_with_a_binary_that_cannot_start_refuses(changed: Installed, crate: Path) -> None:
    changed.core.chmod(0o644)
    refusal = changed.refusal(crate)
    assert refusal["kind"] == "core_error" and "could not execute" in refusal["message"]


def _plant(reference: Path, *places: Path) -> None:
    """Put a core that decides, with its digest, at each place that a lookup could read."""
    digest = hashlib.sha256(reference.read_bytes()).hexdigest()
    for place in places:
        place.mkdir(parents=True, exist_ok=True)
        shutil.copy2(reference, place / NAME)
        (place / f"{NAME}.sha256").write_text(digest, encoding="ascii")


def test_the_lookup_never_runs_a_binary_of_the_project_the_directory_or_the_path(
    changed: Installed, reference: Path, crate: Path, tmp_path: Path
) -> None:
    cwd, tools = tmp_path / "cwd", tmp_path / "tools"
    (crate / "native/core").mkdir(parents=True)
    (crate / "native/core/Cargo.toml").write_text('[package]\nname = "archkeel-core"\n')
    places = (crate, crate / "_native", crate / "archkeel/_native", crate / "native/target/release")
    _plant(reference, *places, cwd, cwd / "_native", tools)
    contract = crate / "architecture-contract.json"
    data = json.loads(contract.read_text())
    data["rules"] = []
    contract.write_text(json.dumps(data))
    rust_repository.commit_tree(crate)

    done = changed.validate(crate, cwd=cwd, path=tools)
    assert Path(json.loads(done.stdout)["core"]["path"]) == changed.core, done.stdout
    # Without its own core the package refuses: no planted binary answers.
    changed.core.unlink()
    changed.digest.unlink()
    for run_in in (cwd, crate):
        done = changed.validate(crate, cwd=run_in, path=tools)
        result = json.loads(done.stdout)
        assert done.returncode == 2 and "frame" not in result, result
        assert result["refusal"]["kind"] == "core_binary_not_found", result


def test_an_installed_package_never_runs_a_build_output_beside_its_environment(
    changed: Installed, reference: Path, crate: Path
) -> None:
    """The checkout lookup is for a package below `src/` of a checkout, not for an install."""
    beside = changed.core.parents[3]
    (beside / "native/core").mkdir(parents=True)
    (beside / "native/core/Cargo.toml").write_text('[package]\nname = "archkeel-core"\n')
    (beside / "pyproject.toml").write_text('[project]\nname = "archkeel"\n')
    _plant(reference, beside / "native/target/release", beside / "native/target/debug")
    shutil.rmtree(changed.core.parent)

    refusal = changed.refusal(crate)
    assert refusal["kind"] == "core_binary_not_found", refusal
    assert "install a platform wheel of archkeel" in refusal["message"]
