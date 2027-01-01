# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Outgoing calls reuse Base + Code evidence without promoting candidates to resolved."""

from __future__ import annotations

import json
import sqlite3
import subprocess
import time
from pathlib import Path
from urllib.parse import urlencode

import pytest
from explorer_support import browser
from test_studio_callers import PROJECTS, _element, release_build
from test_verdict_after_draft import _api, _project, _studio

from archkeel.explorer.code.callers import read_callers
from archkeel.explorer.http.callers import callers_response
from archkeel.explorer.snapshot.store import CURRENT_STORE_FORMAT, open_code_store

__all__ = ["release_build"]

TS_SHOP = {
    "package.json": '{"name": "shop"}\n',
    "tsconfig.json": '{"compilerOptions": {"module": "esnext"}, "include": ["src"]}\n',
    "src/cart.ts": (
        "class Base { run() {} }\n"
        "class Child extends Base { override run() {} }\n"
        "export function invoke(x: Base) { x.run(); }\n"
    ),
    "src/price.ts": "export function total(n: number) { return n; }\n",
}

TS_CONTRACT = {
    ".archkeel.json": json.dumps(
        {
            "schema": "archkeel-contract-6",
            "id": "shop",
            "responsibilities": ["Hold the shop modules."],
            "scan": {
                "language": "typescript",
                "roots": ["src"],
                "namespace": "shop",
                "tsconfig": "tsconfig.json",
            },
        },
        indent=2,
    )
    + "\n"
}

TS_TWO_ON_ONE_LINE = TS_SHOP | {
    "src/cart.ts": (
        'import { total } from "./price.js";\n'
        "class Base { run() {} }\n"
        "class Child extends Base { override run() {} }\n"
        "export function invoke(x: Base) { x.run(); }\n"
        "export function both(x: Base) { x.run(); total(1); }\n"
    ),
}


def _outgoing(port: int, element: str, **more: str) -> dict:
    query = "/api/v1/callers?" + urlencode({"element": element, "direction": "out", **more})
    end = time.monotonic() + 60
    while True:
        status, answer = _api(port, "GET", query)
        assert status == 200, answer
        if answer["index_state"] != "building":
            return answer
        assert "items" not in answer and time.monotonic() < end, answer
        time.sleep(0.05)


