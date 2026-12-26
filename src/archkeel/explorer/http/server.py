# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Serve Studio views and user-requested story creation on loopback."""

from __future__ import annotations

import json
import sqlite3
from collections.abc import Callable, Sequence
from contextlib import ExitStack
from enum import Enum
from html import escape
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from threading import Lock, Thread
from urllib.parse import parse_qs, parse_qsl, urlsplit

from ...exchange.core_contract import (
    MAX_EDIT_BYTES,
    could_not_run,
    read_tree,
    run_edit,
)
from ...exchange.core_json import CoreError, CoreRefused
from ..draft.write import draft_contract
from ..query.activity import activity
from ..query.dispatch import query
from ..query.startup import ScanState, SnapshotSession
from ..snapshot.core_explorer_identity import FingerprintResult
from ..snapshot.runs import Run
from ..stories.agent import create_story
from ..stories.library import list_stories, read_story
from .callers import ReadCallers, callers_response
from .instance import IDENTITY_PATH, SHUTDOWN_PATH, TOKEN_HEADER, identity, token_ok

_COMPARISON = "comparison"
_ASSETS = Path(__file__).parents[2] / "cli" / "assets"
_ROUTES = {
    "/": ("explorer.html", "text/html; charset=utf-8"),
    "/explorer-app.js": ("explorer-app.js", "text/javascript; charset=utf-8"),
    "/explorer-app.css": ("explorer-app.css", "text/css; charset=utf-8"),
    "/api/studio-api.js": ("api/studio-api.js", "text/javascript; charset=utf-8"),
    "/explorer-story.css": ("explorer-story.css", "text/css; charset=utf-8"),
    "/explorer.css": ("explorer.css", "text/css; charset=utf-8"),
    "/explorer-tokens.css": ("explorer-tokens.css", "text/css; charset=utf-8"),
}
_OPERATIONS = frozenset(
    (
        "overview atlas engineering_review children search relations evidence source story map "
        "callers rules findings verdict verify unknowns limitations windows proposals verification"
    ).split()
) | {_COMPARISON}
_CSP = (
    "default-src 'none'; script-src 'self'; style-src 'self'; font-src data:; "
    "connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
)


class _Post(Enum):
    STOP = SHUTDOWN_PATH
    RETRY = "/api/v1/startup/retry"
    EDIT = "/api/v1/contract/edit"
    DRAFT = "/api/v1/contract/draft"
    RESCAN = "/api/v1/contract/rescan"
    COMPILER_FACTS = "/api/v1/contract/collect-compiler-facts"
    CHAT = "/api/v1/story-chat"


class _ExplorerState(SnapshotSession):
    """Mutable server state owned separately from ThreadingHTTPServer inheritance (Q01/SoC)."""

    def __init__(
        self,
        path: Path | None,
        root: Path,
        confirm: Callable[[], None] | None = None,
        fingerprint: Callable[[], FingerprintResult] | None = None,
        core: Callable[[], Path] | None = None,
        token: str | None = None,
        reasons: dict[Path, str] | None = None,
    ) -> None:
        self.callers: ReadCallers | None = None  # set by a live launch
        self.token = token  # the secret of `--restart`; None when the Studio is not recorded
        super().__init__(path, reasons)
        self.root = root
        self.confirm = confirm
        self.fingerprint = fingerprint
        self.core = core
        self.write_lock = Lock()
        self.chat_lock = Lock()


def run_rescan(state: _ExplorerState, *, collect_compiler_facts: bool = False) -> str | None:
    """Return the published snapshot ID, or None if a scan is already running."""
    with state.rescan_turn() as free:
        if not free:
            return None
        with state.write_lock:
            return state.run_rescan(collect_compiler_facts=collect_compiler_facts).stem


