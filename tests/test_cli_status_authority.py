# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The shell and Explorer read status words from the core."""

import json
import shutil
import subprocess
from pathlib import Path

import pytest

from archkeel.cli import core_schema
from archkeel.cli.core_frame import RuleStatus, Status
from archkeel.cli.core_json import CoreError
from archkeel.cli.core_schema import frame_variants
from tools import report_gallery, report_product


def test_shell_statuses_match_the_core_schema() -> None:
    assert {status.value for status in Status} == set(frame_variants("Status"))
    assert {status.value for status in RuleStatus} == set(frame_variants("RuleVerdict"))
    with pytest.raises(ValueError):
        Status("NOT_A_VERDICT")
    with pytest.raises(ValueError):
        RuleStatus("NOT_A_VERDICT")


@pytest.mark.parametrize("variants", [[], [{"const": ""}], [{"const": "X"}, {"const": "X"}], [{}]])
def test_shell_rejects_malformed_schema_variants(monkeypatch, variants) -> None:
    schema = {"$defs": {"Status": {"oneOf": variants}}}
    monkeypatch.setattr(core_schema, "_schema", lambda _: schema)
    with pytest.raises(CoreError):
        frame_variants("Status")


def test_explorer_reads_status_words_from_the_page() -> None:
    node = shutil.which("node")
    if node is None:
        pytest.skip("Node is required for the Explorer")
    script = Path(__file__).resolve().parents[1] / (
        "native/report/assets/explorer/report-graph-protocol.js"
    )
    words = {"PASS": "ok", "CONDITIONAL_PASS": "conditional", "FAIL": "bad", "UNKNOWN": "open"}
    program = """
const vm = require("node:vm");
const document = { getElementById: () => ({ textContent: process.argv[2] }) };
const context = { document };
vm.runInNewContext(require("node:fs").readFileSync(process.argv[1], "utf8"), context);
const graph = context.ArchkeelGraphProtocol;
if (graph.AssessmentStatus.FAIL !== "bad" || !graph.isAssessmentStatus("open")
    || graph.isAssessmentStatus("FAIL") || graph.isAssessmentStatus("conditional")) process.exit(1);
"""
    subprocess.run(
        [node, "-e", program, str(script), json.dumps({"status_words": words})],
        check=True,
        capture_output=True,
        text=True,
        timeout=30,
    )
    for malformed in ({}, {"PASS": "ok", "FAIL": "ok", "UNKNOWN": "open"}):
        result = subprocess.run(
            [node, "-e", program, str(script), json.dumps({"status_words": malformed})],
            capture_output=True,
            text=True,
            timeout=30,
        )
        assert result.returncode != 0
        assert "Invalid assessment status words" in result.stderr


def test_gallery_counts_a_conditional_pass_separately() -> None:
    envelope = {
        "status": Status.CONDITIONAL_PASS,
        "exit_code": 0,
        "frame": {
            "status": Status.CONDITIONAL_PASS,
            "rules": {"R": ["rule", RuleStatus.CONDITIONAL_PASS]},
        },
    }
    summary = report_gallery.summarize(envelope)
    assert summary["counts"][Status.CONDITIONAL_PASS] == 1
    assert summary["counts"][Status.PASS] == 0
    result = report_product.frame_result(envelope)
    assert result is not None
    assert result.status == Status.CONDITIONAL_PASS