def _select_and_open_outgoing(
    port: int,
    profile: Path,
    query: str,
    *,
    check_callmap: bool = False,
) -> tuple[str, list[dict]]:
    with browser(profile) as page:
        page.send("Page.navigate", url=f"http://127.0.0.1:{port}/")
        page.wait("document.getElementById('search') !== null", 30)
        page.evaluate(
            f"(() => {{ document.getElementById('search').value = {query!r};"
            " document.getElementById('search-form').requestSubmit(); })()"
        )
        row = "document.querySelector('.studio-search-results li button')"
        page.wait(f"{row} !== null", 20)
        page.evaluate(f"{row}.click()")
        section = "document.querySelector('.inspector-outgoing-calls')"
        page.wait(f"{section} !== null", 20)
        page.evaluate(f"{section}.querySelector('summary').click()")
        page.wait(
            f"({section}.innerText.includes('Resolved:') ||"
            f" {section}.innerText.includes('Unknown:') ||"
            f" {section}.innerText.includes('No outgoing call'))",
            60,
        )
        text = str(page.evaluate(f"{section}.innerText"))
        rows = page.evaluate(
            f"[...{section}.querySelectorAll('.inspector-relation')].map(el => ("
            "{id: el.dataset.relationId, proof: el.dataset.proof, text: el.innerText}))"
        )
        if check_callmap:
            page.evaluate(
                "(() => {"
                "  window.__akOutUrls = [];"
                "  const orig = window.fetch;"
                "  window.fetch = (u, o) => {"
                "    const s = String(u);"
                "    if (s.includes('/api/v1/callers') || s.includes('/api/v1/relations'))"
                "      window.__akOutUrls.push(s);"
                "    return orig(u, o);"
                "  };"
                "})()"
            )
            page.evaluate("document.querySelector('#selection-details .open-call-map').click()")
            panel = "document.querySelector('dialog.call-map[open]')"
            page.wait(
                f"{panel}?.innerText.includes('{len(rows)} of {len(rows)} indexed')"
                f" && {panel}.querySelectorAll('.call-out button').length === {len(rows)}",
                30,
            )
            urls = page.evaluate("window.__akOutUrls")
            assert any("direction=out" in u and "limit=250" in u for u in urls), urls
            assert not any("/api/v1/relations" in u and "direction=out" in u for u in urls), urls
            map_text = str(page.evaluate(f"{panel}.innerText"))
            out_cards = page.evaluate(
                f"[...{panel}.querySelectorAll('.call-out button')].map(el => ("
                "{id: el.dataset.outRelationId, proof: el.dataset.proof,"
                " title: el.getAttribute('title'), text: el.innerText}))"
            )
            assert {c["id"] for c in out_cards} == {r["id"] for r in rows}, (out_cards, rows)
            assert {c["proof"] for c in out_cards} == {r["proof"] for r in rows}, (out_cards, rows)
            page.wait(f"{panel}.querySelectorAll('.react-flow__edge').length >= {len(rows)}", 10)
            edge_ids = page.evaluate(
                f"[...{panel}.querySelectorAll('.react-flow__edge')].map(el => el.dataset.id)"
            )
            for card in out_cards:
                assert f"out-{card['id']}" in edge_ids, edge_ids
            page.evaluate(f"{panel}.querySelector('.call-out button').click()")
            page.wait(f"{panel}.querySelector('.call-detail') !== null", 10)
            detail_proof = str(
                page.evaluate(f"{panel}.querySelector('.call-detail').dataset.proof")
            )
            detail_text = str(page.evaluate(f"{panel}.querySelector('.call-detail').innerText"))
            assert detail_proof == out_cards[0]["proof"]
            assert map_text
            # Attach map details so callers can assert exact labels and counts.
            rows[0]["callmap_text"] = map_text
            rows[0]["callmap_counts"] = str(
                page.evaluate(
                    f"{panel}.querySelector('[aria-label=\"Outgoing call evidence counts\"]')"
                    "?.innerText ?? ''"
                )
            )
            rows[0]["callmap_detail"] = detail_text
            rows[0]["callmap_cards"] = out_cards
        return text, rows


