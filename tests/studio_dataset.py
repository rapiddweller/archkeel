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
from store_fixture import apply_frame_overrides, populate, publish_snapshot

from archkeel.exchange.native_scan import SCAN_PROTOCOL
from archkeel.exchange.store_schema import CURRENT_STORE_FORMAT
from archkeel.explorer.http import server as core_explorer_http
from archkeel.explorer.http.server import _ExplorerServer
from archkeel.explorer.publish.current_store import publish_rust_store
from archkeel.explorer.records.locations import location_reference
from archkeel.explorer.records.rows import record_key
from archkeel.explorer.snapshot.store import SnapshotIdentity
from archkeel.explorer.verification.finding import VerdictRows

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


def _new_studio_store(db: sqlite3.Connection, schema: str, root: Path, *, verified: bool) -> None:
    db.executescript(schema)
    kind = "verification" if verified else "discovery"
    db.execute(
        "INSERT INTO snapshot_meta (format_version,layer,artifact_kind,evidence_key,"
        "decision_key,root,built_at_head,config_path,system_mode,contract_digest,complete) "
        "VALUES (?,'base',?,'tree','contract',?,'rev','archkeel.toml',0,?,1)",
        (CURRENT_STORE_FORMAT, kind, str(root.resolve()), "digest" if verified else None),
    )
    db.execute(
        "INSERT INTO verification_summary"
        "(kind,mode,status,exit_code,rules_violated,unknown_rules,findings_count,gaps_count,"
        "count_fail,count_pass,count_conditional_pass,count_unknown,observed_only) "
        "VALUES ('current',?,?,?,0,0,0,0,0,0,0,0,?)",
        (kind, "PASS" if verified else "UNKNOWN", 0 if verified else 3, int(not verified)),
    )


def flat_snapshot(
    root: Path, native_schema: str, size: int, *, part: bool = True, verified: bool = True
) -> Path:
    """An isolated Studio snapshot for tests of navigation and selection."""
    path = root / "snapshot.sqlite"
    parent = "part:main" if part else "system"
    with sqlite3.connect(path) as db:
        _new_studio_store(db, native_schema, root, verified=verified)
        if part:
            db.execute(
                "INSERT INTO element(id,name,kind,parent,body) "
                "VALUES ('part:main','main','part','system',?)",
                ('{"title":"main","languages":[],"language_unknown":true}',),
            )
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,part,body) VALUES (?,?,'component',?,?,?)",
            [
                (
                    f"component:flat-{i}",
                    f"flat-{i}",
                    parent,
                    "main" if part else None,
                    json.dumps(
                        {
                            "is_planned": False,
                            "planned": [],
                            "languages": [],
                            "language_unknown": True,
                            "public": [f"flat-{i}:open"] if i % 3 == 0 else [],
                        }
                    ),
                )
                for i in range(size)
            ],
        )
    return path


def two_folder_snapshot(tmp_path: Path, native_schema: str) -> Path:
    """Seed the map's 205 observed modules, four imports and one call."""
    part = "service"
    path = tmp_path / "snapshot.sqlite"
    names = [f"service.m{i}" for i in range(204)] + ["entry"]
    paths = [f"{'api' if i < 8 else 'db'}/m{i}.py" for i in range(204)] + ["main.py"]
    module_ids = [record_key("module", name, part) for name in names]
    definition_ids = [record_key("definition", f"service-fn-{i}", part) for i in (6, 7)]
    imports = [
        (f'relation:import_site:["service","service-import-{i}"]', i, 9) for i in range(5, 9)
    ]
    call_id = 'relation:call:["service","service-call"]'
    with sqlite3.connect(path) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=False)
        db.execute("UPDATE verification_summary SET complete=1,truncated=0")
        db.execute(
            "INSERT INTO coverage_part(part,language,state_source_calls,files_indexed,"
            "files_with_symbols,files_with_calls,symbols_count,calls_count,imports_count) "
            "VALUES ('service','python','partial',205,2,1,2,1,4)"
        )
        db.executemany("INSERT INTO source_file(file_id,path) VALUES (?,?)", enumerate(paths, 1))
        db.executemany(
            "INSERT INTO location(loc_id,ref_id,file_id,line) VALUES (?,?,?,1)",
            [(i, location_reference(file, 1), i) for i, file in enumerate(paths, 1)],
        )
        db.executemany(
            "INSERT INTO element"
            "(id,name,kind,parent,part,language,path,source_loc_id,ownership,body) "
            "VALUES (?,?,'module','system','service','python',?,?,'unknown',?)",
            [
                (
                    key,
                    name,
                    file,
                    i + 1,
                    json.dumps(
                        {
                            "import_targets": {
                                "count": int(5 <= i <= 8),
                                "level": "unknown",
                                "lower_bound": True,
                            }
                        }
                    ),
                )
                for i, (key, name, file) in enumerate(zip(module_ids, names, paths, strict=True))
            ],
        )
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,part,language,fact_id,body) "
            "VALUES (?,?,'function',?,'service','python',?,?)",
            [
                (
                    key,
                    f"{names[i]}.run",
                    module_ids[i],
                    f"service-fn-{i}",
                    json.dumps({"module": names[i]}),
                )
                for i, key in zip((6, 7), definition_ids, strict=True)
            ],
        )
        db.executemany(
            "INSERT INTO relation"
            "(id,source,target,kind,part,resolution,fact_id,source_name,target_name,body) "
            "VALUES (?,?,?,'import_site','service','local',?,?,?,?)",
            [
                (
                    key,
                    module_ids[src],
                    module_ids[dst],
                    f"service-import-{src}",
                    names[src],
                    names[dst],
                    json.dumps(
                        {
                            "source_module": names[src],
                            "target_module": names[dst],
                            "evidence_class": "FACT",
                        }
                    ),
                )
                for key, src, dst in imports
            ],
        )
        db.execute(
            "INSERT INTO relation"
            "(id,source,target,kind,part,resolution,fact_id,source_name,target_name,body) "
            "VALUES (?,?,?,'call','service','resolved','service-call',"
            "'service.m6.run','service.m7.run',?)",
            (
                call_id,
                *definition_ids,
                json.dumps(
                    {
                        "source_module": "service.m6",
                        "target_definition_id": "service-fn-7",
                        "expression": "run()",
                        "targets": ["service.m7.run"],
                        "status": "resolved",
                        "candidates_truncated": False,
                        "candidates": ["service.m7.run"],
                    }
                ),
            ),
        )
        roots = [(call_id, 6, 7, "call", "resolved", "service.m7.run")] + [
            (key, src, dst, "import_site", "local", names[dst]) for key, src, dst in imports
        ]
        db.executemany(
            "INSERT INTO system_map_edge"
            "(seq,source,target,kind,resolution,count,aggregate,relation_id,aggregate_id,origin,"
            "target_name) "
            "VALUES (?,?,?,?,?,1,1,?,?,'observed_static',?)",
            [
                (
                    seq,
                    module_ids[src],
                    module_ids[dst],
                    kind,
                    resolution,
                    key,
                    json.dumps(
                        [
                            "system",
                            "components",
                            "",
                            module_ids[src],
                            module_ids[dst],
                            kind,
                            resolution,
                            False,
                        ],
                        separators=(",", ":"),
                    ),
                    target_name,
                )
                for seq, (key, src, dst, kind, resolution, target_name) in enumerate(roots)
            ],
        )
    return path
