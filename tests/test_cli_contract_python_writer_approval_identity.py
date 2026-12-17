# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""An approval names ONE write, across revisions of the code (AD-2471, owner decision 2026-12-08).

The anchor of a `python_writer` window binds the qualified name of the item that holds the write,
the digest of that whole item (the module for a write at the module level) and the normalised
statement, without a position. A change anywhere in the item ends the approval; a restored,
byte-identical item holds it again; an edit in another item or another file does not touch it. Two
writes of one item that read the same are AMBIGUOUS: no approval applies to either
(`ambiguous_operation`). A position or an ordinal never resolves the ambiguity. An approval that
would apply shows as `human_authorization_missing` (a fixture has no trusted human evidence, so
none is applied); an approval that cannot apply shows another reason or none.

Each case commits revisions in one repository and runs the real core on each.
"""

from __future__ import annotations

import contextlib
import hashlib
import io
import json
import subprocess
from pathlib import Path

import pytest
from test_cli_contract_python_own_state_writes import GIT

from archkeel.cli import core_only

HEAD = "from app import service\n"
WRITE = "service.VALUE = 2\n"
OTHER = "service.OTHER = 3\n"


class Repository:
    def __init__(self, root: Path, binary: Path) -> None:
        self.root, self.binary = root, binary
        self.contract: dict = {
            "schema": "archkeel-contract-6",
            "id": "app",
            "responsibilities": ["Own it."],
        }

    def revise(self, client: str, extra: dict[str, str] | None = None) -> list[dict]:
        """Commit a revision of `client.py` and return its `python_writer` windows."""
        tree = {
            "src/app/__init__.py": "",
            "src/app/service.py": "VALUE = 1\nOTHER = 1\n",
            "src/app/client.py": client,
            "archkeel.toml": '[scan]\nlanguage = "python"\nroots = ["src"]\nnamespace = "app"\n'
            'python = "3.12"\n',
            "pyproject.toml": '[project]\nrequires-python = ">=3.11"\n',
            ".archkeel.json": json.dumps(self.contract),
            **(extra or {}),
        }
        for name, text in tree.items():
            (self.root / name).parent.mkdir(parents=True, exist_ok=True)
            (self.root / name).write_text(text)
        steps = (["init", "-q"], ["add", "-A"], ["commit", "-qm", "revision", "--allow-empty"])
        for step in steps if not (self.root / ".git").exists() else steps[1:]:
            subprocess.run(["git", "-C", str(self.root), *step], check=True, env=GIT)
        with pytest.MonkeyPatch.context() as patch:
            patch.setattr(core_only, "locate_core", lambda: self.binary)
            output = io.StringIO()
            with contextlib.redirect_stdout(output):
                core_only.run(["validate", "--root", str(self.root), "--json"])
        frame = json.loads(output.getvalue())["frame"]
        rows = frame["windows"].get("WINDOWS-ACCEPTED", [])
        return [row for row in rows if row.get("window_kind") == "python_writer"]

    def approve(self, window: dict) -> None:
        """Declare an approval pattern for the window, as the contract owner would."""
        site = window["runtime_site"]
        pattern = {
            "id": f"REVIEW-{len(self.contract.get('declarations', {}).get('window_patterns', []))}",
            "premise_id": "P-WRITER",
            "window_kind": "python_writer",
            "site": {key: site[key] for key in ("path", "caller", "witness")},
            "decided_by": "architect",
            "authored_by": "agent",
            "approved_by": "fixture reviewer",
            "rationale": "Accept this operation only.",
        }
        encoded = json.dumps(pattern, sort_keys=True, separators=(",", ":"), ensure_ascii=False)
        pattern["entry_digest"] = hashlib.sha256(encoded.encode()).hexdigest()
        declarations = self.contract.setdefault("declarations", {})
        declarations.setdefault("window_patterns", []).append(pattern)


def reasons(window: dict) -> list[str]:
    return [row["reason"] for row in window.get("rejected_approvals", [])]


@pytest.fixture
def repository(tmp_path: Path, release_core: Path) -> Repository:
    return Repository(tmp_path / "repo", release_core)


def revision_a(repository: Repository) -> dict:
    [window] = repository.revise(HEAD + WRITE)
    assert reasons(window) == [], window
    repository.approve(window)
    [window] = repository.revise(HEAD + WRITE)
    assert reasons(window) == ["human_authorization_missing"], window
    return window


def flagged(window: dict) -> bool:
    return bool(window["runtime_site"].get("ambiguous"))


def test_revision_b_two_identical_writes_are_reported_ambiguous_and_take_no_approval(
    repository: Repository,
) -> None:
    revision_a(repository)
    windows = repository.revise(HEAD + WRITE + WRITE)
    assert len(windows) == 2
    # The item changed: the approval of revision A names another item text and applies to neither.
    assert [reasons(window) for window in windows] == [[], []], windows
    assert [flagged(window) for window in windows] == [True, True], windows


def test_an_approval_of_one_of_two_identical_writes_is_refused_for_both(
    repository: Repository,
) -> None:
    first, _ = repository.revise(HEAD + WRITE + WRITE)
    repository.approve(first)
    windows = repository.revise(HEAD + WRITE + WRITE)
    assert [reasons(window) for window in windows] == [["ambiguous_operation"]] * 2, windows


def test_an_identical_write_below_other_code_is_ambiguous_too(repository: Repository) -> None:
    windows = repository.revise(HEAD + OTHER + WRITE + WRITE)
    ambiguous = [window for window in windows if flagged(window)]
    assert len(ambiguous) == 2 and len(windows) == 3, windows
    [other] = [window for window in windows if not flagged(window)]
    assert other["line"] == 2, other


def test_revision_c_a_restored_item_revalidates_the_approval(repository: Repository) -> None:
    revision_a(repository)
    twice = repository.revise(HEAD + WRITE + WRITE)
    assert [reasons(window) for window in twice] == [[], []]
    restored = repository.revise(HEAD + WRITE)
    assert [reasons(window) for window in restored] == [["human_authorization_missing"]], restored


def test_revision_c_a_removal_that_leaves_another_item_text_does_not_transfer(
    repository: Repository,
) -> None:
    revision_a(repository)
    repository.revise(HEAD + WRITE + WRITE)
    [window] = repository.revise(HEAD + WRITE + "x = 1\n")
    assert reasons(window) == [], window


def test_reordering_does_not_move_the_approval_to_another_write(repository: Repository) -> None:
    first = next(w for w in repository.revise(HEAD + WRITE + OTHER) if w["line"] == 2)
    repository.approve(first)
    windows = repository.revise(HEAD + OTHER + WRITE)
    assert [reasons(window) for window in windows] == [[], []], windows


def test_an_edit_in_another_file_keeps_the_approval(repository: Repository) -> None:
    revision_a(repository)
    [window] = repository.revise(HEAD + WRITE, {"src/app/service.py": "VALUE = 1\nOTHER = 9\n"})
    assert reasons(window) == ["human_authorization_missing"], window


FUNCTION = HEAD + "\n\ndef go():\n    service.VALUE = 2\n"


def test_an_edit_outside_the_item_keeps_the_approval_of_a_write_in_a_function(
    repository: Repository,
) -> None:
    [window] = repository.revise(FUNCTION)
    repository.approve(window)
    noise = HEAD + "import os\nx = os.sep\n\n\ndef go():\n    service.VALUE = 2\n\n\ny = 2\n"
    [window] = repository.revise(noise)
    assert reasons(window) == ["human_authorization_missing"], window


def test_an_edit_inside_the_item_ends_the_approval(repository: Repository) -> None:
    [window] = repository.revise(FUNCTION)
    repository.approve(window)
    changed = HEAD + "\n\ndef go():\n    x = 1\n    service.VALUE = 2\n"
    [window] = repository.revise(changed)
    assert reasons(window) == [], window


def test_the_same_write_in_another_item_is_no_match(repository: Repository) -> None:
    revision_a(repository)
    [window] = repository.revise(FUNCTION)
    assert reasons(window) == [], window
