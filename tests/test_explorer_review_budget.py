# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Regression test: large relationship review payloads fit deterministically within 16 KiB."""

from __future__ import annotations

import json
from pathlib import Path

import pytest
from test_explorer_review_query import make_repo, node, req, scan_repo

from archkeel.explorer_queries import query


def test_relationship_review_large_scope_fits_budget_and_preserves_unfiltered_counts(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "large_edge"
    fn_count = 140
    provider_ops = [{"name": f"pub_{i}", "binding": f"app.provider.api:pub_{i}"} for i in range(40)]
    provider_ops.append(
        {"name": "planned_next", "binding": "app.provider.api:planned_next", "lifecycle": "planned"}
    )
    prov = node("provider", provides=[{"id": "api", "operations": provider_ops}])
    cons = req([f"api.pub_{i}" for i in range(40)] + ["api.planned_next"])

    prov_src = "\n".join(f"def pub_{i}() -> int:\n    return {i}\n" for i in range(fn_count))
    imports = ", ".join(f"pub_{i}" for i in range(fn_count))
    calls = "\n    ".join(f"pub_{i}()" for i in range(fn_count))
    cons_src = f"from app.provider.api import {imports}\n\ndef run() -> None:\n    {calls}\n"

    make_repo(root, cons_src, prov_src, prov, cons)
    snap, fp = scan_repo(root, tmp_path / "cache", release_core, monkeypatch)
    current, digests = fp() or (None, None)

    reply = query(
        snap,
        root,
        "relationship_review",
        {"consumer": "consumer", "provider": "provider", "limit": 200},
        current=current,
        digests=digests,
    )
    encoded = json.dumps(reply).encode("utf-8")
    assert len(encoded) <= 16 * 1024, len(encoded)
    assert reply["truncated"] is True
    assert reply["condition_counts"]["covered"] == 80
    assert reply["condition_counts"]["uncovered"] == 200
    assert reply["condition_counts"]["planned_unobserved"] == 1
    assert reply["counts"]["underlying_sites"] == fn_count * 2
    assert reply["contract_grants"], "contract_grants should be preserved under budget pressure"
    assert reply["planned_declarations"], "planned_declarations should be preserved under pressure"
    if reply["observed_accesses"]:
        assert reply["next_cursor"] is not None
