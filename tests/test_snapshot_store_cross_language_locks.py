# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Cross-language SQLite `.lease-<slot>` eviction tests (Python `store.py` + `archkeel-store`)."""

from __future__ import annotations

import os
import sqlite3
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor, wait
from pathlib import Path
from threading import Event

import pytest

from archkeel.explorer.snapshot import store
from archkeel.explorer.snapshot.store import _lease
from tests.conftest import build_native_copy

_REPO_HASH = "a" * 64
_EV_KEY = "b" * 64


@pytest.fixture(scope="session")
def store_evict_probe(tmp_path_factory: pytest.TempPathFactory) -> Path:
    """Build the test-only `store-evict-probe` example binary for `archkeel-store`."""
    return build_native_copy(
        tmp_path_factory,
        "store-evict-probe",
        binary="archkeel-store",
        example="store-evict-probe",
    )


def _run_probe(
    probe: Path,
    cache_root: Path,
    final_path: Path,
    *,
    max_cache_bytes: int,
    decision_key: str,
) -> subprocess.CompletedProcess[str]:
    max_gen = max_cache_bytes
    return subprocess.run(
        [
            str(probe),
            str(cache_root),
            _REPO_HASH,
            str(final_path),
            str(max_cache_bytes),
            str(max_gen),
            _EV_KEY,
            decision_key,
        ],
        capture_output=True,
        text=True,
        check=False,
        timeout=30,
    )


def _distinct_store_paths(repo_dir: Path) -> tuple[Path, Path, Path]:
    """Pick three 64-hex store names whose lease slots do not collide."""
    paths: list[Path] = []
    slots: set[Path] = set()
    for index in range(1, 300):
        key = f"{index:064x}"
        candidate = repo_dir / f"{key}.sqlite3"
        slot = _lease(candidate)
        if slot not in slots:
            slots.add(slot)
            paths.append(candidate)
            if len(paths) == 3:
                return paths[0], paths[1], paths[2]
    raise AssertionError("could not find 3 distinct lease slots")


@pytest.mark.parametrize("alias", [False, True] if os.name == "posix" else [False])
def test_rust_eviction_skips_python_leased_store_and_evicts_unleased_store(
    tmp_path: Path, store_evict_probe: Path, alias: bool
) -> None:
    cache_root = tmp_path / "cache"
    repo_dir = cache_root / _REPO_HASH
    repo_dir.mkdir(parents=True)
    store_a, store_b, store_c = _distinct_store_paths(repo_dir)
    assert _lease(store_a) != _lease(store_b)

    generous = 64 * 1024 * 1024
    res_a = _run_probe(
        store_evict_probe,
        cache_root,
        store_a,
        max_cache_bytes=generous,
        decision_key=store_a.stem,
    )
    assert res_a.returncode == 0, res_a.stderr
    res_b = _run_probe(
        store_evict_probe,
        cache_root,
        store_b,
        max_cache_bytes=generous,
        decision_key=store_b.stem,
    )
    assert res_b.returncode == 0, res_b.stderr

    if alias:
        link = tmp_path / "cache-alias"
        link.symlink_to(cache_root, target_is_directory=True)
        cache_root = link
        store_c = link / _REPO_HASH / store_c.name

    now = time.time()
    os.utime(store_a, (now - 120, now - 120))
    os.utime(store_b, (now - 60, now - 60))
    size_a = store_a.stat().st_size
    size_b = store_b.stat().st_size
    # Tight budget fits two Base stores (`store_a + store_c`), forcing eviction of one store.
    tight_budget = size_a + size_b + 4096

    holder_script = (
        "import sys\n"
        "from pathlib import Path\n"
        "from archkeel.explorer.snapshot.store import snapshot_lease\n"
        "p = Path(sys.argv[1])\n"
        "with snapshot_lease(p):\n"
        "    print('LOCKED', flush=True)\n"
        "    sys.stdin.readline()\n"
    )
    proc = subprocess.Popen(
        [sys.executable, "-c", holder_script, str(store_a)],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    try:
        assert proc.stdout is not None
        ready = proc.stdout.readline().strip()
        assert ready == "LOCKED", proc.stderr.read() if proc.stderr else ""

        res_c = _run_probe(
            store_evict_probe,
            cache_root,
            store_c,
            max_cache_bytes=tight_budget,
            decision_key=store_c.stem,
        )
        assert res_c.returncode == 0, res_c.stderr
        assert store_a.exists(), "Rust eviction must skip store leased by Python"
        assert not store_b.exists(), "Rust eviction must delete unleased store under pressure"
        assert store_c.exists(), "New store must publish cleanly after evicting unleased store"
    finally:
        proc.communicate(input="release\n", timeout=5)
        assert proc.returncode == 0


def test_rust_unlocked_eviction_deletes_oldest_unleased_store(
    tmp_path: Path, store_evict_probe: Path
) -> None:
    cache_root = tmp_path / "cache"
    repo_dir = cache_root / _REPO_HASH
    repo_dir.mkdir(parents=True)
    store_a, store_b, store_c = _distinct_store_paths(repo_dir)

    generous = 64 * 1024 * 1024
    assert (
        _run_probe(
            store_evict_probe,
            cache_root,
            store_a,
            max_cache_bytes=generous,
            decision_key=store_a.stem,
        ).returncode
        == 0
    )
    assert (
        _run_probe(
            store_evict_probe,
            cache_root,
            store_b,
            max_cache_bytes=generous,
            decision_key=store_b.stem,
        ).returncode
        == 0
    )

    now = time.time()
    os.utime(store_a, (now - 120, now - 120))
    os.utime(store_b, (now - 60, now - 60))
    tight_budget = store_a.stat().st_size + store_b.stat().st_size + 4096

    res_c = _run_probe(
        store_evict_probe,
        cache_root,
        store_c,
        max_cache_bytes=tight_budget,
        decision_key=store_c.stem,
    )
    assert res_c.returncode == 0, res_c.stderr
    assert not store_a.exists(), "Unlocked eviction must delete oldest store first"
    assert store_b.exists(), "Newer unleased store must stay when oldest satisfies budget"
    assert store_c.exists()


def test_a_reader_waits_until_a_publication_releases_the_lease(tmp_path: Path) -> None:
    snapshot = tmp_path / "store.sqlite3"
    started = Event()

    def read() -> bool:
        started.set()
        with store.snapshot_lease(snapshot):
            return True

    with ThreadPoolExecutor(1) as pool:
        with store._lock(_lease(snapshot), exclusive=True):
            reader = pool.submit(read)
            assert started.wait(10)
            # Without a wait, the reader is refused in this time.
            assert not wait([reader], timeout=0.3).done
        assert reader.result(timeout=10)


def test_a_reader_never_reads_without_a_lease(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr(store, "_READER_TIMEOUT_SECONDS", 0.1)
    snapshot = tmp_path / "store.sqlite3"
    snapshot.write_bytes(b"a reader that opens this file reports another error")
    with store._lock(_lease(snapshot), exclusive=True):
        with pytest.raises(sqlite3.OperationalError) as busy:
            with store.open_snapshot(snapshot):
                pytest.fail("the reader opened the store without a lease")
        assert busy.value.sqlite_errorcode == sqlite3.SQLITE_BUSY
