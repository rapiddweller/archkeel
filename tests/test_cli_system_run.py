# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""`archkeel validate --system`: the parts of one contract tree, collected, joined and decided once.

The command is the request `system: true` of the core (D1): `--config` names the `archkeel.toml` of
any part and the core finds the other parts from the root. The CLI maps the outcome with its one
table: PASS 0, FAIL 1, UNKNOWN 3, and exit 2 for every run without a verdict (a refusal names the
part).
"""

from __future__ import annotations

import contextlib
import io
import json
import re
import shutil
from pathlib import Path
from typing import Any

import pytest
from corpus_support import commit_tree

from archkeel.cli import core_only
from archkeel.cli.core_evidence import call_lines

FIXTURES = Path(__file__).parents[1] / "fixtures"
ALPHA = "alpha/src/a/archkeel.toml"
NOT_MEASURED = (
    "Calls: NOT_MEASURED (the counts of one part do not state a system of several parts)."
)


def _repo(tmp_path: Path, name: str) -> Path:
    root = tmp_path / name
    shutil.copytree(FIXTURES / name, root)
    # The key `contract` is removed in 5.0; the sweep drops it. Until then the copy drops it.
    for config in root.rglob("archkeel.toml"):
        config.write_text(re.sub(r"^contract\s*=.*\n", "", config.read_text(), flags=re.M))
    commit_tree(root)
    return root


def _run(root: Path, binary: Path, mp: pytest.MonkeyPatch, *flags: str) -> tuple[int, str]:
    mp.setattr(core_only, "locate_core", lambda: binary)
    output = io.StringIO()
    with contextlib.redirect_stdout(output):
        code = core_only.run(["validate", "--system", "--root", str(root), *flags])
    return code, output.getvalue()


def _json(root: Path, binary: Path, mp: pytest.MonkeyPatch) -> tuple[int, dict[str, Any]]:
    code, text = _run(root, binary, mp, "--config", ALPHA, "--json")
    return code, json.loads(text)


def test_a_valid_system_passes_with_exit_0_and_names_the_parts(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = _repo(tmp_path, "U-two-parts")
    code, document = _json(root, release_core, monkeypatch)
    assert (code, document["status"], document["exit_code"]) == (0, "PASS", 0), document.get(
        "refusal"
    )
    frame = document["frame"]
    assert [row["part"] for row in frame["coverage"]] == ["alpha", "beta"]
    assert frame["measures_state"] == "NOT_MEASURED" and frame["measures"] is None
    code, text = _run(root, release_core, monkeypatch, "--config", ALPHA, "--text")
    assert code == 0 and text.splitlines()[0].startswith("validate: PASS -> exit 0")
    assert NOT_MEASURED in text.splitlines()


@pytest.mark.usefixtures("typescript_compiler")
def test_a_typescript_import_across_the_parts_holds_the_run_by_its_named_gap(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = _repo(tmp_path, "U-two-ts")
    code, document = _json(root, release_core, monkeypatch)
    assert (code, document["status"], document["exit_code"]) == (3, "UNKNOWN", 3)
    gaps = [g for g in document["frame"]["collection_gaps"] if g["kind"] == "source_resolution_gap"]
    assert gaps and gaps[0]["part"] == "beta" and "alpha/src/a/x.ts" in gaps[0]["reason"]


def test_a_cycle_that_exists_only_across_the_parts_exits_1(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = _repo(tmp_path, "U-two-parts")
    (root / "alpha/src/a/x.py").write_text("import b.y\n\n\ndef run():\n    return 1\n")
    alpha_node = root / "alpha/src/a/.archkeel.json"
    alpha = json.loads(alpha_node.read_text())
    alpha["requires"] = [
        {"component": "beta", "rationale": "Use it.", "through": [], "modules": ["b.y"]}
    ]
    alpha_node.write_text(json.dumps(alpha))
    beta_node = root / "beta/src/b/.archkeel.json"
    beta = json.loads(beta_node.read_text())
    beta["modules"] = ["b.y"]
    beta_node.write_text(json.dumps(beta))
    commit_tree(root)
    code, document = _json(root, release_core, monkeypatch)
    assert (code, document["status"]) == (1, "FAIL"), document
    assert document["frame"]["rules"]["CYCLES"][1] == "FAIL"


def test_a_part_without_its_configuration_holds_the_run_unknown_with_exit_3(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = _repo(tmp_path, "U-two-parts")
    (root / "beta/src/b/archkeel.toml").unlink()
    commit_tree(root)
    code, document = _json(root, release_core, monkeypatch)
    assert (code, document["status"]) == (3, "UNKNOWN"), document.get("refusal")
    rules = document["frame"]["rules"]
    assert rules["REQUIRES"][1] == "UNKNOWN" and rules["CYCLES"][1] == "UNKNOWN"


def test_a_failed_part_is_a_named_refusal_with_exit_2_and_its_id_in_the_text(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = _repo(tmp_path, "U-two-parts")
    (root / "beta/src/b/archkeel.toml").write_text("[scan]\nroots_typo = []\n")
    commit_tree(root)
    code, document = _json(root, release_core, monkeypatch)
    assert code == 2 and document["status"] is None
    assert document["refusal"]["kind"] == "collection_refused"
    assert "system: part beta" in document["refusal"]["message"].replace(
        "collect: unsupported: ", ""
    )
    code, text = _run(root, release_core, monkeypatch, "--config", ALPHA, "--text")
    lines = text.splitlines()
    assert code == 2 and lines[0].startswith("validate: REFUSED -> exit 2")
    assert "part beta" in lines[1]


def test_a_tree_without_a_part_is_a_named_refusal_with_exit_2(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """The guarantee of the old gate: a system result with no parts proves nothing."""
    root = _repo(tmp_path, "U-two-parts")
    for config in root.rglob("archkeel.toml"):
        config.unlink()
    (root / "archkeel.toml").write_text("[scan]\n")
    commit_tree(root)
    code, text = _run(root, release_core, monkeypatch, "--config", "archkeel.toml", "--json")
    refusal = json.loads(text)["refusal"]
    assert code == 2 and "holds no part" in refusal["message"], refusal


def test_a_malformed_system_frame_is_refused_by_the_reader(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """The guarantee of the old gate: a frame that is no completed verification is no verdict."""
    root = _repo(tmp_path, "U-two-parts")
    frame = {"protocol": "archkeel-core-frame-2", "mode": "verification", "status": "MAYBE"}
    binary = tmp_path / "core"
    binary.write_text(f"#!/bin/sh\ncat <<'EOF'\n{json.dumps(frame)}\nEOF\n")
    binary.chmod(0o755)
    code, text = _run(root, binary, monkeypatch, "--config", ALPHA, "--json")
    document = json.loads(text)
    assert code == 2 and document.get("status") is None and document["refusal"], document


@pytest.mark.parametrize("option", ["--part-of", "--system-href"])
def test_the_options_of_the_retired_system_document_are_refused(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, option: str
) -> None:
    """Not claimed: a page that names its system and links to it. The system document is retired,
    so `--part-of` and `--system-href` are unknown options, and no file is written."""
    root = _repo(tmp_path, "U-two-parts")
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    output = io.StringIO()
    target = tmp_path / "r.html"
    with contextlib.redirect_stdout(output):
        code = core_only.run(
            ["report", "--system", "--root", str(root), "--config", ALPHA, "--output", str(target),
             option, "x", "--json"]
        )  # fmt: skip
    refusal = json.loads(output.getvalue())["refusal"]
    assert code == 2 and refusal["kind"] == "invalid_input" and option in refusal["message"]
    assert not target.exists()


def test_the_not_measured_line_is_printed_only_when_the_state_says_so() -> None:
    counts = {
        "calls_total": 10,
        "calls_resolved": 5,
        "calls_partial": 0,
        "calls_builtin": 0,
        "calls_external": 0,
        "calls_unresolved": 5,
    }
    assert call_lines(None, "NOT_MEASURED") == [NOT_MEASURED]
    assert call_lines(counts, "NOT_MEASURED") == [NOT_MEASURED]
    assert call_lines(None, None) == []  # absent counts alone say nothing
    assert call_lines(counts, None)[0].startswith("Calls: 5 of 10 resolved")