class StudioServer(ThreadingHTTPServer):
    """The local Studio server. Its session stays private to the transport."""

    # A browser loads the Studio module graph in parallel.
    request_queue_size = 64

    def __init__(
        self,
        path: Path | None,
        root: Path,
        port: int,
        confirm: Callable[[], None] | None = None,
        fingerprint: Callable[[], FingerprintResult] | None = None,
        core: Callable[[], Path] | None = None,
        assets_dir: Path | None = None,
        reasons: dict[Path, str] | None = None,
        token: str | None = None,
    ) -> None:
        # Isolate mutable server state from ThreadingHTTPServer inheritance.
        self._state = _ExplorerState(path, root, confirm, fingerprint, core, token, reasons)
        # A running server must serve the client that matches its query protocol.
        root_assets = assets_dir or _ASSETS
        self.assets: dict[str, tuple[bytes, str]] = {
            route: ((root_assets / file).read_bytes(), content)
            for route, (file, content) in _ROUTES.items()
        }
        page, mime = self.assets["/"]
        project = escape(root.name or str(root)).encode()
        self.assets["/"] = page.replace(b"{{project}}", project), mime
        super().__init__(("127.0.0.1", port), _Browse)

    @property
    def state(self) -> _ExplorerState:
        """The state that each request reads."""
        return self._state

    @property
    def snapshot(self) -> Path:
        """The snapshot that the server shows."""
        return self._state.snapshot

    def publish(self, snapshot: Path) -> None:
        """Serve the first snapshot."""
        self._state.snapshot = snapshot

    def answer_callers(self, callers: ReadCallers) -> None:
        """Answer caller queries from this code index."""
        self._state.callers = callers

    def start(
        self,
        lease: ExitStack,
        initialize: Callable[[ExitStack, SnapshotSession], None],
        report: Callable[[str], None],
    ) -> None:
        """Prepare the first snapshot while the server already answers."""
        self._state.start(lease, lambda attempt: initialize(attempt, self._state), report)

    def unavailable(self) -> bool:
        """True when no snapshot can be served."""
        return self._state.unavailable() is not None

    def set_rescan(
        self,
        publish: Callable[[], tuple[Path, Sequence[Run]]],
        runs: Sequence[Run],
        collect: Callable[[], tuple[Path, Sequence[Run]]] | None = None,
    ) -> None:
        """Set how a rescan publishes a snapshot and collects the code."""
        self._state.set_rescan(publish, runs, collect)


def open_server(
    path: Path | None,
    root: Path,
    port: int,
    confirm: Callable[[], None] | None = None,
    fingerprint: Callable[[], FingerprintResult] | None = None,
    core: Callable[[], Path] | None = None,
    assets_dir: Path | None = None,
    reasons: dict[Path, str] | None = None,
    token: str | None = None,
) -> StudioServer:
    """Create the local loopback HTTP server."""
    return StudioServer(path, root, port, confirm, fingerprint, core, assets_dir, reasons, token)