def _create_base_and_code_db(tmp_path: Path) -> tuple[Path, Path]:
    base = tmp_path / "base.sqlite3"
    code = tmp_path / "code.sqlite3"
    head = "a" * 40
    key = "b" * 64
    with sqlite3.connect(base) as db:
        db.execute(f"PRAGMA user_version = {CURRENT_STORE_FORMAT}")
        db.executescript(f"""
            CREATE TABLE snapshot_meta(format_version INTEGER, layer TEXT, complete INTEGER,
                artifact_kind TEXT, config_path TEXT, system_mode INTEGER,
                built_at_head TEXT, decision_key TEXT, evidence_key TEXT, code_key TEXT);
            INSERT INTO snapshot_meta VALUES ({CURRENT_STORE_FORMAT}, 'base', 1,
                'discovery', '.archkeel.json', 0, '{head}', '{key}', '{key}', NULL);
            CREATE TABLE element(id TEXT, name TEXT, kind TEXT, part TEXT, fact_id TEXT,
                parent TEXT, language TEXT, path TEXT, source_loc_id INTEGER,
                body_end_line INTEGER, is_test INTEGER, body TEXT);
            CREATE TABLE location(loc_id INTEGER, ref_id TEXT, file_id INTEGER,
                line INTEGER, end_line INTEGER, col INTEGER);
            CREATE TABLE source_file(file_id INTEGER, path TEXT, digest TEXT);
            CREATE TABLE relation(id TEXT, source TEXT, target TEXT, kind TEXT, part TEXT,
                resolution TEXT, fact_id TEXT, edge_id TEXT, loc_id INTEGER, count INTEGER,
                evidence_count INTEGER, source_name TEXT, target_name TEXT, body TEXT);
            CREATE TABLE relation_evidence(relation_id TEXT, seq INTEGER, role TEXT,
                part TEXT, loc_id INTEGER, evidence_id TEXT);
        """)
    with sqlite3.connect(code) as db:
        db.execute(f"PRAGMA user_version = {CURRENT_STORE_FORMAT}")
        db.executescript(f"""
            CREATE TABLE snapshot_meta(format_version INTEGER, layer TEXT, complete INTEGER,
                evidence_key TEXT, code_key TEXT);
            INSERT INTO snapshot_meta VALUES ({CURRENT_STORE_FORMAT}, 'code', 1, '{key}', '{key}');
            CREATE TABLE code_element(id TEXT, name TEXT, kind TEXT, part TEXT, fact_id TEXT,
                parent TEXT, language TEXT, path TEXT, source_loc_id INTEGER,
                body_end_line INTEGER, is_test INTEGER, body TEXT);
            CREATE TABLE location(loc_id INTEGER, ref_id TEXT, file_id INTEGER,
                line INTEGER, end_line INTEGER, col INTEGER);
            CREATE TABLE source_file(file_id INTEGER, path TEXT, digest TEXT);
            CREATE TABLE code_relation(id TEXT, source TEXT, target TEXT, kind TEXT, part TEXT,
                resolution TEXT, fact_id TEXT, edge_id TEXT, loc_id INTEGER, count INTEGER,
                evidence_count INTEGER, source_name TEXT, target_name TEXT, body TEXT);
            CREATE TABLE code_relation_evidence(relation_id TEXT, seq INTEGER, role TEXT,
                part TEXT, loc_id INTEGER, evidence_id TEXT);
            CREATE TABLE code_superseded_relation(id TEXT);
        """)
    return base, code


def _empty_summary() -> tuple[dict[str, object], frozenset[str]]:
    return (
        {
            "call_coverage_limitations": [{"part": "web", "reason": "partial call coverage"}],
            "call_coverage_limitations_total": 1,
        },
        frozenset({"partial_or_unknown_call_coverage"}),
    )


