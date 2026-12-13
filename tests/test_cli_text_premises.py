# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-764: a PASS that rests on a premise of the contract is never the bare word PASS."""

from __future__ import annotations

import json

import pytest
from test_cli_core_only_boundary import HEAD, frame
from test_cli_text_output import _run
from test_cli_text_output import environment as environment
from verification_literals import result

from archkeel.cli.core_frame import Status


def _reviewed() -> dict:
    document = json.loads(frame(Status.PASS))
    document["coverage"] = [
        dict(
            part=None,
            linked=True,
            producer=dict(name="fixture", version="1", code_digest="a" * 64),
            source_digest="b" * 64,
            roots=["src"],
            inputs=[],
            selected_files=[],
            states=None,
            gap_ids=[],
            snapshot=document["self_test"]["collect"]["request"]["snapshot"],
        )
    ]
    document["status"] = "CONDITIONAL_PASS"
    document["rules"]["R1"] = ["unused_public", "CONDITIONAL_PASS"]
    document["self_test"]["contract"]["rules"]["R1"] = "unused_public"
    review = {"revision": HEAD, "digest": "b" * 64, "approved_by": "reviewer"}
    user = {"kind": "external_user", "subject": "app.api:serve"}
    document["premises"] = {"R1": [{**user, "external_review": review}]}
    document["verification"] = result(
        "CONDITIONAL_PASS",
        {"CONDITIONAL_PASS": 1},
        revision={
            "git_head": HEAD,
            "dirty": False,
            "contract_revision": document["contract_revision"],
        },
        rules=[
            dict(
                id="R1",
                kind="unused_public",
                origin="declared",
                status="CONDITIONAL_PASS",
                rationale=None,
            )
        ],
        applied_premises=1,
        premises=[
            dict(
                user,
                rule="R1",
                premise_id=review["digest"],
                approved_by="reviewer",
                decided_by=None,
                authored_by=None,
            )
        ],
    )
    return document


def test_a_reviewed_external_user_is_conditional(capsys: pytest.CaptureFixture[str]) -> None:
    done, text = _run(_reviewed(), ["validate", "--text"], capsys)
    assert done == 0, text
    assert "CONDITIONAL PASS" in text
    assert "external_user: app.api:serve" in text
    assert "approved by reviewer" in text and "b" * 64 in text
    done, text = _run(json.loads(frame(Status.PASS)), ["validate", "--text"], capsys)
    assert text.splitlines()[0].startswith("validate: PASS -> exit 0 (")


@pytest.mark.parametrize(
    "change",
    ["absent", "plain", "other", "dirty", "stale", "foreign", "actor", "duplicate", "window"],
)
def test_a_claim_does_not_authorize_an_external_user(
    change: str, capsys: pytest.CaptureFixture[str]
) -> None:
    document = _reviewed()
    row = document["premises"]["R1"][0]
    published = document["verification"]
    if change == "absent":
        row.pop("external_review")
    elif change == "plain":
        document["status"] = document["rules"]["R1"][1] = "PASS"
        published["status"] = published["rules"][0]["status"] = "PASS"
        published["counts"].update(PASS=1, CONDITIONAL_PASS=0)
    elif change == "other":
        document["rules"]["R1"][0] = published["rules"][0]["kind"] = "complete_requires"
    elif change == "dirty":
        published["revision"]["dirty"] = True
    elif change == "stale":
        row["external_review"]["revision"] = "c" * 40
    elif change == "foreign":
        published["premises"][0]["subject"] = "app.api:other"
    elif change == "actor":
        published["premises"][0]["approved_by"] = "other"
    elif change == "duplicate":
        document["premises"]["R1"].append(
            dict(
                row,
                subject="app.api:other",
                external_review=dict(row["external_review"], digest="c" * 64),
            )
        )
        published["premises"].append(published["premises"][0].copy())
    elif change == "window":
        row["kind"] = "approved_window"
    done, _ = _run(document, ["validate", "--text"], capsys)
    assert done == 2
