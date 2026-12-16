# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Canonical parity between `findings()` and `verification()`, plus undecided `unknowns()`."""

from __future__ import annotations

import json
import sqlite3
import subprocess
from collections.abc import Mapping
from concurrent.futures import ThreadPoolExecutor
from http.client import HTTPConnection
from pathlib import Path

import pytest
from test_explorer_verdict import _plants, _scan

from archkeel.exchange import scan as scan_request
from archkeel.exchange.core_arguments import Options
from archkeel.exchange.core_binding import ProjectRoot
from archkeel.exchange.core_evidence import ViolationDetail
from archkeel.exchange.core_frame import CoreFrame, Status
from archkeel.exchange.core_topology import Component, Topology, _Module, _Ownership
from archkeel.explorer.http.server import _ExplorerServer
from archkeel.explorer.mcp import server as explorer_mcp
from archkeel.explorer.publish import prepare as publisher
from archkeel.explorer.publish.verdict import _canonical_findings
from archkeel.explorer.query.dispatch import populate, query
from archkeel.explorer.snapshot.store import SnapshotIdentity, publish_snapshot
from archkeel.explorer.verification.finding import (
    CANONICAL_FINDING_FIELDS,
    Basis,
    Finding,
    VerdictRows,
)

ELEMENT_LINK_FIELDS = ("source_element", "target_element", "source_module_element")
ALL_CANONICAL_FIELDS = (*CANONICAL_FINDING_FIELDS, *ELEMENT_LINK_FIELDS)


def _canonical_slice(row: Mapping[str, object]) -> dict[str, object]:
    return {field: row.get(field) for field in ALL_CANONICAL_FIELDS}


def _signature_project(root: Path, api_body: str) -> None:
    (root / "src" / "app" / "billing").mkdir(parents=True, exist_ok=True)
    (root / "src" / "app" / "__init__.py").write_text("", encoding="utf-8")
    (root / "src" / "app" / "billing" / "__init__.py").write_text("", encoding="utf-8")
    (root / "src" / "app" / "billing" / "api.py").write_text(api_body, encoding="utf-8")
    (root / "AD-1.md").write_text("# AD-1\n", encoding="utf-8")
    (root / "archkeel.toml").write_text(
        '[scan]\nlanguage = "python"\nroots = ["src"]\nnamespace = "app"\n',
        encoding="utf-8",
    )
    (root / ".archkeel.json").write_text(
        json.dumps(
            {
                "schema": "archkeel-contract-6",
                "id": "app",
                "responsibilities": ["Own app."],
                "rules": [
                    {
                        "id": "SIGS",
                        "kind": "signature_conformity",
                        "rationale": "Check declared signatures.",
                        "decided_by": "architect",
                        "provenance": ["AD-1.md"],
                    }
                ],
            }
        ),
        encoding="utf-8",
    )
    (root / "src" / "app" / "billing" / ".archkeel.json").write_text(
        json.dumps(
            {
                "schema": "archkeel-contract-6",
                "id": "billing",
                "responsibilities": ["Own billing."],
                "provides": [
                    {
                        "id": "billing-api",
                        "operations": [
                            {
                                "name": "charge",
                                "binding": "app.billing.api:charge",
                                "signature": {
                                    "parameters": [{"name": "amount", "type": "integer"}],
                                    "returns": "integer",
                                },
                            }
                        ],
                    }
                ],
            }
        ),
        encoding="utf-8",
    )