@pytest.mark.parametrize(
    "files",
    [
        pytest.param(TS_SHOP, id="without_contract"),
        pytest.param(TS_SHOP | TS_CONTRACT, id="explicit_ts_scan_config"),
    ],
)
@pytest.mark.usefixtures("release_core", "studio_assets")
def test_ts_signature_candidate_shown_in_outgoing_view(
    tmp_path: Path, files: dict[str, str]
) -> None:
    root = _project(tmp_path / "shop", files)
    with _studio(root, tmp_path / "cache") as port:
        invoke_id = _element(port, "invoke")
        status, base_rels = _api(
            port,
            "GET",
            "/api/v1/relations?"
            + urlencode({"element": invoke_id, "kind": "call", "direction": "out", "limit": 50}),
        )
        assert status == 200 and base_rels["items"] == [], base_rels

        answer = _outgoing(port, invoke_id)
        assert answer["index_state"] == "complete"
        assert answer["direction"] == "out"
        assert answer["reason"] is None
        assert answer["page_change"] is None
        assert answer["total"] == 1
        assert answer["counts"] == {
            "direct": 0,
            "partial": 0,
            "snapshot": 0,
            "index": 0,
            "candidate": 1,
            "unknown": 0,
        }
        [site] = answer["items"]
        assert site["caller"] == invoke_id
        assert site["callee_name"] == "shop.src.cart_x2e_ts.Base.run"
        assert site["path"] == "src/cart.ts" and site["line"] == 3
        assert site["resolution"] == "source_candidate"
        assert site["binding_kind"] == "compiler_signature"
        assert site["expression"] == "x.run"
        assert site["on_page"] is True
        assert site["text"] and "x.run()" in site["text"]
        assert "partial_or_unknown_call_coverage" in answer["gaps"]

        text, rows = _select_and_open_outgoing(
            port, tmp_path / "profile", "shop.src.cart_x2e_ts.invoke", check_callmap=True
        )
        assert "1 call site · 1 candidate" in text, text
        assert "Resolved: 0" in text, text
        assert "Candidate (possible targets): 1" in text, text
        assert "Scan call coverage is not published." in text, text
        assert "partial or unknown call coverage" in text, text
        assert len(rows) == 1
        assert rows[0]["proof"] == "candidate"
        assert "Base.run" in rows[0]["text"]
        assert "Candidate (possible target)" in rows[0]["text"]
        assert "src/cart.ts:3" in rows[0]["text"]
        assert "x.run()" in rows[0]["text"]
        # CallMap outgoing column, diagram, counts, and details match OutgoingCalls list.
        assert "1 of 1 indexed" in rows[0]["callmap_text"], rows[0]["callmap_text"]
        assert rows[0]["callmap_counts"] == "1 Candidate", rows[0]["callmap_counts"]
        assert "1 Resolved" not in rows[0]["callmap_text"], rows[0]["callmap_text"]
        assert "Base.run" in (rows[0]["callmap_cards"][0]["title"] or ""), rows[0]["callmap_cards"]
        assert "Candidate" in rows[0]["callmap_cards"][0]["text"], rows[0]["callmap_cards"]
        assert "Base.run" in rows[0]["callmap_detail"], rows[0]["callmap_detail"]
        assert "Candidate" in rows[0]["callmap_detail"], rows[0]["callmap_detail"]
        assert "(possible target)" in rows[0]["callmap_detail"], rows[0]["callmap_detail"]
        assert "src/cart.ts:3" in rows[0]["callmap_detail"], rows[0]["callmap_detail"]
        assert "x.run()" in rows[0]["callmap_detail"], rows[0]["callmap_detail"]


@pytest.mark.usefixtures("release_core", "studio_assets")
def test_direct_call_stays_resolved_and_same_line_sites_stay_separate(tmp_path: Path) -> None:
    py_root = _project(tmp_path / "py", PROJECTS["python"])
    with _studio(py_root, tmp_path / "py-cache") as port:
        pay_id = _element(port, "pay")
        answer = _outgoing(port, pay_id)
        assert answer["total"] == 1
        assert answer["counts"]["direct"] == 1 and answer["counts"]["candidate"] == 0
        [site] = answer["items"]
        assert site["resolution"] == "resolved" and site["callee_name"] == "shop.price.total"
        text, rows = _select_and_open_outgoing(
            port, tmp_path / "py-profile", "shop.cart.pay", check_callmap=True
        )
        assert "Resolved: 1" in text and "Candidate" not in text, text
        assert len(rows) == 1 and rows[0]["proof"] == "direct"
        assert rows[0]["callmap_counts"] == "1 Resolved", rows[0]["callmap_counts"]
        assert "Candidate" not in rows[0]["callmap_detail"], rows[0]["callmap_detail"]

    ts_root = _project(tmp_path / "ts", TS_TWO_ON_ONE_LINE)
    with _studio(ts_root, tmp_path / "ts-cache") as port:
        both_id = _element(port, "both")
        answer = _outgoing(port, both_id)
        assert answer["total"] == 2
        assert answer["counts"]["candidate"] == 2 and answer["counts"]["direct"] == 0
        assert [(s["path"], s["line"]) for s in answer["items"]] == [
            ("src/cart.ts", 5),
            ("src/cart.ts", 5),
        ]
        assert {s["callee_name"] for s in answer["items"]} == {
            "shop.src.cart_x2e_ts.Base.run",
            "shop.src.price_x2e_ts.total",
        }
        assert len({s["relation"] for s in answer["items"]}) == 2
        text, rows = _select_and_open_outgoing(
            port, tmp_path / "ts-profile", "shop.src.cart_x2e_ts.both"
        )
        assert "2 call sites · 2 candidate" in text, text
        assert len(rows) == 2 and {r["proof"] for r in rows} == {"candidate"}


