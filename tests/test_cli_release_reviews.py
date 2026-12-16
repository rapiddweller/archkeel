# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A joined review binds each part to the same clean checkout and declaration."""

import json

import pytest
from test_cli_core_only_boundary import HEAD
from test_cli_release_system import check, conditional_result
from test_cli_release_system import evidence as evidence

from archkeel.exchange.core_frame import CoreError, Status, read_frame


@pytest.mark.parametrize(
    "change",
    [
        "approved",
        "absent",
        "external",
        "wrong_rule",
        "verification",
        "revision",
        "contract_node",
        "unlinked",
        "other_contract",
        "other_commit",
    ],
)
def test_system_binds_the_conditional_rule_and_every_marker(evidence, change):
    result = evidence[2]
    base = result["frame"]
    conditional_result(result)
    if change == "unlinked":
        base["coverage"][1]["linked"] = False
    elif change == "other_contract":
        base["self_test"]["parts"][0]["collect"]["contract_files"] = {}
    elif change == "other_commit":
        base["self_test"]["parts"][0]["collect"]["request"]["snapshot"]["git_head"] = "c" * 40
    elif change == "absent":
        del base["premises"]
    elif change == "external":
        base["premises"]["one"].append({"kind": "external", "subject": "client"})
    elif change == "wrong_rule":
        base["premises"] = {"two": base["premises"]["one"]}
    elif change == "verification":
        base["verification"]["rules"][0]["status"] = "PASS"
    elif change == "revision":
        base["verification"]["revision"]["contract_revision"] = "e" * 64
    elif change == "contract_node":
        del base["self_test"]["collect"]["contract_files"]["one/.archkeel.json"]
    assert (check(evidence) == []) is (change == "approved")


@pytest.mark.parametrize("change", ["dirty", "unbound", "missing_part", "missing_root"])
def test_shell_rejects_an_unbound_joined_window_review(evidence, change):
    result = evidence[2]
    conditional_result(result)
    frame = result["frame"]
    revision = frame["verification"]["revision"]
    collect = frame["self_test"]["collect"]
    other = frame["self_test"]["parts"][0]["collect"]

    def read():
        return read_frame(
            json.dumps({"frame": frame}).encode(), None, scan=True, require_protocol=True
        )

    assert read().status == Status.CONDITIONAL_PASS
    if change == "dirty":
        revision["dirty"] = True
    elif change == "unbound":
        revision["git_head"] = collect["request"]["snapshot"]["git_head"] = ""
        other["request"]["snapshot"]["git_head"] = ""
    elif change == "missing_part":
        frame["coverage"].pop()
    else:
        del collect["contract_files"][".archkeel.json"]
        del other["contract_files"][".archkeel.json"]
        frame["contract_digest"] = None
    with pytest.raises(CoreError):
        read()


@pytest.mark.parametrize(
    "change",
    [
        "approved",
        "snapshot",
        "detached",
        "files",
        "missing",
        "foreign",
        "digest",
        "both",
        "undeclared",
    ],
)
def test_release_binds_external_user_to_every_part(change, evidence):
    envelope = evidence[2]
    conditional_result(envelope)
    base = envelope["frame"]
    test = base["self_test"]
    other = test["parts"][0]["collect"]
    user = dict(
        kind="external_user",
        subject="pyapp.a:Other" if change == "undeclared" else "pyapp.a:Widget",
    )
    digest = "b37fd28234b8c2b1354f308b68770fb26846f80ef79043a88efbb52d53ad3b19"
    review = dict(digest=digest, approved_by="reviewer", revision=HEAD)
    base["premises"] = {"one": [dict(user, external_review=review)]}
    base["verification"]["premises"] = [
        dict(
            user,
            rule="one",
            premise_id=digest,
            approved_by="reviewer",
            authored_by=None,
            decided_by=None,
        )
    ]
    if change == "digest":
        base["verification"]["premises"][0]["premise_id"] = "0" * 64
    elif change == "both":
        review["digest"] = base["verification"]["premises"][0]["premise_id"] = "0" * 64
    elif change == "snapshot":
        other["request"]["snapshot"]["git_head"] = "f" * 40
    elif change == "detached":
        base["coverage"][1]["linked"] = False
    elif change == "files":
        other["contract_files"]["one/.archkeel.json"] = "0" * 64
    elif change == "missing":
        test["parts"] = []
    elif change == "foreign":
        base["coverage"][1]["snapshot"] = dict(other["request"]["snapshot"], root="/other")
    assert (check(evidence) == []) is (change == "approved")
