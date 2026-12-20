# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Keep declared intent and native results bound to the reviewed contract revision."""

import json
import sqlite3
from contextlib import contextmanager
from pathlib import Path

import pytest
from test_explorer_review_query import (
    make_repo,
    node,
    provider_ops,
    req,
    resolve_core_bin,
    scan_repo,
)
from test_explorer_review_query import studio_assets as studio_assets

from archkeel.exchange import core_contract
from archkeel.explorer.query import dispatch
from archkeel.explorer.query.dispatch import query
from archkeel.explorer.query.projections import ProjectionCache
from archkeel.explorer.snapshot.core_explorer_identity import unpack_fingerprint


@pytest.fixture(scope="session")
def core_bin() -> Path:
    return resolve_core_bin()


def test_live_contract_requires_complete_issue_free_matching_revision(
    tmp_path: Path, core_bin: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "repo"
    make_repo(
        root,
        "from app.provider.api import allowed_op\ndef run(): return allowed_op()\n",
        "def allowed_op(): return 1\n",
        provider_ops(("allowed_op", None)),
        req(["api.allowed_op"]),
    )
    snap, _ = scan_repo(root, tmp_path / "cache", core_bin, monkeypatch)
    tree = core_contract.read_tree(root, core_bin)
    rev = tree["architecture_revision"]
    assert isinstance(rev, str) and len(rev) == 64 and tree["issues"] == []
    docs = tree["documents"]
    assert isinstance(docs, dict)
    for doc in docs.values():
        if doc["id"] == "consumer":
            doc["requires"][0]["uses"] = [{"type": "Item", "members": ["ok"]}]
            doc["requires"][0]["types"] = ["Token"]
        if doc["id"] == "provider":
            doc["provides"][0]["operations"].append(
                {"name": "future", "binding": "app.provider.api:future", "lifecycle": "planned"}
            )
    good = {
        "outcome": "completed",
        "document_revision": "test",
        "revision": {"digest": rev},
        "issues": [],
        "documents": docs,
    }
    response = good
    monkeypatch.setattr(core_contract, "_ask", lambda *args: json.dumps(response).encode())
    args = {"consumer": "consumer", "provider": "provider"}
    verdict = query(snap, root, "verdict", {})
    cache = ProjectionCache()
    baseline = query(snap, root, "relationship_review", args, verification_cache=cache)
    assert baseline["evaluated_contract_revision"] == rev
    # The snapshot has no member grant. A document cannot replace its effective permissions.
    assert baseline["contract_grants"][0]["uses"] == []
    assert baseline["contract_grants"][0]["types"] == ["Token"]
    assert any(p["operation"] == "future" for p in baseline["planned_declarations"])
    open_snapshot = dispatch.open_snapshot

    @contextmanager
    def without_frame(path: Path):
        with open_snapshot(path) as db:
            db.set_authorizer(
                lambda action, table, *_: (
                    sqlite3.SQLITE_DENY
                    if action == sqlite3.SQLITE_READ and table == "frame"
                    else sqlite3.SQLITE_OK
                )
            )
            yield db

    with monkeypatch.context() as warm:
        warm.setattr(dispatch, "open_snapshot", without_frame)
        assert query(snap, root, "relationship_review", args, verification_cache=cache) == baseline
    for changes in (
        {"outcome": "refused"},
        {"issues": [{"kind": "duplicate_id"}]},
        {"issues": None},
        {"issues": {}},
        {"revision": None},
        {"revision": {"digest": rev[:-1]}},
        {"revision": {"digest": "z" * 64}},
        {"revision": {"digest": "f" * 64}},
        {"documents": None},
        {"documents": {}},
        {"documents": {"bad": None}},
        {"documents": {"bad": {"responsibilities": []}}},
        {"documents": {"one": {"id": "provider"}, "two": {"id": "provider"}}},
    ):
        response = good | changes
        held = query(snap, root, "relationship_review", args, verification_cache=cache)
        assert held["contract_grants"][0]["uses"] == []
        assert held["contract_grants"][0]["types"] == []
        assert not any(p["operation"] == "future" for p in held["planned_declarations"])
        assert held["findings"] == baseline["findings"]
        assert query(snap, root, "verdict", {}) == verdict
    for missing in ("issues", "revision", "outcome", "documents"):
        response = {key: value for key, value in good.items() if key != missing}
        held = query(snap, root, "relationship_review", args, verification_cache=cache)
        assert held["contract_grants"][0]["uses"] == []
        assert held["contract_grants"][0]["types"] == []
        assert not any(p["operation"] == "future" for p in held["planned_declarations"])
        assert held["findings"] == baseline["findings"]
        assert query(snap, root, "verdict", {}) == verdict


@pytest.mark.parametrize(
    ("source", "expected"),
    [
        ("from app.provider.io import read\n", "FAIL"),
        ("from app.provider.api import port\nport()\n", "PASS"),
        ("def render(facts: str) -> str:\n    return facts\n", "PASS"),
    ],
)
def test_review_separates_intent_from_import_evidence(
    tmp_path: Path, core_bin: Path, monkeypatch: pytest.MonkeyPatch, source: str, expected: str
) -> None:
    root = tmp_path / "scope"
    make_repo(
        root,
        source,
        "from app.provider.io import read\ndef port():\n    return read()\n",
        provider_ops(("port", None)),
        (req(["api.port"]) if "port()" in source else node("consumer"))
        | {"forbidden_responsibilities": ["Read files."]},
        extra={"io.py": "def read():\n    return open('data').read()\n"},
    )
    path = root / ".archkeel.json"
    contract = json.loads(path.read_text())
    contract["rules"].append(
        dict(
            id="NO-IO",
            include_type_checking=True,
            kind="forbidden_dependency",
            source="app.consumer",
            target="app.provider.io",
            rationale="Keep imports local.",
            provenance=["AD-1.md"],
            decided_by="architect",
        )
    )
    path.write_text(json.dumps(contract))
    snap, fp = scan_repo(root, tmp_path / "cache", core_bin, monkeypatch)
    current, digests = unpack_fingerprint(fp)
    review = query(
        snap,
        root,
        "relationship_review",
        {"consumer": "consumer", "provider": "provider"},
        current=current,
        digests=digests,
    )
    assert review["design_intent"][0]["forbidden_responsibilities"] == ["Read files."]
    rule = next(row for row in review["dependency_rules"] if row["id"] == "NO-IO")
    assert rule["target"] == "app.provider.io" and rule["status"] == expected
    assert rule["provenance"] == ["AD-1.md"] and rule["decided_by"] == "architect"
    assert rule["rationale"] == "Keep imports local."
    assert "effects" in review["enforcement_scope"]
