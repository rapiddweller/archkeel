# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The words of a refusal of the core and of its collector, read in one place (AD-735).

`_RefusedPart` is the closed set of parts that the Rust collector refuses by name; a test reads the
Rust sources, so a new part cannot reach the user without a word and a fix. `CoreExit` names the
exit codes of the core in one module. The typed refusal `parse_work_limit` has its own kind.
"""

import errno
import json
import subprocess
import sys
from pathlib import Path

import pytest
from contract_projects import project

from archkeel.cli import core_only
from archkeel.delivery.words import _refused_part, _RefusedPart, fix_for
from archkeel.exchange import core_schema
from archkeel.exchange import scan as scan_request
from archkeel.exchange.core_frame import CoreError, Gap, GapKind
from archkeel.exchange.core_frame_gaps import _core_gaps


def test_a_removed_stale_window_approval_gap_is_refused() -> None:
    row = {"kind": "window.approval_stale", "subject": "R", "reason": "stale"}
    with pytest.raises(CoreError, match="unknown word"):
        _core_gaps({"gaps": [row]}, {"R": "stale"}, {})


def test_an_unknown_gap_kind_is_refused() -> None:
    row = {"kind": "unknown.kind", "subject": "R", "reason": "unknown"}
    with pytest.raises(CoreError, match="unknown word"):
        _core_gaps({"gaps": [row]}, {"R": "unknown"}, {})


@pytest.mark.parametrize("kind", ["unused_public_undecided", "unused_public_missing_item"])
def test_a_kind_that_the_core_produces_is_read_without_renaming(kind: str) -> None:
    row = {"kind": kind, "subject": "R", "reason": "reason"}
    [gap] = _core_gaps({"gaps": [row]}, {"R": "reason"}, {})
    assert str(gap.kind) == kind


def test_mixed_system_gaps_keep_their_parts() -> None:
    rows = [
        {"kind": "other", "subject": "R", "reason": "rule gap"},
        {
            "kind": "contract_refused",
            "subject": "the whole contract",
            "reason": "bad",
            "part": "one",
        },
        {
            "kind": "contract_refused",
            "subject": "the whole contract",
            "reason": "bad",
            "part": "two",
        },
    ]
    gaps = _core_gaps({"gaps": rows}, {"R": "rule gap"}, {"one": "bad", "two": "bad"})
    assert [gap.part for gap in gaps] == [None, "one", "two"]
    with pytest.raises(CoreError):
        _core_gaps({"gaps": rows[:-1]}, {"R": "rule gap"}, {"one": "bad", "two": "bad"})


def test_the_shell_gap_words_equal_the_core_schema() -> None:
    assert {kind.value for kind in GapKind} == set(core_schema.frame_variants("GapKind"))


@pytest.mark.parametrize("difference", ["missing", "extra"])
@pytest.mark.parametrize("vocabulary", ["GapKind", "Conformity"])
def test_a_mismatched_frame_vocabulary_is_refused_at_load(vocabulary: str, difference: str) -> None:
    script = """
