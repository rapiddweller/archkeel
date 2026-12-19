# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Publish synthetic Studio datasets and serve them, so one Studio code path meets any shape."""

import json
import sqlite3
import time
from collections.abc import Callable, Iterator
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
from pathlib import Path
from typing import Any

from explorer_support import Browser, browser

from archkeel.exchange.native_scan import SCAN_PROTOCOL
from archkeel.explorer.http import server as core_explorer_http
from archkeel.explorer.http.server import _ExplorerServer
from archkeel.explorer.publish.current_store import publish_rust_store
from archkeel.explorer.snapshot.store import SnapshotIdentity
from archkeel.explorer.verification.finding import VerdictRows
from store_fixture import apply_frame_overrides, populate, publish_snapshot

Row = dict[str, Any]
VERDICT_OPERATIONS = ("verdict", "verify", "findings", "unknowns", "windows", "rules")
READY = "document.querySelector('#architecture-notice')?.dataset.scopeState === 'complete'"


def topology(
    layers: list[str],
    per_layer: int,
    *,
    part: bool = True,
    requires: bool = True,
    planned: bool = False,
) -> Row:
    """Components in layers; each one requires the first component of the layer below."""
    names = [f"{layer.lower()}-{n}" for layer in (layers or ["flat"]) for n in range(per_layer)]
    rows = [
        {
            "id": name,
            "name": name,
            "part": "main" if part else None,
            "parent": None,
            "layer": layers[index // per_layer] if layers else None,
            "is_planned": planned,
            "planned": [f"{name}:serve"] if planned else [],
            "public": [f"{name}:open"] if index % 3 == 0 else [],
        }
        for index, name in enumerate(names)
    ]
    edges = [
        {"source": names[index], "target": names[index - per_layer], "through": []}
        for index in range(per_layer, len(names))
        if requires and layers
    ]
    return {
        "version": 1,
        "system_parts": [{"id": "main", "title": "main"}] if part else [],
        "layers": [{"part": "main", "layers": layers}] if layers and part else [],
        "components": rows,
        "requires": edges,
        "interfaces": [],
        "modules": [],
        "edges": [],
    }


def publish(folder: Path, data: Row, name: str = "snapshot", *, verified: bool = True) -> Path:
    """A snapshot with a stored verdict is a Verification; without one it is a Discovery."""
    path = folder / f"{name}.sqlite"
    verdict = VerdictRows("PASS", 0, 0, 0, "digest", {}, (), (), {}) if verified else None

    def build(db: sqlite3.Connection) -> None:
        populate(db, data, folder, verdict)
        apply_frame_overrides(db, {"topology": data})

    publish_snapshot(
        path,
        SnapshotIdentity("rev", "contract", "tree"),
        build,
        "UNKNOWN",
        discovery=not verified,
    )
    return path


def as_target(revision: str) -> Callable[..., Row]:
    """A Target reply: no coverage, no measured counts, verdict operations refuse."""
    real = core_explorer_http.query

    def reply(path: Path, root: Path, operation: str, args: Row, **options: Any) -> Row:
        if operation in VERDICT_OPERATIONS:
            return {"snapshot": "s", "status": "not_available", "reason": "no verification"}
        result = real(path, root, operation, args, **options)
        if operation in {"overview", "map"}:
            # Only the overview carries the artifact; the map schema closes the reply (AD-3419).
            if operation == "overview":
                result["artifact"] = {"kind": "target", "contract_revision": revision}
            result["coverage"] = None
            for key in ("items", "groups", "stubs"):
                for item in result.get(key, []):
                    item.update(module_count=None, recorded_calls=None, unresolved_calls=None)
        return result

    return reply


def as_artifact(kind: str | None) -> Callable[..., Row]:
    real = core_explorer_http.query

    def reply(path: Path, root: Path, operation: str, args: Row, **options: Any) -> Row:
        result = real(path, root, operation, args, **options)
        if operation == "overview":
            result.pop("artifact", None)
            if kind:
                result["artifact"] = {"kind": kind}
        return result

    return reply


@contextmanager
def studio(
    folder: Path, snapshot: Path, width: int = 1440, height: int = 900
) -> Iterator[tuple[Browser, str]]:
    """A running Studio server and a Chrome at the given size."""
    with _ExplorerServer(snapshot, folder, 0) as server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        try:
            with browser(folder / "profile", width=width, height=height) as page:
                yield page, f"http://127.0.0.1:{server.server_port}/"
        finally:
            server.shutdown()
            running.result(timeout=5)


def open_studio(page: Browser, url: str) -> None:
    page.send("Page.navigate", url=url)
    page.wait(READY, 60)


def open_story(page: Browser) -> None:
    page.evaluate("document.querySelector('#studio-more summary').click()")
    page.wait("document.getElementById('story')?.checkVisibility()")
    page.evaluate("document.getElementById('story').click()")


def show_measured_fixture(page: Browser) -> None:
    """Exercise the retained measured renderer with published declaration records."""
    page.send(
        "Page.addScriptToEvaluateOnNewDocument",
        source="""{
          const fetchArtifact = window.fetch;
          window.fetch = async (...args) => {
            const response = await fetchArtifact(...args);
            const url = new URL(args[0], location.href);
            if (url.pathname !== '/api/v1/overview' || url.searchParams.has('parent')) {
              return response;
            }
            const data = await response.json();
            return Response.json({...data, artifact: {kind: 'verification'}});
          };
        }""",
    )


def open_scope(page: Browser, element: str, title: str) -> None:
    node = (
        "[...document.querySelectorAll('.react-flow__node')]"
        f".find(node => node.dataset.id === {json.dumps(element)})"
    )
    page.wait(node + " !== undefined")
    page.evaluate(node + ".dispatchEvent(new MouseEvent('dblclick', {bubbles: true}))")
    page.wait(
        "document.querySelector('#scope-breadcrumbs [aria-current]')?.textContent"
        f" === {json.dumps(title)} && {READY}",
        60,
    )


RECORD_MAP_REPLIES = """(() => {
    const fetchPage = window.fetch;
    window.mapReplies = [];
    window.fetch = async (input, ...options) => {
        const url = new URL(input, location.href);
        const reply = await fetchPage(input, ...options);
        if (url.pathname === '/api/v1/map') {
            reply.clone().json().then(body => window.mapReplies.push({
                asked: url.searchParams.get('parent'),
                parent: body.parent,
                inside: [...body.items, ...body.groups].map(item => item.id),
                stubs: body.stubs.map(item => item.id),
            }));
        }
        return reply;
    };
})()"""


def record_map_replies(page: Browser) -> None:
    """Record what each map request asked for and what its reply holds. Call before opening."""
    page.send("Page.addScriptToEvaluateOnNewDocument", source=RECORD_MAP_REPLIES)


def assert_scope_shows_reply_for(page: Browser, element: str) -> None:
    """The last map reply is the one for `element`; the board draws only cards of that reply.

    The board gets a short time to draw, then the check fails with what was asked, held and drawn.
    """
    for _ in range(40):
        last = page.evaluate("window.mapReplies.at(-1)")
        drawn = page.evaluate(
            "[...document.querySelectorAll('.react-flow__node')].map(node => node.dataset.id)"
        )
        held = {*last["inside"], *last["stubs"]}
        if (
            last["asked"] == element
            and last["parent"] == element
            and set(drawn) <= held
            and (drawn or not last["inside"])
        ):
            return
        time.sleep(0.1)
    raise AssertionError(f"scope {element}: last reply {last}, drawn {sorted(drawn)}")


def marker_6_documents() -> dict[str, Row]:
    """A marker-6 tree: the root requires `api`, which has one operation. The core holds both."""
    api = {
        "schema": "archkeel-contract-6",
        "id": "api",
        "responsibilities": ["Serve one call."],
        "provides": [
            {
                "id": "calls",
                "operations": [
                    {
                        "name": "fetch",
                        "binding": "pkg.api:fetch",
                        "async": True,
                        "signature": {
                            "parameters": [
                                {"name": "cursor", "type": {"optional": "text"}},
                                {"name": "level", "type": "Level"},
                                {"name": "limit", "type": "integer", "omittable": True},
                            ],
                            "returns": "bool",
                        },
                        "errors": ["Failure"],
                    }
                ],
            }
        ],
        "types": [
            {"kind": "record", "name": "Failure", "fields": [{"name": "message", "type": "text"}]},
            {
                "kind": "enumeration",
                "name": "Level",
                "values": ["Low", {"name": "High", "fields": [{"name": "by", "type": "integer"}]}],
            },
        ],
    }
    root = {
        "schema": "archkeel-contract-6",
        "id": "app",
        "responsibilities": ["Use the api."],
        "requires": [
            {
                "component": "api",
                "rationale": "Fetch.",
                "through": ["calls.fetch"],
                "obligation": "required",
            }
        ],
    }
    return {".archkeel.json": root, "api/.archkeel.json": api}


def publish_target_tree(folder: Path, documents: dict[str, Row], core_binary: Path) -> Path:
    """Write the documents, let the real core read them, and publish the Rust Target snapshot."""
    for name, body in documents.items():
        path = folder / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps(body), encoding="utf-8")
    cache = folder.resolve().parent / f".target-cache-{folder.name}"
    request: dict[str, object] = {
        "protocol": SCAN_PROTOCOL,
        "mode": "contract_v2",
        "root": str(folder.resolve()),
        "config": "archkeel.toml",
    }
    base_path, _, _ = publish_rust_store(folder.resolve(), core_binary, request, cache=cache)
    return base_path