def _git_init(root: Path) -> None:
    subprocess.run(["git", "init", "-q"], cwd=root, check=True)
    subprocess.run(["git", "add", "-A"], cwd=root, check=True)
    subprocess.run(
        ["git", "-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "init"],
        cwd=root,
        check=True,
    )


def test_findings_and_verification_expose_identical_canonical_fields_on_real_scan(
    release_core: Path, tmp_path: Path
) -> None:
    """`findings()` and `verification().verification.findings` expose the same canonical fields."""
    with _scan(release_core, tmp_path / "cache", _plants()) as scan:
        findings_reply = scan.ask("findings", limit=100)
        finding_items = findings_reply["items"]
        verif_items: list[dict[str, object]] = []
        cursor: str | None = None
        while True:
            page = (
                scan.ask("verification", limit=200)
                if cursor is None
                else scan.ask("verification", limit=200, cursor=cursor)
            )
            verif_items.extend(page["verification"]["findings"])
            cursor = page["next_cursor"]
            if cursor is None:
                break
        assert isinstance(finding_items, list) and isinstance(verif_items, list)
        assert len(finding_items) == len(verif_items) == 4
        assert [_canonical_slice(row) for row in finding_items] == [
            _canonical_slice(row) for row in verif_items
        ]
        for finding_row, verif_row in zip(finding_items, verif_items, strict=True):
            assert "detail" not in finding_row
            for published_key, published_value in verif_row.items():
                assert finding_row[published_key] == published_value, published_key

        for row in finding_items:
            assert row["locations"], row["rule"]
            assert "origin" in row and "evidence_origin" not in row
            assert "observed_binding" in row and "contract_declaration" in row
            if row["rule"] == "WINDOWS-ACCEPTED":
                assert row["contract_declaration"] is None
            elif row["rule"] == "COMPONENT-NO-CYCLES":
                assert row["contract_declaration"] == "rule:COMPONENT-NO-CYCLES"
            assert row["basis"] == "proven"
            assert isinstance(row["subject"], str) and row["subject"]


def test_additive_fields_preserved_and_missing_contract_declaration_stays_none(
    tmp_path: Path,
) -> None:
    """Additive `observed_binding` and `contract_declaration` pass through without fabrication."""
    declared = {
        "interface": "billing-api",
        "operation": "charge",
        "parameters": [{"name": "amount", "type": "integer"}],
        "returns": "integer",
    }
    with_additive: dict[str, object] = {
        "id": "VIO-sig-1",
        "rule": "SIGS",
        "status": "FAIL",
        "source_component": None,
        "target_component": "billing",
        "source": "billing.billing-api.charge",
        "target": "parameter amount: declared integer, measured str",
        "observed_binding": "app.billing.api:charge",
        "contract_declaration": declared,
        "cause": "signature mismatch",
        "evidence": ["EVD-1"],
        "locations": [{"path": "src/app/billing/api.py", "line": 4, "column": 0, "end_line": 5}],
        "origin": "observed",
        "guidance": "Update the signature.",
        "rationale": "Match declared signatures.",
        "from_declared_reach": False,
        "declared_by": ["DEC-1"],
        "members": None,
        "path": [],
    }
    without_additive: dict[str, object] = {
        "id": "VIO-sig-2",
        "rule": "SIGS",
        "status": "FAIL",
        "source_component": None,
        "target_component": "billing",
        "source": "billing.billing-api.refund",
        "target": "returns: declared integer, measured str",
        "cause": "signature mismatch",
        "evidence": ["EVD-2"],
        "locations": [{"path": "src/app/billing/api.py", "line": 9, "column": 0, "end_line": 10}],
        "origin": "observed",
        "guidance": None,
        "rationale": "Match declared signatures.",
        "from_declared_reach": False,
        "declared_by": [],
        "members": None,
        "path": [],
    }
    topology = {
        "version": 1,
        "components": [{"id": "billing", "name": "billing", "parent": None, "modules": []}],
        "modules": [],
        "edges": [],
    }
    verdict_rows = VerdictRows(
        status="FAIL",
        exit_code=1,
        rules_violated=1,
        unknown_rules=0,
        contract_digest=None,
        rationales={"SIGS": "Match declared signatures."},
        findings=(
            Finding(
                "SIGS",
                "billing.billing-api.charge -> parameter amount: declared integer, measured str",
                "src/app/billing/api.py:4",
                Basis.PROVEN,
                (),  # deliberately empty: `_store` still indexes `target_component="billing"`.
                None,
                with_additive,
            ),
            Finding(
                "SIGS",
                "billing.billing-api.refund -> returns: declared integer, measured str",
                "src/app/billing/api.py:9",
                Basis.PROVEN,
                (),
                None,
                without_additive,
            ),
        ),
        unknowns=(),
        sources={},
    )
    frame = {
        "verification": {
            "kind": "current",
            "mode": "verification",
            "status": "FAIL",
            "scope": "complete",
            "revision": {"git_head": None, "dirty": False, "contract_revision": "a" * 64},
            "counts": {"PASS": 0, "CONDITIONAL_PASS": 0, "UNKNOWN": 0, "FAIL": 1},
            "findings_count": 2,
            "gaps_count": 0,
            "findings": [with_additive, without_additive],
            "gaps": [],
            "unknown": [],
            "premises": [],
            "rules": [
                {"id": "SIGS", "kind": "signature_conformity", "status": "FAIL", "rationale": None}
            ],
        },
        "rule_rationales": {"SIGS": "Match declared signatures."},
    }
    snap = tmp_path / "canonical.sqlite3"

    def build(db: sqlite3.Connection) -> None:
        populate(db, topology, tmp_path, verdict_rows)
        db.execute("CREATE TABLE frame(document TEXT NOT NULL)")
        db.execute("INSERT INTO frame VALUES (?)", (json.dumps(frame),))

    publish_snapshot(snap, SnapshotIdentity("rev", "contract", "src"), build, "complete")

    # `component="billing"` matches when `target_component == "billing"` even without source.
    billing = query(snap, tmp_path, "findings", {"component": "billing"})
    assert billing["total"] == 2
    with pytest.raises(ValueError, match="unknown component"):
        query(snap, tmp_path, "findings", {"component": "other"})

    verif = query(snap, tmp_path, "verification", {"limit": 50})
    f_by_id = {row["id"]: _canonical_slice(row) for row in billing["items"]}
    v_by_id = {row["id"]: _canonical_slice(row) for row in verif["verification"]["findings"]}
    assert f_by_id == v_by_id

    assert f_by_id["VIO-sig-1"]["observed_binding"] == "app.billing.api:charge"
    assert f_by_id["VIO-sig-1"]["contract_declaration"] == declared
    assert f_by_id["VIO-sig-1"]["declared_by"] == ["DEC-1"]
    assert f_by_id["VIO-sig-1"]["target_element"] == "component:billing"
    assert f_by_id["VIO-sig-1"]["source_element"] is None

    # Missing `contract_declaration` and `observed_binding` remain explicitly `None`.
    assert f_by_id["VIO-sig-2"]["observed_binding"] is None
    assert f_by_id["VIO-sig-2"]["contract_declaration"] is None


def test_real_signature_unknowns_never_empty_and_fail_matches_component_filter(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """An UNKNOWN snapshot with `signature.unmeasured` surfaces `SIGS` in `unknowns()`;
    a FAIL snapshot exposes canonical `findings()` matching `verification()`."""
    root = tmp_path / "sig-repo"
    _signature_project(root, "def charge(amount) -> int:\n    return 1\n")
    _git_init(root)
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    project = ProjectRoot.of(root, "archkeel.toml")

    def scan(target: ProjectRoot):
        return scan_request.exchange_scan(
            Options(config=target.config, topology=True, explorer=True), target, release_core, []
        )

    # Phase 1: UNKNOWN verdict with zero gaps — only rule hold `signature.unmeasured`.
    unknown_snap, _ = publisher.prepare_snapshot(project, release_core, scan, observed=False)
    verdict = query(unknown_snap, root, "verdict", {})
    assert verdict["status"] == "UNKNOWN"
    verif_unknown = query(unknown_snap, root, "verification", {})["verification"]
    assert verif_unknown["gaps"] == []
    assert verif_unknown["unknown"]
    assert verdict["gaps"] == verif_unknown["gaps_count"] == 0
    assert verdict["unknown"] == verif_unknown["counts"]["UNKNOWN"]

    unknowns = query(unknown_snap, root, "unknowns", {})
    assert unknowns["items"], "unknowns() must never return [] on an UNKNOWN snapshot"
    assert unknowns["total"] == len(unknowns["items"]) >= 1
    [sig_unknown] = [row for row in unknowns["items"] if row.get("rule") == "SIGS"]
    assert sig_unknown["kind"] == "rule_unknown"
    assert sig_unknown["basis"] == "unknown"
    assert sig_unknown["why"] == "undecided"
    assert "signature.unmeasured" in sig_unknown["missing"]
    assert any(hold.get("kind") == "signature.unmeasured" for hold in sig_unknown["holds"])
    assert query(unknown_snap, root, "unknowns", {"kind": "rule_unknown"})["items"] == [sig_unknown]

    # MCP and HTTP serve the exact same undecided rule row.
    registered: dict[str, object] = {}

    class Server:
        def tool(self, operation: object) -> None:
            registered[operation.__name__] = operation  # type: ignore[attr-defined]

    explorer_mcp._verdict_tools(Server(), unknown_snap, root)  # type: ignore[arg-type]
    assert registered["unknowns"]() == unknowns  # type: ignore[operator]
    with _ExplorerServer(unknown_snap, root, 0) as server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        try:
            client = HTTPConnection("127.0.0.1", server.server_port, timeout=3)
            client.request("GET", "/api/unknowns")
            response = client.getresponse()
            assert response.status == 200 and json.loads(response.read()) == unknowns
        finally:
            server.shutdown()
            running.result(timeout=3)

    # Phase 2: FAIL verdict on `SIGS` mismatch — canonical parity + `component="billing"` filter.
    (root / "src" / "app" / "billing" / "api.py").write_text(
        "def charge(amount: str) -> int:\n    return 1\n", encoding="utf-8"
    )
    fail_snap, _ = publisher.prepare_snapshot(project, release_core, scan, observed=False)
    by_billing = query(fail_snap, root, "findings", {"component": "billing"})
    assert by_billing["total"] == 1
    with pytest.raises(ValueError, match="unknown component"):
        query(fail_snap, root, "findings", {"component": "other"})
    verif_fail = query(fail_snap, root, "verification", {})["verification"]
    assert [_canonical_slice(row) for row in by_billing["items"]] == [
        _canonical_slice(row) for row in verif_fail["findings"]
    ]
    [sig_finding] = by_billing["items"]
    assert sig_finding["rule"] == "SIGS"
    assert sig_finding["locations"][0]["path"] == "src/app/billing/api.py"
    assert sig_finding["locations"][0]["line"] == 1


def test_limit_error_reports_expected_range_and_mcp_docstrings_state_caps(tmp_path: Path) -> None:
    """Out-of-range limits state `expected 1..<max>` and MCP docstrings document the cap."""
    topology = {"version": 1, "components": [], "modules": [], "edges": []}
    verdict = VerdictRows("PASS", 0, 0, 0, None, {}, (), (), {})
    snap = tmp_path / "limits.sqlite3"
    publish_snapshot(
        snap,
        SnapshotIdentity("rev", "contract", "src"),
        lambda db: populate(db, topology, tmp_path, verdict),
        "complete",
    )
    for op in ("findings", "unknowns"):
        for bad in (0, 101):
            with pytest.raises(ValueError, match=r"invalid limit: expected 1\.\.100"):
                query(snap, tmp_path, op, {"limit": bad})
    with pytest.raises(ValueError, match=r"invalid limit: expected 1\.\.200"):
        query(snap, tmp_path, "children", {"limit": 201})

    registered: dict[str, object] = {}

    class Server:
        def tool(self, operation: object) -> None:
            registered[operation.__name__] = operation  # type: ignore[attr-defined]

    explorer_mcp._verdict_tools(Server(), snap, tmp_path)  # type: ignore[arg-type]
    assert "1..100" in (registered["findings"].__doc__ or "")
    assert "1..100" in (registered["unknowns"].__doc__ or "")
    assert "1..200" in (registered["verification"].__doc__ or "")


def test_canonical_findings_ignore_frame_details_and_derive_cycle_owners() -> None:
    """Canonical projection ignores `frame.details` and derives owners from `path`/`members`."""
    comps = tuple(Component(c, c, None, (), False, None, (), (), (), ()) for c in ("a", "b", "c"))
    mods = (
        _Module("pkg.a", "src/pkg/a.py", "a", _Ownership.OWNED, "python"),
        _Module("pkg.b", "src/pkg/b.py", "b", _Ownership.OWNED, "python"),
    )
    topology = Topology(True, False, (), {}, comps, mods, (), (), (), ())
    poison = ViolationDetail("wrong", "wrong", "poison", (), None, None, False, None, {"id": "BAD"})
    comp_row: dict[str, object] = {
        "id": "VIO-comp-cycle",
        "rule": "COMPONENT-NO-CYCLES",
        "source": "a -> b",
        "target": "a",
        "cause": "cycle",
        "origin": "observed",
        "members": ["a", "b", "c"],
        "path": [{"from": "a", "to": "b"}, {"from": "b", "to": "c"}],
    }
    mod_row: dict[str, object] = {
        "id": "VIO-mod-cycle",
        "rule": "MODULE-NO-CYCLES",
        "source": "pkg.a -> pkg.b",
        "target": "pkg.a",
        "cause": "module cycle",
        "origin": "observed",
        "members": ["pkg.a", "pkg.b"],
        "path": [
            {"from": "pkg.a", "to": "pkg.b", "locations": [{"path": "src/pkg/a.py", "line": 3}]},
            {"from": "pkg.b", "to": "pkg.a", "locations": [{"path": "src/pkg/b.py", "line": 4}]},
        ],
    }
    document: dict[str, object] = {"verification": {"findings": [comp_row, mod_row]}}
    violations = {"COMPONENT-NO-CYCLES": 1, "MODULE-NO-CYCLES": 1}
    details = {"COMPONENT-NO-CYCLES": (poison,), "MODULE-NO-CYCLES": (poison,)}
    frame = CoreFrame(
        document,
        "core",
        Status.FAIL,
        "complete",
        {},
        violations,
        {},
        {},
        (),
        (),
        details=details,
        topology=topology,
    )
    comp_finding, mod_finding = _canonical_findings(frame, document)
    assert comp_finding.detail is None and mod_finding.detail is None
    assert comp_finding.components == ("a", "b", "c")
    assert mod_finding.components == ("a", "b")


def test_findings_preserves_core_canonical_order_within_same_rule(tmp_path: Path) -> None:
    """`findings()` preserves Core's canonical finding order rather than re-sorting by source."""

    def entry(fid: str, src: str, path: str, line: int) -> dict[str, object]:
        return {
            "id": fid,
            "rule": "DUP-RULE",
            "status": "FAIL",
            "source_component": "comp",
            "source": src,
            "cause": "violation",
            "evidence": [f"EVD-{fid}"],
            "locations": [{"path": path, "line": line}],
            "origin": "observed",
        }

    first = entry("VIO-001", "pkg.z", "src/pkg/z.py", 90)
    second = entry("VIO-002", "pkg.a", "src/pkg/a.py", 5)
    rows = VerdictRows(
        "FAIL",
        1,
        1,
        0,
        None,
        {},
        (
            Finding("DUP-RULE", "pkg.z", "src/pkg/z.py:90", Basis.PROVEN, ("comp",), None, first),
            Finding("DUP-RULE", "pkg.a", "src/pkg/a.py:5", Basis.PROVEN, ("comp",), None, second),
        ),
        (),
        {},
    )
    frame = {"verification": {"findings": [first, second], "revision": {"contract_revision": "r"}}}
    snap = tmp_path / "order.sqlite3"
    topology = {"version": 1, "components": [], "modules": [], "edges": []}

    def build(db: sqlite3.Connection) -> None:
        populate(db, topology, tmp_path, rows)
        db.execute("CREATE TABLE frame(document TEXT NOT NULL)")
        db.execute("INSERT INTO frame VALUES (?)", (json.dumps(frame),))

    publish_snapshot(snap, SnapshotIdentity("rev", "contract", "src"), build, "complete")
    finding_ids = [row["id"] for row in query(snap, tmp_path, "findings", {"limit": 10})["items"]]
    verif_ids = [
        row["id"]
        for row in query(snap, tmp_path, "verification", {"limit": 10})["verification"]["findings"]
    ]
    assert finding_ids == verif_ids == ["VIO-001", "VIO-002"]
