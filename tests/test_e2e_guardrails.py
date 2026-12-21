# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Refusal and manual-authorization guardrails of the v6 workflow."""

from __future__ import annotations

import json

import pytest
from test_e2e_workflow import (
    SCAN,
    Shop,
    install,  # noqa: F401
    post_edit,
    repository,  # noqa: F401
)


def test_a_stale_revision_is_refused_and_writes_nothing(
    repository: Shop,  # noqa: F811
) -> None:
    shop, root = repository, repository.root
    shop.edit("none", {"op": "init_contract", "id": "app", "responsibilities": ["x"]})
    first = shop.revision()
    edit = {"op": "add_responsibility", "component": "app", "text": "One."}
    assert shop.edit(first, edit)[0] == 0
    current = shop.revision()
    written = (root / ".archkeel.json").read_bytes()

    # Step 10a: an edit from an old revision writes nothing, over the CLI and over Studio.
    edit = {"op": "add_responsibility", "component": "app", "text": "Two."}
    code, stale = shop.edit(first, edit)
    assert (code, stale["outcome"], stale["cause"], stale["revision"]) == (
        1,
        "refused",
        "stale",
        current,
    )
    with shop.studio("--target") as client:
        answer = post_edit(client, first, edit)
    assert (answer["outcome"], answer["cause"], answer["revision"]) == ("refused", "stale", current)
    assert (root / ".archkeel.json").read_bytes() == written


# The stable words of the refusal of each retired form. Not one exact sentence: the Legacy wording
# is the product text. Each form has its own name; all name the year of removal and the action.
RETIRED = {
    "marker-5 node": (
        ".archkeel.json",
        json.dumps({"schema": "archkeel-contract-5", "id": "app", "responsibilities": ["x"]}),
        ("RETIRED FORMAT", "archkeel-contract-5", "5.0", "migration-4-to-5.md#7-"),
    ),
    "flat file": (
        ".archkeel.json",
        json.dumps({"schema_version": "3.26.0", "components": [], "rules": []}),
        ("RETIRED FORMAT", "flat contract", "5.0", "migration-4-to-5.md#7-"),
    ),
    "contract key": (
        "archkeel.toml",
        SCAN + 'contract = "arch.json"\n',
        ("RETIRED FORMAT", "scan.contract", "removed"),
    ),
    "json system document": (
        "archkeel.toml",
        json.dumps({"parts": []}),
        ("RETIRED FORMAT", "JSON system document", "5.0", "migration-4-to-5.md#7-"),
    ),
}


@pytest.mark.parametrize("form", sorted(RETIRED))
def test_a_retired_contract_format_is_refused_by_its_name(
    repository: Shop,  # noqa: F811
    form: str,
) -> None:
    """Step 10b: each retired form gets its own named refusal and nothing is written."""
    shop, root = repository, repository.root
    shop.edit("none", {"op": "init_contract", "id": "app", "responsibilities": ["x"]})
    name, text, words = RETIRED[form]
    (root / name).write_text(text, encoding="utf-8")
    before = {p.name: p.read_bytes() for p in root.glob("*") if p.is_file()}
    code, out, err = shop.run("validate", "--root", str(root), "--text")
    refusal = out + err
    assert code == 2, refusal
    for word in words:
        assert word in refusal, (form, word, refusal)
    if name == ".archkeel.json":
        code, answer = shop.edit(
            "x", {"op": "add_responsibility", "component": "app", "text": "Y."}
        )
        assert (code, answer["authorized"]) == (1, False), answer
        assert "RETIRED FORMAT" in str(answer["message"]), answer
    assert {p.name: p.read_bytes() for p in root.glob("*") if p.is_file()} == before


def test_the_authorization_step_is_manual() -> None:
    pytest.skip(
        "MANUAL (step 8). The Writer, Studio and MCP write draft intent: authorized=false. "
        "No local command authorizes a revision: authorization is the protected Git review of the "
        "revision (AD-3405, S4). A person does this: "
        "1. git switch -c review/<topic>; git add -A; git commit -m '<topic>'; git push -u origin "
        "review/<topic>. 2. gh pr create --base <protected branch>. "
        "3. A reviewer who is not the author approves the pull request; the protected branch needs "
        "that review. 4. Merge. 5. Run `archkeel validate` on the protected branch. "
        "The test does not approve, merge or set decided_by."
    )
