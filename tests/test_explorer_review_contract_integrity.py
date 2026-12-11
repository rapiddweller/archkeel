# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A live Contract read cannot fill a snapshot from an incomplete Core reply."""

import json
from pathlib import Path

import pytest
from test_explorer_review_query import make_repo, provider_ops, req, resolve_core_bin, scan_repo
from test_explorer_review_query import studio_assets as studio_assets

from archkeel.cli import core_contract
from archkeel.explorer_queries import query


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
    baseline = query(snap, root, "relationship_review", args)
    assert baseline["contract_grants"][0]["uses"] == [{"type": "Item", "members": ["ok"]}]
    assert any(p["operation"] == "future" for p in baseline["planned_declarations"])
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
        held = query(snap, root, "relationship_review", args)
        assert held["contract_grants"][0]["uses"] == []
        assert not any(p["operation"] == "future" for p in held["planned_declarations"])
        assert held["findings"] == baseline["findings"]
        assert query(snap, root, "verdict", {}) == verdict
    for missing in ("issues", "revision", "outcome", "documents"):
        response = {key: value for key, value in good.items() if key != missing}
        held = query(snap, root, "relationship_review", args)
        assert held["contract_grants"][0]["uses"] == []
        assert not any(p["operation"] == "future" for p in held["planned_declarations"])
        assert held["findings"] == baseline["findings"]
        assert query(snap, root, "verdict", {}) == verdict