@pytest.mark.usefixtures("release_core", "studio_assets")
def test_outgoing_view_marks_stale_snapshot_after_source_edit(tmp_path: Path) -> None:
    root = _project(tmp_path / "shop", TS_SHOP)
    with _studio(root, tmp_path / "cache") as port:
        invoke_id = _element(port, "invoke")
        before = _outgoing(port, invoke_id)
        assert before["total"] == 1 and before["page_change"] is None

        cart = root / "src/cart.ts"
        cart.write_text(
            'import { total } from "./price.js";\n'
            "class Base { run() {} }\n"
            "class Child extends Base { override run() {} }\n"
            "export function invoke(x: Base) { x.run(); total(1); }\n"
        )
        after = _outgoing(port, invoke_id)
        assert after["index_state"] == "complete"
        assert after["page_change"] is not None, after
        text, _ = _select_and_open_outgoing(
            port, tmp_path / "profile", "shop.src.cart_x2e_ts.invoke"
        )
        assert ("newer than the page" in text) or ("changed or was deleted" in text), text


def test_outgoing_part_dedup_conflict_location_and_declarations(tmp_path: Path) -> None:
    base, code = _create_base_and_code_db(tmp_path)
    with sqlite3.connect(base) as db:
        db.executescript("""
            INSERT INTO source_file VALUES (1, 'web/a.ts', 'd1');
            INSERT INTO location VALUES (1, 'ref1', 1, 10, 10, 2);
            INSERT INTO element VALUES
                ('fn:web', 'web.invoke', 'function', 'web', 'F1',
                 'm', 'ts', 'web/a.ts', 1, 12, 0, '{}'),
                ('fn:target', 'web.Base.run', 'method', 'web', 'T1',
                 'm', 'ts', 'web/a.ts', 1, 5, 0, '{}'),
                ('fn:other_decl', 'web.decl', 'function', 'web', 'D1',
                 'm', 'ts', 'web/a.ts', 1, 5, 0, '{}');
            INSERT INTO relation VALUES
                ('rel:superseded', 'fn:web', 'fn:target', 'call', 'web', 'unresolved',
                 'S1', NULL, NULL, 1, 0, 'web.invoke', NULL, '{}'),
                ('rel:same', 'fn:web', 'fn:target', 'call', 'web', 'resolved',
                 'S2', NULL, NULL, 1, 1, 'web.invoke', 'web.Base.run',
                 '{"expression":"direct()"}'),
                ('rel:other_part', 'fn:web', 'fn:target', 'call', 'api', 'resolved',
                 'S3', NULL, NULL, 1, 0, 'web.invoke', 'api.run', '{}'),
                ('rel:open_snap', 'fn:web', NULL, 'call', 'web', 'unresolved',
                 'S4', NULL, NULL, 1, 0, 'web.invoke', NULL, '{"expression":"h()"}'),
                ('rel:open_amb', 'fn:web', NULL, 'call', 'web', 'unresolved',
                 'S5', NULL, NULL, 1, 0, 'web.invoke', NULL, '{"expression":"amb()"}'),
                ('hint:snap', 'fn:web', NULL, 'source_call', 'web', 'declared',
                 NULL, NULL, NULL, 1, 0, NULL, NULL,
                 '{"call_id":"S4","declaration_id":"D1","trust":"linked"}'),
                ('hint:amb1', 'fn:web', NULL, 'source_call', 'web', 'declared',
                 NULL, NULL, NULL, 1, 0, NULL, NULL,
                 '{"call_id":"S5","declaration_id":"D1","trust":"linked"}'),
                ('hint:amb2', 'fn:web', NULL, 'source_call', 'web', 'declared',
                 NULL, NULL, NULL, 1, 0, NULL, NULL,
                 '{"call_id":"S5","declaration_id":"D1","trust":"linked"}');
            INSERT INTO relation_evidence VALUES ('rel:same', 0, NULL, 'web', 1, 'E1');
        """)
    with sqlite3.connect(code) as db:
        db.executescript("""
            INSERT INTO code_superseded_relation VALUES ('rel:superseded');
            INSERT INTO code_relation VALUES
                ('rel:superseded', 'fn:web', 'fn:target', 'call', 'web', 'source_candidate',
                 'S1', NULL, NULL, 1, 0, 'web.invoke', 'web.Base.run',
                 '{"expression":"x.run"}'),
                ('rel:same', 'fn:web', 'fn:target', 'call', 'web', 'resolved',
                 'S2', NULL, NULL, 1, 1, 'web.invoke', 'web.Base.run',
                 '{"expression":"direct()"}');
        """)
    with open_code_store(base, code) as db:
        answer = read_callers(
            db,
            "fn:web",
            "idx1",
            base,
            "",
            _empty_summary(),
            lambda refs: {r: "direct()" for r in refs},
            same_page=True,
            direction="out",
        )
    assert answer["total"] == 4
    by_id = {item["relation"]: item for item in answer["items"]}
    assert set(by_id) == {"rel:superseded", "rel:same", "rel:open_snap", "rel:open_amb"}
    assert by_id["rel:superseded"]["resolution"] == "source_candidate"
    assert by_id["rel:superseded"]["path"] is None and by_id["rel:superseded"]["line"] is None
    assert by_id["rel:same"]["text"] == "direct()"
    assert by_id["rel:open_snap"]["declaration_id"] == "fn:other_decl"
    assert by_id["rel:open_snap"]["declaration_origin"] == "snapshot"
    assert "declaration_id" not in by_id["rel:open_amb"]
    assert answer["counts"] == {
        "direct": 1,
        "partial": 0,
        "snapshot": 1,
        "index": 0,
        "candidate": 1,
        "unknown": 1,
    }
    assert answer["limitations_total"] == 1

    with sqlite3.connect(code) as db:
        db.execute("DELETE FROM code_relation WHERE id='rel:same'")
        db.execute(
            "INSERT INTO code_relation VALUES "
            "('rel:same','fn:web','fn:other_decl','call','web','resolved','S2',NULL,NULL,1,1,"
            "'web.invoke','web.decl','{}')"
        )
    with open_code_store(base, code) as db, pytest.raises(ValueError, match="duplicate"):
        read_callers(
            db,
            "fn:web",
            "idx1",
            base,
            "",
            _empty_summary(),
            lambda _: {},
            same_page=True,
            direction="out",
        )


