# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-732: the core cache is saved only after its own build and carries a tree stamp."""

import os
import shutil
import subprocess
from pathlib import Path
from textwrap import dedent

import pytest
from core_support import SUFFIX, prebuilt_core

ROOT = Path(__file__).parents[1]


def _fake_cargo(tmp_path: Path, succeed: bool = True) -> dict[str, str]:
    """A `cargo` that writes the release core and logs each call; the PATH that finds it."""
    bin_dir = tmp_path / "bin"
    bin_dir.mkdir(exist_ok=True)
    cargo = bin_dir / "cargo"
    cargo.write_text(
        "#!/bin/sh\n"
        f'echo "$@" >> "{tmp_path}/cargo.log"\n'
        f"{'' if succeed else 'exit 1'}\n"
        "mkdir -p target/release\n"
        "cat > target/release/archkeel-core <<'CHECK'\n"
        "#!/bin/sh\n"
        'test "$1" = --check-build-tree || exit 1\n'
        "CHECK\n"
        "chmod +x target/release/archkeel-core\n"
    )
    cargo.chmod(0o755)
    return {**os.environ, "PATH": f"{bin_dir}:{os.environ['PATH']}", "MAKEFLAGS": ""}


def _packaged_resolver(tmp_path: Path) -> None:
    """The Pyrefly executable that `make core` expects beside the core. No test here runs it."""
    resolver = tmp_path / "src/engine/target/release/pyrefly"
    resolver.parent.mkdir(parents=True, exist_ok=True)
    resolver.write_text("#!/bin/sh\nexit 1\n")
    resolver.chmod(0o755)


def _make_core(
    tmp_path: Path,
    env: dict[str, str],
    tree: str | None,
    source: str = "cache",
    require_prebuilt: str | None = None,
) -> subprocess.CompletedProcess:
    _packaged_resolver(tmp_path)
    env = {
        k: v
        for k, v in env.items()
        if k not in ("ARCHKEEL_NATIVE_TREE", "ARCHKEEL_CORE_SOURCE", "ARCHKEEL_REQUIRE_PREBUILT")
    }
    env["ARCHKEEL_CORE_SOURCE"] = source
    if tree is not None:
        env["ARCHKEEL_NATIVE_TREE"] = tree
    if require_prebuilt is not None:
        env["ARCHKEEL_REQUIRE_PREBUILT"] = require_prebuilt
    return subprocess.run(
        ["make", "-s", "-f", str(ROOT / "Makefile"), "core"],
        cwd=tmp_path,
        env=env,
        capture_output=True,
        text=True,
        check=False,
        timeout=120,
    )


def test_make_core_reuses_a_core_only_with_the_stamp_of_its_tree(tmp_path: Path) -> None:
    """AD-732: a binary of another tree is rebuilt; a failed build leaves no stamp."""
    env = _fake_cargo(tmp_path)
    calls = tmp_path / "cargo.log"
    stamp = tmp_path / "src/engine/target/release/archkeel-core.tree"
    assert _make_core(tmp_path, env, "tree-a").returncode == 0
    assert stamp.read_text().strip() == "tree-a" and len(calls.read_text().splitlines()) == 1
    done = _make_core(tmp_path, env, "tree-a")
    assert "is used" in done.stdout and len(calls.read_text().splitlines()) == 1
    assert _make_core(tmp_path, env, "tree-b").returncode == 0
    assert stamp.read_text().strip() == "tree-b" and len(calls.read_text().splitlines()) == 2
    # AD-736: a core that did not come from the cache is never reused, even with a matching stamp.
    before = len(calls.read_text().splitlines())
    assert _make_core(tmp_path, env, "tree-b", source="build").returncode == 0
    assert len(calls.read_text().splitlines()) == before + 1
    assert _make_core(tmp_path, env, "tree-b").returncode == 0
    assert len(calls.read_text().splitlines()) == before + 1
    # No tree: always `cargo build`, no stamp promise.
    assert _make_core(tmp_path, env, None).returncode == 0
    assert len(calls.read_text().splitlines()) == before + 2 and not stamp.exists()
    failing = _fake_cargo(tmp_path, succeed=False)
    assert _make_core(tmp_path, failing, "tree-c").returncode != 0
    assert not stamp.exists()