class _Browse(BaseHTTPRequestHandler):
    server: StudioServer

    def setup(self) -> None:
        self.request.settimeout(5)
        super().setup()

    def log_message(self, format: str, *args: object) -> None:
        """Keep source references and searches out of logs."""

    def _reply(
        self,
        code: int,
        body: bytes,
        content: str = "text/plain; charset=utf-8",
        *,
        csp: str = _CSP,
    ) -> None:
        self.send_response(code)
        self.send_header("Content-Type", content)
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        self.send_header("X-Content-Type-Options", "nosniff")
        self.send_header("Referrer-Policy", "no-referrer")
        self.send_header("X-Frame-Options", "DENY")
        self.send_header("Content-Security-Policy", csp)
        try:
            self.end_headers()
            self.wfile.write(body)
        except (BrokenPipeError, ConnectionResetError):
            # Navigation can cancel a read. A second error response cannot reach this client.
            self.close_connection = True

    def _local(self, *, write: bool = False) -> bool:
        host = f"127.0.0.1:{self.server.server_port}"
        origin = self.headers.get_all("Origin")
        allowed_origins = ([f"http://{host}"],) if write else (None, [f"http://{host}"])
        return (
            self.headers.get_all("Host") == [host]
            and origin in allowed_origins
            and self.headers.get("Sec-Fetch-Site") in {None, "none", "same-origin"}
        )

    def _json(self, status: int, value: object) -> None:
        self._reply(status, json.dumps(value).encode(), "application/json; charset=utf-8")

    def _contract_body(self, *fields: str) -> dict[str, object]:
        """Read one JSON object with exactly these fields."""
        lengths = self.headers.get_all("Content-Length") or []
        if self.headers.get_content_type() != "application/json" or len(lengths) != 1:
            raise ValueError("Send one JSON edit request.")
        size = int(lengths[0])
        if not 0 < size <= MAX_EDIT_BYTES + 4096:
            raise ValueError("The edit request is too large.")
        data = json.loads(self.rfile.read(size))
        if not isinstance(data, dict) or data.keys() != set(fields):
            raise ValueError(f"Expected {' and '.join(fields)}.")
        return data

    def _contract_edit(self) -> None:
        """Return the Contract Writer's answer for this edit and base revision."""
        try:
            data = self._contract_body("expected_revision", "edit")
            revision, edit = data["expected_revision"], data["edit"]
            if not isinstance(revision, str) or not isinstance(edit, dict):
                raise ValueError("Expected a revision text and an edit object.")
        except ValueError as error:
            self._json(400, {"error": str(error)})
            return
        self._json(200, edit_response(self.server.state, revision, edit))

    def _contract_draft(self) -> None:
        """Show the draft plan, or write the plan of the snapshot that the user confirmed."""
        try:
            confirmed = self._contract_body("confirm_snapshot")["confirm_snapshot"]
            if not isinstance(confirmed, str):
                raise ValueError("Expected a snapshot text.")
        except ValueError as error:
            self._json(400, {"error": str(error)})
            return
        self._json(200, draft_response(self.server.state, confirmed))

    def _contract_rescan(self, route: _Post) -> None:
        """Keep the old view until the new snapshot is ready."""
        state = self.server.state
        if not state.can_rescan():
            self._json(409, {"error": "This Studio cannot scan again."})
            return
        try:
            snapshot = run_rescan(state, collect_compiler_facts=route is _Post.COMPILER_FACTS)
        except CoreRefused as error:
            # The Core answered: the project or its contract is the cause, not this server.
            self._json(422, {"error": f"The scan was refused: {error}"})
        except (CoreError, OSError, ValueError, sqlite3.Error) as error:
            self._json(500, {"error": f"The scan failed: {error}"})
        else:
            if snapshot is None:
                self._json(409, {"error": "A scan is running."})
            else:
                self._json(200, {"snapshot": snapshot})

    def do_POST(self) -> None:
        try:
            route = _Post(self.path)
        except ValueError:
            self._reply(405, b"Method not allowed.")
            return
        if route is _Post.STOP:
            held = token_ok(self.server.state.token, self.headers.get(TOKEN_HEADER, ""))
            stopping = held and self._local(write=True)
            self._json(200 if stopping else 403, {"stopping": stopping})
            if stopping:
                Thread(target=self.server.shutdown, daemon=True).start()
        elif not self._local(write=True):
            self._json(403, {"error": "Open Studio from its local page."})
        elif route is _Post.RETRY:
            self.server.state.retry_failed()
            self._json(200, {})
        elif blocked := self.server.state.unavailable():
            self._json(503, blocked)
        elif route is _Post.EDIT:
            self._contract_edit()
        elif route is _Post.DRAFT:
            self._contract_draft()
        elif route in (_Post.RESCAN, _Post.COMPILER_FACTS):
            self._contract_rescan(route)
        elif route is _Post.CHAT:
            self._story_chat()

    def _story_chat(self) -> None:
        if self.headers.get_content_type() != "application/json":
            self._json(415, {"error": "Send a JSON chat request."})
            return
        try:
            lengths = self.headers.get_all("Content-Length") or []
            if len(lengths) != 1 or self.headers.get("Transfer-Encoding"):
                raise ValueError("A single content length is required.")
            size = int(lengths[0])
            if not 0 < size <= 32_768:
                raise ValueError("The chat request must fit in 32 KiB.")
            data = json.loads(self.rfile.read(size))
            if not isinstance(data, dict) or data.keys() - {"prompt", "element", "story"}:
                raise ValueError("Expected a prompt and optional element or story.")
            prompt, element, story = (data.get(k, "") for k in ("prompt", "element", "story"))
            if not all(isinstance(v, str) for v in (prompt, element, story)) or not prompt.strip():
                raise ValueError("Enter a flow to explain.")
            if not self.server.state.chat_lock.acquire(blocking=False):
                self._json(409, {"error": "A story is being prepared. Wait for it to finish."})
                return
            state = self.server.state
            try:
                if state.confirm:
                    state.confirm()
                result = create_story(
                    state.root,
                    state.snapshot,
                    prompt,
                    element,
                    story,
                    confirm=state.confirm,
                )
            finally:
                state.chat_lock.release()
        except CoreError:
            self._json(409, {"error": "The project changed. Open Studio again to scan it."})
        except ValueError as error:
            self._json(400, {"error": str(error)})
        except RuntimeError as error:
            self._json(503, {"error": str(error)})
        except (OSError, sqlite3.Error):
            self._json(409, {"error": "Studio could not read the snapshot or save the story."})
        else:
            self._json(201, result)

    def do_GET(self) -> None:
        if not self._local():
            self._reply(403, b"Open the Explorer from its local URL.")
            return
        try:
            url = urlsplit(self.path)
            if url.netloc or url.scheme or len(self.path) > 4096:
                raise ValueError("invalid request")
            operation = url.path.removeprefix("/api/").removeprefix("v1/")
            if asset := self.server.assets.get(url.path):
                self._reply(200, *asset)
            elif url.path == IDENTITY_PATH:
                self._json(200, identity(self.server.state.root))
            elif blocked := self.server.state.unavailable():
                state = self.server.state
                if url.path == "/api/v1/overview" and blocked["scan_state"] == ScanState.PENDING:
                    self._json(202, state.progress(state.root))
                else:
                    self._reply(503, blocked["message"].encode())
            elif url.path == "/api/v1/contract":
                self._json(
                    200,
                    contract_response(self.server.state, "revision_only" in parse_qs(url.query)),
                )
            elif url.path == "/api/v1/contract/revision":
                self._json(200, contract_response(self.server.state, True))
            elif url.path == "/api/v1/stories":
                self._stories(parse_qsl(url.query, keep_blank_values=True, strict_parsing=True))
            elif url.path in {"/api/v1/review", "/api/review"}:
                self._api("relationship_review", url.query)
            elif url.path.startswith("/api/") and operation in _OPERATIONS:
                self._api(operation, url.query)
            else:
                self._reply(404, b"Page not found.")
        except ValueError:
            self._reply(400, b"Invalid Explorer request.")
        except (OSError, CoreError):
            self._reply(409, b"The snapshot is unavailable. Restart the Explorer.")

    def _stories(self, args: list[tuple[str, str]]) -> None:
        state = self.server.state
        try:
            if not args:
                result: dict[str, object] = {"items": list_stories(state.root, state.snapshot)}
            elif len(args) == 1 and args[0][0] == "id":
                result = read_story(state.root, state.snapshot, args[0][1])
            else:
                raise ValueError("invalid story request")
        except ValueError as error:
            self._reply(400, f"Story: {error}.".encode())
        except (OSError, sqlite3.Error):
            self._reply(409, b"Studio could not read the story or its snapshot.")
        else:
            self._json(200, result)

    def _api(self, operation: str, query_string: str) -> None:
        pairs = parse_qsl(query_string, keep_blank_values=True, max_num_fields=12)
        arguments: dict[str, object] = dict(pairs)
        if len(arguments) != len(pairs):
            raise ValueError("repeated argument")
        try:
            result = query_response(self.server.state, operation, arguments)
        except (OSError, ValueError, sqlite3.Error) as error:
            if operation == "source":
                reason = str(error) if isinstance(error, ValueError) else "source cannot be read"
                self._reply(409, f"Snapshot source unavailable: {reason}.".encode())
            elif isinstance(error, ValueError):
                self._reply(400, f"Explorer {operation}: {error}.".encode())
            else:
                self._reply(
                    409, b"Studio could not read the snapshot. Restart Studio to scan again."
                )
            return
        if result is None:
            self._reply(404, b"There is no previous run.")
        else:
            self._json(200, result)


