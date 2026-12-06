# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A marker-6 Target shows its declared holds in the browser, as the real core publishes them."""

from __future__ import annotations

import json
from pathlib import Path

from studio_dataset import READY, open_studio, studio

from archkeel.cli import core_target
from archkeel.explorer_store import SnapshotIdentity


def test_a_marker_6_target_lists_what_the_build_holds_back(
    tmp_path: Path, core_binary: Path
) -> None:
    """The v6 documents travel whole, from the Core result to the queries."""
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
                            "parameters": [{"name": "cursor", "type": {"optional": "text"}}],
                            "returns": "bool",
                        },
                        "errors": ["Failure"],
                    }
                ],
            }
        ],
        "types": [
            {"kind": "record", "name": "Failure", "fields": [{"name": "message", "type": "text"}]}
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
    (tmp_path / ".archkeel.json").write_text(json.dumps(root), encoding="utf-8")
    (tmp_path / "api").mkdir()
    (tmp_path / "api" / ".archkeel.json").write_text(json.dumps(api), encoding="utf-8")
    result = core_target.read_contract(tmp_path.resolve(), core_binary)
    snapshot = tmp_path / "target.sqlite"
    identity = SnapshotIdentity("rev", "policy", "source")
    core_target.publish_target(snapshot, tmp_path, identity, result)
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        page.wait(f"{READY} && document.querySelector('details[data-holds]') !== null")
        text = page.evaluate("document.querySelector('details[data-holds]').textContent")
        assert "held until X9 obligation" in text, text
        assert "held until S8 signature conformity" in text, text
        assert "calls.fetch" in text, text