import sys
from archkeel.exchange import core_schema
read = core_schema.frame_variants
vocabulary, difference = sys.argv[1:]
words = read(vocabulary)
changed = words[:-1] if difference == "missing" else (*words, "UNKNOWN_TO_SHELL")
core_schema.frame_variants = lambda name: changed if name == vocabulary else read(name)
from archkeel.exchange import core_frame
"""
    done = subprocess.run(
        [sys.executable, "-c", script, vocabulary, difference],
        capture_output=True,
        text=True,
        check=False,
    )
    assert done.returncode != 0
    expected = "gap kinds" if vocabulary == "GapKind" else "verdict words"
    assert f"the frame schema and the shell {expected} differ" in done.stderr


@pytest.mark.parametrize("words", [[], ["other", "other"], [""], [3]])
def test_an_invalid_gap_schema_vocabulary_is_refused(
    monkeypatch: pytest.MonkeyPatch, words: list[object]
) -> None:
    monkeypatch.setattr(core_schema, "_schema", lambda _: {"$defs": {"GapKind": {"enum": words}}})
    with pytest.raises(CoreError):
        core_schema.frame_variants("GapKind")


@pytest.mark.parametrize(
    ("message", "part"),
    [
        ("config: cannot read archkeel.toml", _RefusedPart.CONFIG),
        ("Root: not a Git work tree", _RefusedPart.ROOT),
        ("git head: the shell names the commit a, and HEAD is b", _RefusedPart.GIT_HEAD),
        ("scan: test exclusion is not supported", _RefusedPart.SCAN),
        ("work budget: more than 5 files", _RefusedPart.WORK_BUDGET),
        ("a message without a part", None),
        ("unknownpart: why", None),
    ],
)
def test_the_part_of_a_refusal_is_read_in_one_place(
    message: str, part: _RefusedPart | None
) -> None:
    assert _refused_part(message) is part


@pytest.mark.parametrize(
    ("message", "start"),
    [
        ("config: cannot read archkeel.toml", "create archkeel.toml"),
        ("root: not a Git work tree", "run inside a Git work tree"),
        ("contract: missing", "check that the root node `.archkeel.json` exists"),
        ("system: bad part", "check the part configurations"),
        ("git head: moved", "read the problem above"),
        ("collector: file or folder not found", "check the path and run again."),
        ("dirty: permission denied", "check the permissions"),
        # Not claimed: a hint for an installed Rust or TypeScript worker. The workers are linked
        # into the one executable (0be594a8c), so a permission error falls to the generic hint.
        ("Rust worker: permission denied", "check the permissions of that path"),
    ],
)
def test_each_refused_part_keeps_its_fix(message: str, start: str) -> None:
    fix = fix_for("collection_refused", message)
    assert fix is not None and fix.startswith(start), fix


def test_a_parse_work_refusal_of_the_core_has_its_own_kind_and_fix(
    tmp_path: Path, capsys: pytest.CaptureFixture[str], monkeypatch: pytest.MonkeyPatch
) -> None:
    def refused(*_: object, **_kw) -> tuple[bytes, int]:
        gap = Gap(GapKind.PARSE_WORK_LIMIT, "src/deep.ts", "too deep")
        raise CoreError("the core refused the request (exit 2): too deep", gap=gap)

    project(tmp_path, "python", {"src/app/__init__.py": ""}, rules=[])
    monkeypatch.setattr(core_only, "locate_core", lambda: tmp_path / "archkeel-core")
    monkeypatch.setattr(scan_request, "exchange", refused)
    code = core_only.run(["validate", "--root", str(tmp_path), "--json"])
    document = json.loads(capsys.readouterr().out)
    assert code == 2 and document["refusal"]["kind"] == "parse_work_limit"
    assert "src/deep.ts: too deep" in document["refusal"]["message"]
    core_only.run(["validate", "--root", str(tmp_path), "--text"])
    assert capsys.readouterr().out.splitlines()[-1] == (
        "Fix: the file is larger or deeper than the scan reads; split it, or leave it out of "
        "the scan roots."
    )


def test_a_refusal_prints_the_paths_that_the_core_gives(
    tmp_path: Path, capsys: pytest.CaptureFixture[str], monkeypatch: pytest.MonkeyPatch
) -> None:
    """A refusal that names two files shows both (pydantic scan: the duplicate record id)."""
    message = (
        "collect: unsupported: collector: admission refuses the reply of the collector: "
        "duplicate source record id: a/vendor/httpx2/x.py, b/vendor/httpx2/x.py"
    )

    def refused(*_: object, **_kw) -> tuple[bytes, int]:
        raise CoreError(message)

    project(tmp_path, "python", {"src/app/__init__.py": ""}, rules=[])
    monkeypatch.setattr(core_only, "locate_core", lambda: tmp_path / "archkeel-core")
    monkeypatch.setattr(scan_request, "exchange", refused)
    core_only.run(["validate", "--root", str(tmp_path), "--text"])
    shown = capsys.readouterr().out
    assert "a/vendor/httpx2/x.py" in shown and "b/vendor/httpx2/x.py" in shown, shown
    core_only.run(["validate", "--root", str(tmp_path), "--json"])
    assert "b/vendor/httpx2/x.py" in capsys.readouterr().out


def test_a_repository_without_a_commit_has_a_fix_that_says_what_to_do() -> None:
    message = (
        "git head: this Git repository has no commit yet (HEAD names refs/heads/main, which no "
        "commit made); commit once, or run with --root on a folder"
    )
    assert _refused_part(message) is _RefusedPart.GIT_HEAD


@pytest.mark.parametrize(
    ("message", "start"),
    [
        ("config: cannot read archkeel.toml", "create archkeel.toml"),
        (
            "config: cannot read archkeel.toml: no deterministic single-language project found",
            "select",
        ),
        ("config: ambiguous project layout (rust, python)", "select"),
        ("config: scan TypeScript config is not a file: tsconfig.json", "create that file"),
        ("config: scan contract is not a file: c.json", "create that file"),
        ("config: scan root is not a directory or file: lib", "create that folder"),
        ("config: scan.roots must be a non-empty list", "correct that key"),
        # A 4.x configuration: `archkeel init` replaces no file, so it cannot be the fix.
        (
            "config: RETIRED FORMAT: scan.contract was removed; removed in 5.0: delete the key",
            "delete that retired key from [scan]",
        ),
    ],
)
def test_a_config_refusal_names_the_fix_of_its_cause(message: str, start: str) -> None:
    """#1708: an existing configuration that names a missing tsconfig was told to create
    archkeel.toml."""
    fix = fix_for("collection_refused", message)
    assert fix is not None and fix.startswith(start), fix


def test_studio_port_conflict_names_the_port_option(
    monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    def occupied(*_: object) -> None:
        raise OSError(errno.EADDRINUSE, "busy")

    monkeypatch.setattr(core_only, "_explore", occupied)
    assert core_only.run(["studio", "--port", "39885", "--text"]) == 2
    assert "--port" in capsys.readouterr().out
