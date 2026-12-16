# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Published local imports stay local when their target has no module row."""

import copy
import json
import sqlite3
from concurrent.futures import ThreadPoolExecutor
from http.client import HTTPConnection
from pathlib import Path

import pytest
from core_support import HONEST, case_root, run
from corpus_support import Case, commit_tree, materialized
from explorer_support import browser
from v6_tree import node

from archkeel.cli import core_only
from archkeel.exchange import scan as scan_request
from archkeel.exchange.core_arguments import Options
from archkeel.exchange.core_binding import ProjectRoot
from archkeel.exchange.core_json import CoreError
from archkeel.exchange.core_topology import frame_topology
from archkeel.explorer.http.server import _ExplorerServer
from archkeel.explorer.mcp import server as explorer_mcp
from archkeel.explorer.publish import prepare as publisher
from archkeel.explorer.query.dispatch import query


@pytest.mark.usefixtures("studio_assets")
def test_real_local_asset_import_survives_shared_queries(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path))
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    with case_root(HONEST) as root:
        tsconfig = json.loads((root / "tsconfig.json").read_text())
        tsconfig.setdefault("compilerOptions", {})["resolveJsonModule"] = True
        (root / "tsconfig.json").write_text(json.dumps(tsconfig))
        (root / "src/a/owned.ts").write_text("export const owned = true;\n")
        (root / "src/a/config.json").write_text('{"flag":true}\n')
        (root / "src/a/a.ts").write_text(
            'import config = require("./config.json");\n'
            'import type { T } from "../b/t";\n'
            "export const a: T = config.flag ? 1 : 0;\n"
        )
        code, result = run("report", "--root", str(root), "--topology")
        assert result["outcome"] == "verdict", result
        assert code != 0
        project = ProjectRoot.of(root, None)

        def scan(target: ProjectRoot):
            return scan_request.exchange_scan(
                Options(config=target.config, topology=True, explorer=True),
                target,
                release_core,
                [],
            )

        path, _ = publisher.prepare_snapshot(project, release_core, scan, observed=False)
        with sqlite3.connect(path) as db:
            frame = json.loads(db.execute("SELECT document FROM frame").fetchone()[0])
        topology = frame["topology"]
        asset = next(
            edge for edge in topology["edges"] if edge.get("target_file") == "src/a/config.json"
        )
        assert asset["resolution"] == "resolved"
        invalid = copy.deepcopy(frame)
        next(edge for edge in invalid["topology"]["edges"] if edge["id"] == asset["id"]).pop(
            "target_file"
        )
        with pytest.raises(CoreError, match="module edge names no listed module"):
            frame_topology(invalid, invalid["rules"])
        builtin = copy.deepcopy(invalid)
        next(edge for edge in builtin["topology"]["edges"] if edge["id"] == asset["id"])[
            "resolution"
        ] = "builtin"
        assert frame_topology(builtin, builtin["rules"]) is not None
        source = next(row for row in topology["modules"] if row["name"] == asset["source"])
        # v6: the root node owns every file, so a real scan has no unowned module (as in
        # test_cli_native_type_publication). The unowned label is covered with a frame in
        # test_cli_core_topology_identity::test_an_unowned_label_is_not_a_component_endpoint.
        assert source["ownership"] == "owned" and source["component"] == "a"
        assert not any(edge["source"] == "unowned" for edge in topology["component_edges"])
        args = {"element": "module:" + asset["source"], "direction": "out"}
        answer = query(path, root, "relations", args)
        relation = next(
            row for row in answer["items"] if row.get("target_file") == asset["target_file"]
        )
        assert relation["resolution"] == "resolved"
        assert relation["target"] is None and relation["target_name"] == asset["target"]
        assert relation["facts"] == asset["facts"]
        owned = next(
            edge
            for edge in topology["edges"]
            if edge["source"] == asset["source"]
            and edge["target"] != asset["target"]
            and edge["resolution"] == "resolved"
        )
        shared = next(row for row in answer["items"] if row["id"].endswith(owned["id"]))
        assert shared["facts"] == owned["facts"]
        assert shared["source"] == "module:" + owned["source"]
        assert shared["target"] == "module:" + owned["target"]
        assert not any(row["source"] == "component:unowned" for row in answer["items"])
        registered = {}

        class Server:
            def tool(self, operation):
                registered[operation.__name__] = operation

        explorer_mcp._query_tools(Server(), path, root)
        assert registered["relations"](args["element"], "out") == answer
        with _ExplorerServer(path, root, 0) as server, ThreadPoolExecutor() as pool:
            running = pool.submit(server.serve_forever)
            try:
                client = HTTPConnection("127.0.0.1", server.server_port, timeout=3)
                client.request("GET", f"/api/relations?element={args['element']}&direction=out")
                response = client.getresponse()
                assert response.status == 200 and json.loads(response.read()) == answer
                with browser(tmp_path / "profile") as page:
                    page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                    page.wait("document.querySelector('.studio-whiteboard .react-flow') !== null")
                    assert not page.evaluate(
                        "document.querySelector('[data-id=\"component:unowned\"]') !== null"
                    )
                    page.evaluate(
                        f"document.getElementById('search').value = {json.dumps(asset['source'])}"
                    )
                    page.evaluate("document.getElementById('search-form').requestSubmit()")
                    selected = f'[data-result-id="module:{asset["source"]}"] button'
                    page.wait(f"document.querySelector({json.dumps(selected)}) !== null")
                    page.evaluate(f"document.querySelector({json.dumps(selected)}).click()")
                    groups = (
                        "[...document.querySelectorAll('.inspector-connections > summary')]"
                        ".filter(row => row.textContent.startsWith('Outgoing Import'))"
                    )
                    page.wait(groups + ".length > 0")
                    page.evaluate(groups + ".forEach(row => row.click())")
                    asset_relation = (
                        "document.querySelector('.inspector-relation[data-relation-id=' + "
                        f"JSON.stringify({json.dumps(relation['id'])}) + '] > summary')"
                    )
                    page.wait(asset_relation + " !== null")
                    text = page.evaluate("document.getElementById('selection-details').innerText")
                    assert relation["target_display_name"] in text
                    assert shared["target_display_name"] in text
                    page.evaluate(asset_relation + ".click()")
                    page.wait(
                        "document.getElementById('selection-details').innerText"
                        ".includes('src/a/a.ts:1')"
                    )
                    expanded = page.evaluate(
                        "document.getElementById('selection-details').innerText"
                    )
                    assert asset["target"] in expanded
                    assert not page.evaluate(
                        "document.querySelector('[data-id=\"component:unowned\"]') !== null"
                    )
            finally:
                server.shutdown()
                running.result(timeout=3)