def edit_response(
    state: _ExplorerState, revision: str, edit: dict[str, object]
) -> dict[str, object]:
    """Serialize a Studio edit with the rescan and return the Writer response."""
    if state.core is None:
        result = could_not_run("this Studio has no Contract Writer")
    else:
        with state.write_lock:
            result = run_edit(state.root, state.core(), revision, edit)
    return result.as_json()


def draft_response(state: _ExplorerState, confirmed: str) -> dict[str, object]:
    """Serialize a draft with the rescan. The plan comes from the snapshot on the page."""
    if state.core is None:
        return could_not_run("this Studio has no Contract Writer").as_json()
    with state.write_lock:
        return draft_contract(state.root, state.core(), state.snapshot, confirmed)


def contract_response(state: _ExplorerState, revision_only: bool) -> dict[str, object]:
    """Return Studio's contract or the revision token and connection activity."""
    try:
        if state.core is None:
            raise CoreError("this Studio has no Contract Writer")
        tree = read_tree(state.root, state.core())
        if revision_only:
            # Draft conflicts use the Writer token. Verification excludes layout changes.
            tree = {
                "revision": tree["revision"],
                "architecture_revision": tree["architecture_revision"],
                "activity": activity(state.root),
            }
        return tree | {"authorized": False}
    except (CoreError, OSError) as error:
        return could_not_run(str(error)).as_json() | {"revision": None}


def query_response(
    state: _ExplorerState, operation: str, arguments: dict[str, object]
) -> dict[str, object] | None:
    """Select the requested run and attach its HTTP history fields to the shared page."""
    if operation == "callers":
        return callers_response(state.callers, state.confirm, state.snapshot, arguments)
    if operation == _COMPARISON:
        if arguments:
            raise ValueError("comparison takes no arguments")
        return state.comparison()
    if operation != "verification":
        generation = state.current()
        answer = query(
            generation.path,
            state.root,
            operation,
            arguments,
            fingerprint=state.fingerprint,
            map_pages=generation.maps,
            verification_cache=generation.cache,
        )
        return state.explain(generation.path, operation, answer)
    previous = arguments.pop("previous", None) is not None
    with ExitStack() as reader:
        selected = state.previous(reader) if previous else state.current()
        if selected is None:
            return None
        result = query(
            selected.path,
            state.root,
            operation,
            arguments,
            fingerprint=None if previous else state.fingerprint,
            verification_cache=selected.cache,
        )
    return state.explain(selected.path, operation, result) | state.history(selected)