def test_http_direction_validation_and_unavailable_state(tmp_path: Path) -> None:
    assert callers_response(
        None, None, tmp_path / "snap.sqlite3", {"element": "x", "direction": "out"}
    ) == {
        "index_state": "unavailable",
        "snapshot": "snap",
        "page_change": None,
    }
    with pytest.raises(ValueError, match="invalid direction"):
        callers_response(
            None, None, tmp_path / "snap.sqlite3", {"element": "x", "direction": "both"}
        )
    with pytest.raises(ValueError, match="no code index"):
        callers_response(None, None, tmp_path / "snap.sqlite3", {"element": "x"})


def test_outgoing_client_decoder_and_evidence_states() -> None:
    root = Path(__file__).resolve().parents[1]
    script = r"""
import assert from "node:assert/strict";
import { pathToFileURL } from "node:url";
const apiPath = "src/archkeel/cli/assets/api/studio-api-callers.js";
const evPath = "src/archkeel/cli/assets/inspector/call-evidence.js";
const { decodeCallers, fetchCallers } = await import(pathToFileURL(apiPath).href);
const { outgoingSiteEvidence } = await import(pathToFileURL(evPath).href);

assert.deepEqual(decodeCallers({ index_state: "unavailable" }), { state: "unavailable" });
assert.equal(outgoingSiteEvidence({ callee: "d1", resolution: "resolved" }), "direct");
assert.equal(outgoingSiteEvidence({ callee: "d1", resolution: "source_candidate" }), "candidate");
assert.equal(
  outgoingSiteEvidence({ callee: null, resolution: "unresolved", declaration_origin: "snapshot" }),
  "snapshot",
);
assert.equal(
  outgoingSiteEvidence({ callee: null, resolution: "unresolved", declaration_origin: "index" }),
  "index",
);
assert.equal(outgoingSiteEvidence({ callee: null, resolution: "partially_resolved" }), "partial");
assert.equal(outgoingSiteEvidence({ callee: null, resolution: "unresolved" }), "unknown");

const valid = {
  index_state: "complete",
  direction: "out",
  index: "idx",
  snapshot: "snap",
  checked_at: "2027-01-01T00:00:00Z",
  page_change: null,
  reason: null,
  total: 1,
  counts: { direct: 0, partial: 0, snapshot: 0, index: 0, candidate: 1, unknown: 0 },
  next_cursor: null,
  gaps: [],
  limitations: [],
  limitations_total: 0,
  items: [{
    relation: "r1",
    caller: "fn1",
    caller_name: "invoke",
    callee: "fn2",
    callee_name: "Base.run",
    on_page: true,
    path: "src/cart.ts",
    line: 3,
    resolution: "source_candidate",
    expression: "x.run",
    binding_kind: "compiler_signature",
    detail: "The compiler signature does not prove a runtime callee.",
    text: "x.run();",
    text_cut: false,
  }],
};
assert.equal(decodeCallers(valid).state, "complete");
assert.throws(() => decodeCallers({ ...valid, counts: { ...valid.counts, direct: 1 } }));
const badLoc = { ...valid.items[0], path: "src/cart.ts", line: null };
assert.throws(() => decodeCallers({ ...valid, items: [badLoc] }));
const badDecl = {
  ...valid.items[0],
  declaration_id: "d1",
  declaration_name: "d",
  declaration_origin: "snapshot",
};
assert.throws(() => decodeCallers({ ...valid, items: [badDecl] }));

const realFetch = globalThis.fetch;
globalThis.fetch = async () => new Response(JSON.stringify(valid), { status: 200 });
try {
  await assert.rejects(
    () => fetchCallers("other", { direction: "out" }, new AbortController().signal),
    /different caller/,
  );
} finally {
  globalThis.fetch = realFetch;
}
"""
    subprocess.run(["node", "--input-type=module", "-e", script], cwd=root, check=True)