@pytest.mark.usefixtures("studio_assets")
def test_real_rust_compiler_site_survives_shared_relations(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path))
    monkeypatch.setenv("ARCHKEEL_ALLOW_BUILD", "1")
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    with materialized(Case("rust", "fixtures/P-rust-story")) as root:
        # v6: a component is a directory with its own node: the module files move into directories.
        for name in ("reservation", "stock"):
            (root / "src" / name).mkdir()
            (root / f"src/{name}.rs").rename(root / f"src/{name}/mod.rs")
            (root / f"src/{name}/.archkeel.json").write_text(json.dumps(node(name)))
        contract = root / ".archkeel.json"
        document = json.loads(contract.read_text())
        document["rules"].append(
            {
                "kind": "complete_requires",
                "id": "PORTS",
                "include_type_checking": False,
                "rationale": "Require written access through a grant.",
                "provenance": ["docs/architecture/inventory.md"],
                "decided_by": "architect",
            }
        )
        contract.write_text(json.dumps(document))
        commit_tree(root)
        reservation = root / "src/reservation/mod.rs"
        source = reservation.read_text()
        calls = "".join("    crate::stock::available(available);\n" for _ in range(7))
        reservation.write_text(
            source.replace("    check_stock(available)\n", calls + "    check_stock(available)\n")
        )
        code, result = run("report", "--root", str(root), "--topology")
        assert result["outcome"] == "verdict", result
        assert code != 0 and result["frame"]["rules"]["RESERVATION-NO-STOCK"][1] == "FAIL"
        project = ProjectRoot.of(root, None)

        def scan(target: ProjectRoot):
            return scan_request.exchange_scan(
                Options(config=target.config, topology=True, explorer=True),
                target,
                release_core,
                [],
            )

        snapshot, _ = publisher.prepare_snapshot(project, release_core, scan, observed=False)
        with sqlite3.connect(snapshot) as db:
            frame = json.loads(db.execute("SELECT document FROM frame").fetchone()[0])
        finding = frame["details"]["RESERVATION-NO-STOCK"][0]
        site, evidence = finding["fact_ids"][0], finding["evidence"][0]
        assert site.startswith("SITE-")
        review_args = {"consumer": "reservation", "provider": "stock", "limit": 1}
        review = query(snapshot, root, "relationship_review", review_args)
        observed = review["observed_accesses"][0]
        denied = {
            fid
            for row in frame["verification"]["findings"]
            if row["rule"] == "PORTS"
            and row["source_component"] == "reservation"
            and row["target_component"] == "stock"
            for fid in row["fact_ids"]
        }
        assert len(denied) >= 7
        assert review["condition_counts"]["uncovered"] == len(denied)
        assert observed["kind"] == "written_access"
        assert observed["fact_id"] in denied
        assert observed["condition"] == "uncovered"
        assert (
            query(snapshot, root, "source", {"reference": observed["locations"][0]["reference"]})[
                "path"
            ]
            == "src/reservation/mod.rs"
        )
        imports = query(snapshot, root, "relationship_review", review_args | {"imports_only": True})
        assert imports["counts"]["underlying_sites"] == review["import_observations"] > 0
        assert imports["condition_counts"] == review["condition_counts"]
        assert imports["observed_accesses"][0]["kind"] == "import_site"
        assert imports["observed_accesses"][0]["fact_id"] not in denied
        assert review["next_cursor"]
        with pytest.raises(ValueError, match="cursor"):
            query(
                snapshot,
                root,
                "relationship_review",
                review_args | {"imports_only": True, "cursor": review["next_cursor"]},
            )
        edge = next(
            row
            for row in frame["topology"]["edges"]
            if row["source"] == finding["source"] and row["target"] == finding["target"]
        )
        components = {row["name"]: row["component"] for row in frame["topology"]["modules"]}
        component_edge = next(
            row
            for row in frame["topology"]["component_edges"]
            if row["source"] == components[edge["source"]]
            and row["target"] == components[edge["target"]]
        )
        raw_ids = {row["id"] for part in frame["explorer"] for row in part.get("imports") or []}
        for section, row in (("module_import", edge), ("component_import", component_edge)):
            original = next(
                item
                for item in result["frame"]["topology"][
                    "edges" if section == "module_import" else "component_edges"
                ]
                if item["source"] == row["source"] and item["target"] == row["target"]
            )
            assert row["id"] == original["id"]
            assert row["count"] > 5 and row["evidence_total"] > 5
            assert row["facts_truncated"] and len(row["evidence"]) == 5
            assert "RESERVATION-NO-STOCK" in row["rules"]
            origins = row["origin_facts"]
            assert row["origin_facts_complete"]
            assert any(item["id"] == site and evidence in item["evidence_ids"] for item in origins)
            assert all(
                item["id"].startswith("SITE-") and item["id"] not in raw_ids for item in origins
            )
            expected_evidence = {eid for item in origins for eid in item["evidence_ids"]}
            proof = query(
                snapshot, root, "evidence", {"relation": f"relation:{section}:{row['id']}"}
            )
            assert {item["evidence_id"] for item in proof["items"]} == expected_evidence
            assert proof["evidence_total"] == row["evidence_total"]
            assert not proof["evidence_truncated"]
        args = {"element": "module:" + edge["source"], "direction": "out"}
        answer = query(snapshot, root, "relations", args)
        shared = next(row for row in answer["items"] if row["id"].endswith(edge["id"]))
        assert shared["facts"] == edge["facts"]
        assert any(row["evidence_id"] == evidence for row in proof["items"])
        registered = {}

        class Server:
            def tool(self, operation):
                registered[operation.__name__] = operation

        explorer_mcp._query_tools(Server(), snapshot, root)
        explorer_mcp._verdict_tools(Server(), snapshot, root)
        for raw in (False, True):
            via_mcp = registered["relationship_review"](**review_args, imports_only=raw)
            expected = imports if raw else review
            assert via_mcp["observed_accesses"] == expected["observed_accesses"]
            assert via_mcp["condition_counts"] == expected["condition_counts"]
        assert registered["relations"](args["element"], "out") == answer
        with _ExplorerServer(snapshot, root, 0) as server, ThreadPoolExecutor() as pool:
            running = pool.submit(server.serve_forever)
            try:
                client = HTTPConnection("127.0.0.1", server.server_port, timeout=3)
                client.request("GET", f"/api/relations?element={args['element']}&direction=out")
                response = client.getresponse()
                assert response.status == 200 and json.loads(response.read()) == answer
                preview = {item["evidence_id"] for item in edge["evidence"]}
                beyond = next(
                    item
                    for item in query(
                        snapshot,
                        root,
                        "evidence",
                        {"relation": f"relation:module_import:{edge['id']}"},
                    )["items"]
                    if item["evidence_id"] not in preview
                )
                with browser(tmp_path / "rust-profile") as page:
                    page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                    page.wait("document.querySelector('.studio-whiteboard .react-flow') !== null")
                    page.evaluate(
                        f"document.getElementById('search').value = {json.dumps(edge['source'])}"
                    )
                    page.evaluate("document.getElementById('search-form').requestSubmit()")
                    selected = f'[data-result-id="module:{edge["source"]}"] button'
                    page.wait(f"document.querySelector({json.dumps(selected)}) !== null")
                    page.evaluate(f"document.querySelector({json.dumps(selected)}).click()")
                    connections = query(
                        snapshot, root, "relations", {"element": args["element"], "limit": 30}
                    )["items"]
                    matches = [
                        row
                        for row in connections
                        if row["source"] == shared["source"]
                        and row["target"] == shared["target"]
                        and row["kind"] in {"import", "import_site"}
                    ]
                    groups = (
                        "[...document.querySelectorAll('.inspector-connections > summary')]"
                        ".filter(row => row.textContent.startsWith('Outgoing Import'))"
                    )
                    page.wait(groups + ".length >= 2")
                    page.evaluate(groups + ".forEach(row => row.click())")
                    relation = edge["target"] + " · Import"
                    rows = (
                        "[...document.querySelectorAll('.inspector-relation > summary')]"
                        f".filter(row => row.textContent.includes({json.dumps(relation)}))"
                    )
                    page.wait(rows + f".length === {len(matches)}")
                    button = (
                        rows + ".find(row => row.parentElement.dataset.relationId === "
                        f"{json.dumps(shared['id'])})"
                    )
                    page.wait(f"{button} !== undefined")
                    page.evaluate(f"{button}.click()")
                    page.wait(
                        "document.getElementById('selection-details').textContent"
                        ".includes('Dependency evidence')"
                    )
                    location = f"{beyond['path']}:{beyond['line']}"
                    evidence_button = (
                        "[...document.querySelectorAll('#selection-details button')]"
                        f".find(b => b.textContent === {json.dumps(location)})"
                    )
                    assert page.evaluate(f"{evidence_button} !== undefined"), page.evaluate(
                        "document.getElementById('selection-details').textContent"
                    )
                    assert (
                        page.evaluate(
                            "[...document.querySelectorAll('#selection-details button')]"
                            ".filter(b => /^src\\/reservation\\/mod\\.rs:\\d+$/"
                            ".test(b.textContent))"
                            ".length"
                        )
                        > 5
                    )
                    # The module may already show line 1. Check the exact citation we opened.
                    page.evaluate(f"void (window.citation = {evidence_button}.closest('section'))")
                    page.evaluate(f"{evidence_button}.click()")
                    page.wait("window.citation.querySelector('.marked') !== null")
                    marked = page.evaluate("window.citation.querySelector('.marked').textContent")
                    assert int(marked.partition(":")[0]) == beyond["line"]
                    assert "stock" in marked
                    page.evaluate("document.getElementById('search').value='reservation'")
                    page.evaluate("document.getElementById('search-form').requestSubmit()")
                    selector = '[data-result-id="component:reservation"] button'
                    component = f"document.querySelector({json.dumps(selector)})"
                    page.wait(f"{component} !== null")
                    page.evaluate(f"{component}.click()")
                    toggle = """[...document.querySelectorAll('.inspector-review button')].find(
                        el => el.textContent.startsWith('Show import observations'))"""
                    page.wait(f"{toggle} !== undefined")
                    page.evaluate(f"{toggle}.click()")
                    back = """[...document.querySelectorAll('.inspector-review button')].find(
                        el => el.textContent === 'Show evaluated accesses')"""
                    page.wait(f"{back} !== undefined")
                    observed_section = (
                        """document.querySelector('[data-review-section="observed-accesses"]')"""
                    )
                    # A component scope renders the section closed; innerText skips closed content.
                    page.evaluate(f"void ({observed_section}.open = true)")
                    assert "import_site" in page.evaluate(f"{observed_section}.innerText")
                    page.evaluate(f"{back}.click()")
                    page.wait(f"{toggle} !== undefined")
                    page.evaluate(f"void ({observed_section}.open = true)")
                    assert "written_access" in page.evaluate(f"{observed_section}.innerText")

            finally:
                server.shutdown()
                running.result(timeout=3)


def test_shell_accepts_honest_truncated_totals_and_rejects_lost_totals(
    release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    with case_root(HONEST) as root:
        _, result = run("report", "--root", str(root), "--topology")
    frame = result["frame"]
    topology = frame["topology"]
    component, module = topology["components"][0], topology["modules"][0]
    topology["components"] = [dict(component, id=f"component-{i}") for i in range(4096)]
    topology["modules"] = [dict(module, name=f"module-{i}") for i in range(10000)]
    for section in ("edges", "component_edges", "requires", "layers"):
        topology[section] = []
        topology["total"][section] = 0
    topology["total"]["components"] = 4097
    topology["total"]["modules"] = 10001
    topology["total"]["evidence_per_edge"] = 0
    topology["gaps"] = []
    topology["truncated"] = True
    topology["complete"] = False
    frame["scope"] = "complete"
    assert frame_topology(frame, frame["rules"]) is not None
    topology["total"]["components"] = 4096
    topology["total"]["modules"] = 10000
    with pytest.raises(CoreError, match="inconsistent completeness"):
        frame_topology(frame, frame["rules"])
