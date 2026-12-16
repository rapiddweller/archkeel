# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Record one running Studio for each root and shape; a second start reuses it (AD-3925)."""

from __future__ import annotations

import hashlib
import hmac
import json
import os
import secrets
import sqlite3
import time
from contextlib import ExitStack, closing, suppress
from http.client import HTTPConnection, HTTPException
from pathlib import Path
from typing import Final

from ...exchange.core_json import CoreError

IDENTITY_PATH: Final = "/api/v1/studio"
SHUTDOWN_PATH: Final = "/api/v1/studio/shutdown"
TOKEN_HEADER: Final = "X-Archkeel-Token"
_TIMEOUT: Final = 1.0
_STOP_SECONDS: Final = 5.0
_START_SECONDS: Final = 5.0


def _record_path(root: Path, shape: str) -> Path:
    default = Path.home() / ".cache"
    cache = Path(os.environ.get("XDG_CACHE_HOME") or default) / "archkeel" / "studio"
    key = "\0".join((str(root), shape)).encode()
    return cache / f"{hashlib.sha256(key).hexdigest()[:24]}.json"


def identity(root: Path) -> dict[str, object]:
    """The body of the identity endpoint: who serves, and for which root."""
    return {"pid": os.getpid(), "root": str(root)}


def token_ok(expected: str | None, supplied: str) -> bool:
    """True when the caller holds the token of this Studio."""
    return expected is not None and hmac.compare_digest(expected.encode(), supplied.encode())


def _request(port: int, method: str, path: str, headers: dict[str, str]) -> tuple[int, object]:
    """One loopback request. Any transport or decoding failure raises OSError or ValueError."""
    connection = HTTPConnection("127.0.0.1", port, timeout=_TIMEOUT)
    try:
        connection.request(method, path, headers=headers)
        response = connection.getresponse()
        return response.status, json.loads(response.read(4096) or b"null")
    except HTTPException as error:
        raise OSError(str(error)) from error
    finally:
        connection.close()


def _load(root: Path, shape: str) -> dict[str, object] | None:
    """The record when it is well formed and names this root and shape, else None."""
    try:
        record = json.loads(_record_path(root, shape).read_text("utf-8"))
    except (OSError, ValueError):
        return None
    if not isinstance(record, dict):
        return None
    if not (
        isinstance(record.get("pid"), int)
        and isinstance(record.get("port"), int)
        and isinstance(record.get("token"), str)
        and record.get("root") == str(root)
        and record.get("shape") == shape
    ):
        return None
    return record


def _live_port(root: Path, shape: str) -> int | None:
    """The port of the live Studio of this root and shape, else None."""
    found = _load(root, shape)
    if found is None:
        return None
    port = found["port"]
    assert isinstance(port, int)
    try:
        status, body = _request(port, "GET", IDENTITY_PATH, {})
    except (OSError, ValueError):
        return None
    return port if status == 200 and body == {"pid": found["pid"], "root": str(root)} else None


def running_url(root: Path, shape: str) -> str | None:
    """The URL of a live Studio for this root and shape, or None."""
    port = _live_port(root, shape)
    return None if port is None else f"http://127.0.0.1:{port}/"


def claim(owner: ExitStack, root: Path, shape: str) -> str | None:
    """Return a verified URL or reserve this shape until the server closes."""
    path = _record_path(root, shape).with_suffix(".lock")
    deadline = time.monotonic() + _START_SECONDS
    try:
        path.parent.mkdir(parents=True, mode=0o700, exist_ok=True)
        guard = owner.enter_context(closing(sqlite3.connect(path, timeout=0.05)))
        while True:
            try:
                guard.execute("BEGIN EXCLUSIVE")
                # An older Studio can have a live record without a lock.
                return running_url(root, shape)
            except sqlite3.OperationalError as error:
                if error.sqlite_errorcode != sqlite3.SQLITE_BUSY:
                    raise
            if url := running_url(root, shape):
                return url
            if time.monotonic() >= deadline:
                raise CoreError("another Studio owns this start but did not answer; retry")
    except (OSError, sqlite3.Error) as error:
        raise CoreError(f"cannot reserve the Studio instance: {error}") from error


def stop_running(root: Path, shape: str) -> None:
    """Ask the live Studio of this root and shape to stop, with its own token.

    A stale record is ignored. A refusal or a Studio that stays live raises CoreError."""
    port = _live_port(root, shape)
    found = _load(root, shape)
    if port is None or found is None:
        return
    host = f"127.0.0.1:{port}"
    headers = {TOKEN_HEADER: str(found["token"]), "Origin": f"http://{host}"}
    try:
        status, _ = _request(port, "POST", SHUTDOWN_PATH, headers)
    except (OSError, ValueError) as error:
        raise CoreError(
            f"the running Studio at {host} did not accept --restart: {error}"
        ) from error
    if status != 200:
        raise CoreError(f"the running Studio at {host} refused --restart (HTTP {status})")
    deadline = time.monotonic() + _STOP_SECONDS
    while _live_port(root, shape) is not None:
        if time.monotonic() > deadline:
            raise CoreError(f"the running Studio at {host} did not stop within 5 seconds")
        time.sleep(0.05)


def new_token() -> str:
    """A random secret for one Studio. The server and its record hold it."""
    return secrets.token_hex(16)


def record(root: Path, shape: str, port: int, token: str) -> Path:
    """Write the record of this server, readable only by its owner.

    The caller removes the record when the server stops."""
    path = _record_path(root, shape)
    path.parent.mkdir(parents=True, mode=0o700, exist_ok=True)
    body = {"pid": os.getpid(), "port": port, "root": str(root), "shape": shape, "token": token}
    temporary = path.with_suffix(f".{os.getpid()}.tmp")
    descriptor = os.open(temporary, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    with os.fdopen(descriptor, "w", encoding="utf-8") as stream:
        stream.write(json.dumps(body))
    temporary.replace(path)
    return path


def forget(path: Path) -> None:
    """Remove the record only when this process wrote it."""
    with suppress(OSError, ValueError, AttributeError):
        if json.loads(path.read_text("utf-8")).get("pid") == os.getpid():
            path.unlink()