def test_relations_keeps_candidate_count_distinct_from_unresolved() -> None:
    root = Path(__file__).resolve().parents[1]
    script = r"""
import assert from "node:assert/strict";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { Relations } from "./src/inspector/Relations.tsx";

const html = renderToStaticMarkup(createElement(Relations, {
  item: { id: "c:1", name: "Cart", kind: "component", parent: "system" },
  kind: "call",
  direction: "out",
  title: "Observed calls",
  onOpenRelated: () => {},
  parts: [],
  complete: true,
  artifact: "verification",
  snapshot: "snap",
  projected: [
    { id: "e1", source: "c:1", target: "c:2", kind: "call", resolution: "resolved", count: 1 },
    { id: "e2", source: "c:1", target: "c:3", kind: "call",
      resolution: "source_candidate", count: 2 },
    { id: "e3", source: "c:1", target: null, kind: "call", resolution: "unresolved", count: 1 },
  ],
}));
assert.match(html, /Known resolved targets \(1\)/);
assert.match(html, /Candidate \(possible targets\): 2/);
assert.match(html, /Unresolved sites: 1/);
"""
    studio = root / "src/studio"
    bundle = subprocess.run(
        ["node_modules/.bin/esbuild", "--bundle", "--platform=node", "--packages=external"],
        cwd=studio,
        input=script,
        text=True,
        stdout=subprocess.PIPE,
        check=True,
    )
    subprocess.run(["node"], cwd=studio, input=bundle.stdout, text=True, check=True)
