# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Record one running Studio per repository root so a second start reuses it (AD-3925)."""

from __future__ import annotations

import hashlib
import json
import os
import signal
import time
from contextlib import suppress
from http.client import HTTPConnection
from pathlib import Path
from typing import Final

IDENTITY_PATH: Final = "/api/v1/studio"
_TIMEOUT: Final = 1.0


def _record_path(root: Path) -> Path:
    default = Path.home() / ".cache"
    cache = Path(os.environ.get("XDG_CACHE_HOME") or default) / "archkeel" / "studio"
    return cache / f"{hashlib.sha256(str(root).encode()).hexdigest()[:24]}.json"


def identity(root: Path) -> dict[str, object]:
    """The body of the identity endpoint: who serves, and for which root."""
    return {"pid": os.getpid(), "root": str(root)}


def _probe(record: object, root: Path, mode: str | None) -> tuple[int, int] | None:
    """Return `(pid, port)` when the recorded server is alive and serves this root."""
    if not isinstance(record, dict):
        return None
    pid, port = record.get("pid"), record.get("port")
    if not isinstance(pid, int) or not isinstance(port, int) or record.get("root") != str(root):
        return None
    if mode is not None and record.get("mode") != mode:
        return None
    try:
        connection = HTTPConnection("127.0.0.1", port, timeout=_TIMEOUT)
        try:
            connection.request("GET", IDENTITY_PATH)
            response = connection.getresponse()
            body = json.loads(response.read(4096))
        finally:
            connection.close()
    except (OSError, ValueError):
        return None
    if response.status != 200 or body != {"pid": pid, "root": str(root)}:
        return None
    return pid, port


def _load(root: Path) -> object:
    try:
        return json.loads(_record_path(root).read_text("utf-8"))
    except (OSError, ValueError):
        return None


def running_url(root: Path, mode: str) -> str | None:
    """The URL of a live Studio for this root and mode, or None."""
    found = _probe(_load(root), root, mode)
    return None if found is None else f"http://127.0.0.1:{found[1]}/"


def stop_running(root: Path) -> None:
    """Stop the live Studio recorded for this root, whatever its mode. A stale record is ignored."""
    found = _probe(_load(root), root, None)
    if found is None:
        return
    with suppress(OSError):
        os.kill(found[0], signal.SIGTERM)
    deadline = time.monotonic() + 5
    while time.monotonic() < deadline and _probe(_load(root), root, None) is not None:
        time.sleep(0.05)


def record(root: Path, port: int, mode: str) -> Path:
    """Write the record of this server. The caller removes it when the server stops."""
    path = _record_path(root)
    path.parent.mkdir(parents=True, mode=0o700, exist_ok=True)
    temporary = path.with_suffix(f".{os.getpid()}.tmp")
    body = {"pid": os.getpid(), "port": port, "root": str(root), "mode": mode}
    temporary.write_text(json.dumps(body), "utf-8")
    temporary.replace(path)
    return path


def forget(path: Path) -> None:
    """Remove the record only when this process wrote it."""
    with suppress(OSError, ValueError):
        if json.loads(path.read_text("utf-8")).get("pid") == os.getpid():
            path.unlink()