def test_make_core_with_require_prebuilt_fails_fast_without_cargo(tmp_path: Path) -> None:
    """C1: with ARCHKEEL_REQUIRE_PREBUILT=1, `make core` never invokes cargo build."""
    env = _fake_cargo(tmp_path)
    calls = tmp_path / "cargo.log"
    release_dir = tmp_path / "src/engine/target/release"
    binary = release_dir / "archkeel-core"
    stamp = release_dir / "archkeel-core.tree"

    missing = _make_core(tmp_path, env, "tree-a", require_prebuilt="1")
    assert missing.returncode != 0
    assert "missing or not executable" in missing.stderr
    assert "refusing to invoke cargo build" in missing.stderr
    assert not calls.exists()

    release_dir.mkdir(parents=True, exist_ok=True)
    binary.write_text('#!/bin/sh\ntest "$1" = --check-build-tree || exit 1\n')
    binary.chmod(0o644)
    stamp.write_text("tree-a\n")
    not_exec = _make_core(tmp_path, env, "tree-a", require_prebuilt="1")
    assert not_exec.returncode != 0
    assert "missing or not executable" in not_exec.stderr
    assert not calls.exists()

    binary.chmod(0o755)
    stamp.write_text("tree-other\n")
    stale_stamp = _make_core(tmp_path, env, "tree-a", require_prebuilt="1")
    assert stale_stamp.returncode != 0
    assert "stamp" in stale_stamp.stderr and "tree-a" in stale_stamp.stderr
    assert "refusing to invoke cargo build" in stale_stamp.stderr
    assert not calls.exists()

    stamp.write_text("tree-a\n")
    binary.write_text("#!/bin/sh\nexit 1\n")
    binary.chmod(0o755)
    bad_tree = _make_core(tmp_path, env, "tree-a", require_prebuilt="1")
    assert bad_tree.returncode != 0
    assert "failed build-tree check" in bad_tree.stderr
    assert "refusing to invoke cargo build" in bad_tree.stderr
    assert not calls.exists()

    binary.write_text('#!/bin/sh\ntest "$1" = --check-build-tree || exit 1\n')
    binary.chmod(0o755)
    ok = _make_core(tmp_path, env, "tree-a", source="build", require_prebuilt="1")
    assert ok.returncode == 0, ok.stderr
    assert "is used" in ok.stdout
    assert not calls.exists()


def test_make_runner_tests_with_require_prebuilt_fails_fast_without_cargo(tmp_path: Path) -> None:
    """C1: with ARCHKEEL_REQUIRE_PREBUILT=1, `make runner-tests` never invokes cargo test."""
    env = _fake_cargo(tmp_path)
    calls = tmp_path / "cargo.log"
    env["ARCHKEEL_REQUIRE_PREBUILT"] = "1"
    missing = subprocess.run(
        ["make", "-s", "-f", str(ROOT / "Makefile"), "runner-tests"],
        cwd=tmp_path,
        env=env,
        capture_output=True,
        text=True,
        check=False,
        timeout=60,
    )
    assert missing.returncode != 0
    assert "missing or not executable" in missing.stderr
    assert "refusing to invoke cargo test" in missing.stderr
    assert not calls.exists()

    binary = tmp_path / "src/engine/target/release/archkeel-runner-tests"
    binary.parent.mkdir(parents=True, exist_ok=True)
    binary.write_text("#!/bin/sh\nexit 0\n")
    binary.chmod(0o644)
    not_exec = subprocess.run(
        ["make", "-s", "-f", str(ROOT / "Makefile"), "runner-tests"],
        cwd=tmp_path,
        env=env,
        capture_output=True,
        text=True,
        check=False,
        timeout=60,
    )
    assert not_exec.returncode != 0
    assert "missing or not executable" in not_exec.stderr
    assert "refusing to invoke cargo test" in not_exec.stderr
    assert not calls.exists()

    binary.chmod(0o755)
    present = subprocess.run(
        ["make", "-s", "-f", str(ROOT / "Makefile"), "runner-tests"],
        cwd=tmp_path,
        env=env,
        capture_output=True,
        text=True,
        check=False,
        timeout=60,
    )
    assert present.returncode == 0, present.stderr
    assert "is used" in present.stdout
    assert not calls.exists()


def test_a_matching_cache_stamp_does_not_hide_a_stale_core(tmp_path: Path) -> None:
    env = _fake_cargo(tmp_path)
    assert _make_core(tmp_path, env, "tree-a").returncode == 0
    binary = tmp_path / "src/engine/target/release/archkeel-core"
    original = binary.read_text()
    binary.write_text("#!/bin/sh\nexit 1\n")
    assert _make_core(tmp_path, env, "tree-a").returncode == 0
    assert binary.read_text() == original
    assert len((tmp_path / "cargo.log").read_text().splitlines()) == 2