def two_folder_snapshot(tmp_path: Path) -> Path:
    part = "service"
    return publish(
        tmp_path,
        {
            "version": 1,
            "observed_only": True,
            "complete": True,
            "truncated": False,
            "coverage": [{"part": part, "states": {"source_calls": "partial"}}],
            "components": [],
            "modules": [],
            "edges": [],
            "explorer": [
                {
                    "part": part,
                    "language": "python",
                    "files": [
                        {"module": f"{part}.m{i}", "path": f"{'api' if i < 8 else 'db'}/m{i}.py"}
                        for i in range(204)
                    ]
                    + [{"module": "entry", "path": "main.py"}],
                    "imports": [
                        {
                            "id": f"{part}-import-{i}",
                            "source_module": f"{part}.m{i}",
                            "target_module": f"{part}.m9",
                            "resolution": "local",
                            "evidence_class": "FACT",
                            "evidence_ids": [],
                        }
                        for i in range(5, 9)
                    ],
                    "symbols": [
                        {
                            "id": f"{part}-fn-{i}",
                            "kind": "function",
                            "module": f"{part}.m{i}",
                            "qualified_name": f"{part}.m{i}.run",
                            "evidence_ids": [],
                        }
                        for i in (6, 7)
                    ],
                    "calls": [
                        {
                            "id": f"{part}-call",
                            "source_definition_id": f"{part}-fn-6",
                            "source_module": f"{part}.m6",
                            "target_definition_id": f"{part}-fn-7",
                            "expression": "run()",
                            "targets": [f"{part}.m7.run"],
                            "status": "resolved",
                            "candidates_truncated": False,
                            "evidence_ids": [],
                        }
                    ],
                }
            ],
        },
        verified=False,
    )
