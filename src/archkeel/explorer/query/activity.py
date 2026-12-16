# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Short-lived local MCP connections and Writer receipts for Studio (AD-3624)."""

from __future__ import annotations

import hashlib
import os
import sqlite3
import time
from collections.abc import Iterator
from contextlib import closing, contextmanager
from dataclasses import dataclass, field
from pathlib import Path
from threading import Event, Thread
from uuid import uuid4

_TTL = 15
_HISTORY = 120


def _database(root: Path) -> Path:
    base = Path(os.environ.get("XDG_CACHE_HOME") or Path.home() / ".cache")
    cache = (base / "archkeel" / "studio").resolve()
    root = root.resolve()
    if cache.is_relative_to(root):
        raise OSError("the Studio cache must be outside the project root")
    return cache / (hashlib.sha256(os.fsencode(root)).hexdigest() + ".sqlite3")


def activity(root: Path) -> dict[str, object] | None:
    """An unavailable cache cannot invalidate a Contract read or identify a writer."""
    try:
        path = _database(root)
        if not path.exists():
            return {"connected": [], "receipts": []}
        now = time.time()
        with closing(sqlite3.connect(path.as_uri() + "?mode=ro", uri=True, timeout=0.1)) as db:
            clients = db.execute(
                "SELECT client FROM sessions WHERE seen BETWEEN ? AND ? ORDER BY client",
                (now - _TTL, now),
            ).fetchall()
            receipts = db.execute(
                "SELECT client, before, after, operation, component FROM receipts "
                "WHERE at BETWEEN ? AND ? ORDER BY rowid DESC LIMIT 16",
                (now - _HISTORY, now),
            )
            keys = [column[0] for column in receipts.description]
            return {
                "connected": [name for (name,) in clients],
                "receipts": [dict(zip(keys, row, strict=True)) for row in receipts],
            }
    except (OSError, sqlite3.Error):
        return None


@dataclass(frozen=True)
class Connection:
    """One local lease. A client name is a display hint, never a credential."""

    _root: Path
    _client: str
    _token: str = field(default_factory=lambda: uuid4().hex, init=False)

    def _write(self, statement: str, *values: object) -> None:
        try:
            path = _database(self._root)
            path.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
            with closing(sqlite3.connect(path, timeout=0.2)) as db, db:
                db.execute(
                    "CREATE TABLE IF NOT EXISTS sessions"
                    "(token TEXT PRIMARY KEY, client TEXT, seen REAL)"
                )
                db.execute(
                    "CREATE TABLE IF NOT EXISTS receipts"
                    "(client TEXT, before TEXT, after TEXT, operation TEXT, "
                    "component TEXT, at REAL)"
                )
                db.execute("DELETE FROM sessions WHERE seen < ?", (time.time() - _TTL,))
                db.execute(
                    "DELETE FROM receipts WHERE at < ? OR rowid <= "
                    "(SELECT max(rowid)-15 FROM receipts)",
                    (time.time() - _HISTORY,),
                )
                db.execute(statement, values)
        except (OSError, sqlite3.Error):
            # Presence is optional. A failed receipt must never turn an applied edit into a retry.
            return

    def _renew(self) -> None:
        self._write(
            "INSERT OR REPLACE INTO sessions VALUES (?, ?, ?)",
            self._token,
            self._client,
            time.time(),
        )

    @contextmanager
    def lease(self) -> Iterator[Connection]:
        """Keep presence only for the lifetime of this initialized stdio session."""
        stop = Event()

        def renew() -> None:
            while not stop.wait(_TTL / 3):
                self._renew()

        self._renew()
        worker = Thread(target=renew, daemon=True)
        worker.start()
        try:
            yield self
        finally:
            stop.set()
            worker.join()
            self._write("DELETE FROM sessions WHERE token = ?", self._token)

    def applied(self, before: str, after: str, edit: dict[str, object]) -> None:
        """Record a confirmed revision transition without its payload."""
        if not self._client or before == after:
            return
        component = edit.get("component") or edit.get("id")
        self._write(
            "INSERT INTO receipts VALUES (?, ?, ?, ?, ?, ?)",
            self._client,
            before,
            after,
            edit["op"],
            component,
            time.time(),
        )
