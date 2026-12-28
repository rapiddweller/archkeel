# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check relationship review of member access against the real core."""

from __future__ import annotations

from pathlib import Path

import pytest
from test_explorer_review_query import make_repo, node, req, resolve_core_bin, scan_repo
from test_explorer_review_query import studio_assets as studio_assets

from archkeel.explorer.query.dispatch import query
from archkeel.explorer.snapshot.core_explorer_identity import unpack_fingerprint


@pytest.fixture(scope="session")
def core_bin() -> Path:
    return resolve_core_bin()


def test_real_core_publishes_projection_and_observed_field_separately(
    tmp_path: Path, core_bin: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "projection"
    use = {"type": "Item", "projection": True}
    prov = node(
        "provider",
        provides=[{"id": "items", "operations": [], "uses": [use]}],
        types=[
            {"kind": "record", "name": "Item", "binding": "app.provider.api:Item", "projection": []}
        ],
    )
    make_repo(
        root,
        "from app.provider.api import Item\ndef run(item: Item) -> int:\n    return item.added\n",
        "class Item:\n    added: int\n",
        prov,
        req(["items"]),
    )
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
    assert review["contract_grants"][0]["uses"] == [{**use, "members": []}]
    (field,) = [
        s for s in review["observed_accesses"] if s["binding"] == "app.provider.api:Item.added"
    ]
    assert field["condition"] == "covered" and field["granted_operation"] == "app.provider.api:Item"
    assert field["fact_id"] and field["evidence_ids"] and field["locations"][0]["line"] == 3


@pytest.mark.parametrize(
    "through", [[], ["api.Item"], ["access"]], ids=["direct", "operation", "interface"]
)
def test_real_core_member_uses_violation_is_uncovered_and_never_covered(
    tmp_path: Path, core_bin: Path, monkeypatch: pytest.MonkeyPatch, through: list[str]
) -> None:
    root = tmp_path / "uses_neg"
    uses = [{"type": "Item", "members": ["ok"]}]
    prov = node(
        "provider",
        provides=[
            {"id": "api", "operations": [{"name": "Item", "binding": "app.provider.api:Item"}]},
            {"id": "access", "operations": [], "uses": uses},
        ],
        types=[
            {
                "kind": "opaque",
                "name": "Item",
                "binding": "app.provider.api:Item",
                "methods": [{"name": "ok"}, {"name": "secret"}],
            }
        ],
    )
    cons = req(through) if through == ["access"] else req(through, uses=uses)
    make_repo(
        root,
        "from app.provider.api import Item\n"
        "def run(item: Item) -> tuple[str, str]:\n    return item.ok(), item.secret()\n",
        "class Item:\n"
        "    def ok(self) -> str:\n        return 'ok'\n"
        "    def secret(self) -> str:\n        return 'raw'\n",
        prov,
        cons,
    )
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
    assert review["contract_grants"][0]["uses"] == [{"type": "Item", "members": ["ok"]}]
    assert any(":uses:Item.secret" in str(f.get("observed_binding")) for f in review["findings"])
    denied = [f for f in review["findings"] if f["cause"] == "dependency member access not granted"]
    assert [f["requires_cause"] for f in denied] == [
        {"kind": "denied_member", "type_name": "Item", "member": "secret"}
    ]
    assert denied[0]["guidance"] == (
        "Check whether `consumer` needs `Item.secret`. Prefer an existing public operation. "
        "If the owner approves direct access, add `secret` to `uses` for `Item` "
        "in `requires.provider`."
    )
    assert any(
        f["cause"] == "dependency member access not granted"
        and f["observed_binding"].endswith(":uses:Item.secret")
        for f in review["findings"]
    )
    secret = [s for s in review["observed_accesses"] if "secret" in str(s.get("binding"))]
    assert secret and all(
        s["condition"] == "uncovered" and s["finding_ids"] and s["causes"] for s in secret
    )
    ok = [s for s in review["observed_accesses"] if s.get("binding") == "app.provider.api:Item.ok"]
    assert ok and all(s["condition"] == "covered" for s in ok)
    outgoing = query(
        snap,
        root,
        "relationship_review",
        {"consumer": "consumer"},
        current=current,
        digests=digests,
    )
    for site in (secret[0], ok[0]):
        matches = [s for s in outgoing["observed_accesses"] if s["fact_id"] == site["fact_id"]]
        assert len(matches) == 1
        assert matches[0]["condition"] == site["condition"]


def test_real_core_missing_port_keeps_its_distinct_cause(
    tmp_path: Path, core_bin: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "missing_port"
    prov = node(
        "provider",
        provides=[
            {
                "id": "api",
                "operations": [
                    {"name": "allowed", "binding": "app.provider.api:allowed"},
                    {"name": "missing", "binding": "app.provider.api:missing"},
                ],
            }
        ],
    )
    make_repo(
        root,
        "from app.provider.api import missing\n",
        "def allowed(): pass\ndef missing(): pass\n",
        prov,
        req(["api.allowed"]),
    )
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
    assert any(f["cause"] == "missing dependency port" for f in review["findings"])
    assert all(f["cause"] != "dependency member access not granted" for f in review["findings"])
    assert [f["requires_cause"] for f in review["findings"]] == [{"kind": "missing_port"}]
    assert review["findings"][0]["guidance"] == (
        "Add a port of `provider` that covers this use to the grant `requires.provider` "
        "of the component `consumer`."
    )


def test_real_core_unused_required_grant_is_no_missing_port(
    tmp_path: Path, core_bin: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "unused"
    prov = node(
        "provider",
        provides=[
            {"id": "api", "operations": [{"name": "ping", "binding": "app.provider.api:ping"}]}
        ],
    )
    make_repo(
        root,
        "def run() -> None:\n    pass\n",
        "def ping(): pass\n",
        prov,
        req(["api.ping"], obligation="required"),
    )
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
    assert [f["requires_cause"] for f in review["findings"]] == [{"kind": "unused_required_grant"}]
    verdict = query(snap, root, "verification", {}, current=current, digests=digests)
    (finding,) = [
        f
        for f in verdict["verification"]["findings"]
        if f.get("requires_cause") == {"kind": "unused_required_grant"}
    ]
    assert finding["observed_binding"] is None
    assert finding["contract_declaration"] == "component:consumer#requires.provider"
    assert review["findings"][0]["guidance"] == (
        "The grant `requires.provider` of the component `consumer` is required, but no use was "
        "observed. Use it, or drop `obligation`."
    )