@pytest.mark.skipif(shutil.which("cargo") is None, reason="cargo is the build oracle")
@pytest.mark.parametrize("root", ["src/engine", "tools/rustc-facts"])
def test_make_core_rebuilds_after_a_new_root_input(tmp_path: Path, root: str) -> None:
    native = tmp_path / "src" / "engine"
    driver = tmp_path / "tools" / "rustc-facts"
    driver.mkdir(parents=True)
    native.mkdir(parents=True)
    (tmp_path / "data").mkdir()
    (tmp_path / "data/archkeel-python-tests.txt").write_text("test/\n")
    (tmp_path / "data/archkeel-source-suffixes.txt").write_text(".rs\n")
    (native / "Cargo.toml").write_text('[workspace]\nresolver = "2"\nmembers = ["archkeel-core"]\n')
    (native / "probe.rs").write_text(
        dedent("""\
            fn main() -> Result<(), String> {
                let digest = env!("ARCHKEEL_CODE_DIGEST");
                if let Some(native) = std::env::args_os().nth(2) {
                    archkeel_build_support::check_tree(std::path::Path::new(&native), digest)
                } else {
                    println!("{digest}");
                    Ok(())
                }
            }
            """)
    )
    support = native / "build-support"
    shutil.copytree(ROOT / "src" / "engine" / "build-support" / "src", support / "src")
    (support / "Cargo.toml").write_text(
        '[package]\nname = "archkeel-build-support"\nversion = "0.0.0"\nedition = "2021"\n'
        '[dependencies]\nsha2 = "0.10"\n'
    )
    package = native / "archkeel-core"
    package.mkdir()
    (package / "Cargo.toml").write_text(
        '[package]\nname = "archkeel-core"\nversion = "0.0.0"\nedition = "2021"\n'
        '[[bin]]\nname = "archkeel-core"\npath = "../probe.rs"\n'
        '[dependencies]\narchkeel-build-support = { path = "../build-support" }\n'
        '[build-dependencies]\narchkeel-build-support = { path = "../build-support" }\n'
    )
    (package / "build.rs").write_text("fn main() { archkeel_build_support::emit(); }\n")
    env = {
        **os.environ,
        "CARGO_TARGET_DIR": str(native / "target"),
        "MAKEFLAGS": "",
    }
    subprocess.run(
        ["cargo", "generate-lockfile", "--manifest-path", str(native / "Cargo.toml")],
        cwd=ROOT / "src" / "engine",
        env=env,
        check=True,
        timeout=60,
    )
    shutil.copy2(ROOT / "src" / "engine" / "rust-toolchain.toml", native)
    built = _make_core(tmp_path, env, "tree-a")
    assert built.returncode == 0, built.stderr
    core = native / "target" / "release" / f"archkeel-core{SUFFIX}"
    command = [str(core), "--check-build-tree", str(native)]
    (tmp_path / root / "new-table.txt").write_text("new build input\n")
    stale = subprocess.run(command, capture_output=True, text=True, check=False, timeout=15)
    assert stale.returncode != 0
    assert "core is from a different native tree" in stale.stderr
    rebuilt = _make_core(tmp_path, env, "tree-a")
    assert rebuilt.returncode == 0, rebuilt.stderr
    subprocess.run(command, check=True, timeout=15)
    assert "is used" in _make_core(tmp_path, env, "tree-a").stdout


def test_the_core_refuses_a_different_checkout(tmp_path: Path, release_core: Path) -> None:
    native = tmp_path / "src" / "engine"
    native.mkdir(parents=True)
    (native / "Cargo.toml").write_text("[workspace]\n")
    (tmp_path / "tools/rustc-facts").mkdir(parents=True)
    (tmp_path / "data").mkdir()
    (tmp_path / "data/archkeel-python-tests.txt").write_text("test/\n")
    (tmp_path / "data/archkeel-source-suffixes.txt").write_text(".rs\n")
    done = subprocess.run(
        [str(release_core), "--check-build-tree", str(native)],
        capture_output=True,
        text=True,
        check=False,
    )
    assert done.returncode != 0
    assert "core is from a different native tree" in done.stderr


