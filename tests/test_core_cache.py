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
from core_support import COLLECTORS, SUFFIX, prebuilt_core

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
        "for worker in rust typescript; do\n"
        '    test "$(cat "$2/target/release/archkeel-$worker-collector")" = built || exit 1\n'
        "done\n"
        "CHECK\n"
        "echo built > target/release/archkeel-rust-collector\n"
        "echo built > target/release/archkeel-typescript-collector\n"
        "chmod +x target/release/archkeel-*\n"
    )
    cargo.chmod(0o755)
    return {**os.environ, "PATH": f"{bin_dir}:{os.environ['PATH']}", "MAKEFLAGS": ""}


def _make_core(
    tmp_path: Path, env: dict[str, str], tree: str | None, source: str = "cache"
) -> subprocess.CompletedProcess:
    (tmp_path / "native").mkdir(exist_ok=True)
    env = {
        k: v for k, v in env.items() if k not in ("ARCHKEEL_NATIVE_TREE", "ARCHKEEL_CORE_SOURCE")
    }
    env["ARCHKEEL_CORE_SOURCE"] = source
    if tree is not None:
        env["ARCHKEEL_NATIVE_TREE"] = tree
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
    stamp = tmp_path / "native/target/release/archkeel-core.tree"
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


@pytest.mark.parametrize("worker", ["rust", "typescript"])
def test_a_matching_cache_stamp_does_not_hide_a_stale_worker(tmp_path: Path, worker: str) -> None:
    env = _fake_cargo(tmp_path)
    assert _make_core(tmp_path, env, "tree-a").returncode == 0
    binary = tmp_path / f"native/target/release/archkeel-{worker}-collector"
    binary.write_text("stale\n")
    assert _make_core(tmp_path, env, "tree-a").returncode == 0
    assert binary.read_text() == "built\n"
    assert len((tmp_path / "cargo.log").read_text().splitlines()) == 2


@pytest.mark.skipif(shutil.which("cargo") is None, reason="cargo is the build oracle")
@pytest.mark.parametrize("root", ["native", "tools/rustc-facts"])
def test_make_core_rebuilds_after_a_new_root_input(tmp_path: Path, root: str) -> None:
    native = tmp_path / "native"
    driver = tmp_path / "tools" / "rustc-facts"
    driver.mkdir(parents=True)
    native.mkdir()
    packages = ("archkeel-core", *COLLECTORS)
    members = ", ".join(f'"{name}"' for name in packages)
    (native / "Cargo.toml").write_text(f'[workspace]\nresolver = "2"\nmembers = [{members}]\n')
    (native / "probe.rs").write_text(
        dedent("""\
            fn main() -> Result<(), String> {
                let digest = env!("ARCHKEEL_CODE_DIGEST");
                if let Some(native) = std::env::args_os().nth(2) {
                    let core = std::env::current_exe().unwrap();
                    let suffix = std::env::consts::EXE_SUFFIX;
                    let workers = ["archkeel-rust-collector", "archkeel-typescript-collector"]
                        .map(|name| core.with_file_name(format!("{name}{suffix}")));
                    archkeel_build_support::check_tree(
                        std::path::Path::new(&native), &workers, digest,
                    )
                } else {
                    println!("{digest}");
                    Ok(())
                }
            }
            """)
    )
    support = (ROOT / "native" / "build-support").as_posix()
    for name in packages:
        package = native / name
        package.mkdir()
        (package / "Cargo.toml").write_text(
            f'[package]\nname = "{name}"\nversion = "0.0.0"\nedition = "2021"\n'
            f'[[bin]]\nname = "{name}"\npath = "../probe.rs"\n'
            f'[dependencies]\narchkeel-build-support = {{ path = "{support}" }}\n'
            f'[build-dependencies]\narchkeel-build-support = {{ path = "{support}" }}\n'
        )
        (package / "build.rs").write_text("fn main() { archkeel_build_support::emit(); }\n")
    env = {
        **os.environ,
        "CARGO_TARGET_DIR": str(native / "target"),
        "MAKEFLAGS": "",
    }
    subprocess.run(
        ["cargo", "generate-lockfile", "--manifest-path", str(native / "Cargo.toml")],
        cwd=ROOT / "native",
        env=env,
        check=True,
        timeout=60,
    )
    shutil.copy2(ROOT / "native" / "rust-toolchain.toml", native)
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
    native = tmp_path / "native"
    native.mkdir()
    (native / "Cargo.toml").write_text("[workspace]\n")
    done = subprocess.run(
        [str(release_core), "--check-build-tree", str(native)],
        capture_output=True,
        text=True,
        check=False,
    )
    assert done.returncode != 0
    assert "core is from a different native tree" in done.stderr


def test_the_prebuilt_fixture_requires_the_workers_to_identify_their_tree(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("ARCHKEEL_REQUIRE_PREBUILT", "1")
    binary = Path(shutil.copy2(release_core, tmp_path))
    for name in COLLECTORS:
        shutil.copy2(release_core.with_name(f"{name}{SUFFIX}"), tmp_path)
    assert prebuilt_core(binary) == binary
    worker = tmp_path / f"{COLLECTORS[0]}{SUFFIX}"
    shutil.copy2(release_core, worker)
    with pytest.raises(pytest.fail.Exception, match=r"worker .* has no build identity"):
        prebuilt_core(binary)