def test_the_prebuilt_fixture_accepts_the_core_alone(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("ARCHKEEL_REQUIRE_PREBUILT", "1")
    binary = Path(shutil.copy2(release_core, tmp_path))
    assert prebuilt_core(binary) == binary


def test_built_fixture_reuses_prebuilt_core_without_cargo(
    tmp_path: Path,
    tmp_path_factory: pytest.TempPathFactory,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    import core_support

    native = tmp_path / "src" / "engine"
    release_dir = native / "target" / "release"
    release_dir.mkdir(parents=True)
    binary = release_dir / f"archkeel-core{SUFFIX}"
    binary.write_bytes(b"core-stub")
    helper = release_dir / f"pyrefly{SUFFIX}"
    helper.write_bytes(b"pyrefly-stub")
    monkeypatch.setattr(core_support, "NATIVE", native)
    monkeypatch.setenv("ARCHKEEL_REQUIRE_PREBUILT", "1")
    checked: list[Path] = []
    monkeypatch.setattr(core_support, "check_build_tree", checked.append)
    monkeypatch.setattr(
        core_support,
        "_build",
        lambda *_a, **_k: pytest.fail("built must not invoke cargo when prebuilt core is required"),
    )

    copied = core_support._copy_built(tmp_path_factory)
    assert checked == [binary]
    assert copied != release_dir
    assert (copied / binary.name).read_bytes() == binary.read_bytes()
    assert (copied / helper.name).read_bytes() == helper.read_bytes()


def test_built_fixture_fails_closed_when_prebuilt_core_missing(
    tmp_path: Path,
    tmp_path_factory: pytest.TempPathFactory,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    import core_support

    native = tmp_path / "src" / "engine"
    (native / "target" / "release").mkdir(parents=True)
    monkeypatch.setattr(core_support, "NATIVE", native)
    monkeypatch.setenv("ARCHKEEL_REQUIRE_PREBUILT", "1")
    monkeypatch.setattr(
        core_support,
        "_build",
        lambda *_a, **_k: pytest.fail("missing prebuilt core must fail closed without cargo"),
    )

    with pytest.raises(pytest.fail.Exception, match="is missing"):
        core_support._copy_built(tmp_path_factory)


@pytest.mark.parametrize(
    ("profile_arg", "profile_env", "expected"),
    [
        (None, None, "false,16,1"),
        ("gate", None, "false,16,1"),
        ("release", None, ",,"),
        (None, "release", ",,"),
    ],
)
def test_make_core_defaults_to_gate_profile_and_allows_release_override(
    tmp_path: Path,
    profile_arg: str | None,
    profile_env: str | None,
    expected: str,
) -> None:
    """`make core` defaults to `gate`; explicit `release` keeps the Cargo release profile."""
    _packaged_resolver(tmp_path)
    bin_dir = tmp_path / "bin"
    bin_dir.mkdir()
    cargo = bin_dir / "cargo"
    profile_log = tmp_path / "profile.log"
    cargo.write_text(
        "#!/bin/sh\n"
        f'printf "%s,%s,%s\\n" "${{CARGO_PROFILE_RELEASE_LTO:-}}" '
        f'"${{CARGO_PROFILE_RELEASE_CODEGEN_UNITS:-}}" '
        f'"${{CARGO_PROFILE_RELEASE_OPT_LEVEL:-}}" > "{profile_log}"\n'
        "mkdir -p target/release\n"
        "cat > target/release/archkeel-core <<'CHECK'\n"
        "#!/bin/sh\n"
        'test "$1" = --check-build-tree || exit 1\n'
        "CHECK\n"
        "chmod +x target/release/archkeel-core\n"
    )
    cargo.chmod(0o755)
    env = {
        k: v
        for k, v in os.environ.items()
        if not k.startswith("CARGO_PROFILE_RELEASE_")
        and k not in ("ARCHKEEL_CORE_PROFILE", "ARCHKEEL_REQUIRE_PREBUILT")
    }
    env["PATH"] = f"{bin_dir}:{env['PATH']}"
    env["MAKEFLAGS"] = ""
    if profile_env is not None:
        env["ARCHKEEL_CORE_PROFILE"] = profile_env
    cmd = ["make", "-s", "-f", str(ROOT / "Makefile"), "core"]
    if profile_arg is not None:
        cmd.append(f"ARCHKEEL_CORE_PROFILE={profile_arg}")
    done = subprocess.run(cmd, cwd=tmp_path, env=env, capture_output=True, text=True, timeout=60)
    assert done.returncode == 0, done.stderr
    assert profile_log.read_text().strip() == expected


def test_full_verification_keeps_release_profile_explicitly() -> None:
    text = (ROOT / ".github/workflows/full-verification.yml").read_text(encoding="utf-8")
    assert "uses: ./.github/workflows/_tests.yml\n    with:\n      profile: release\n" in text
