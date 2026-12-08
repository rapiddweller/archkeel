# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The text of a run is for a person: header with exit code and reason, grouped causes, plain words.

UX issues #1317 (default output), #1318 (structure), #1319 (vocabulary), #1320 (exit table).
"""

import json
import re
import subprocess
from collections.abc import Callable
from pathlib import Path

import pytest
from test_cli_core_only_boundary import HEAD, frame
from v6_projects import project as v6_project
from v6_tree import node
from verification_literals import finding, gap, place, result, unknown

from archkeel.cli import core_exit, core_only
from archkeel.cli.core_frame import GapKind, Status, _UnknownKind


@pytest.fixture(autouse=True)
def environment(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    monkeypatch.chdir(tmp_path)
    (tmp_path / "archkeel.toml").write_text("[scan]\n")
    (tmp_path / ".archkeel.json").write_bytes(b"contract")
    monkeypatch.setattr(core_only, "identity", lambda _: (HEAD, False))
    monkeypatch.setattr(core_only, "locate_core", lambda: Path("core"))


def _run(document: dict, argv: list[str], capsys: pytest.CaptureFixture[str]) -> tuple[int, str]:
    """Run one command line against a planted frame; the core exits 3 when the frame names parts."""
    names_parts = bool(document["gaps"] or document["unsupported"]["rules"])
    code = 3 if names_parts else 0
    with pytest.MonkeyPatch.context() as patch:
        patch.setattr(
            core_only, "exchange", lambda *_, **__: (json.dumps({"frame": document}).encode(), code)
        )
        done = core_only.run(argv)
    return done, capsys.readouterr().out


def test_a_retired_declaration_verdict_is_refused(capsys: pytest.CaptureFixture[str]) -> None:
    document = json.loads(frame(Status.PASS))
    document["rules"]["ALLOW"] = ["allowed_dependency", "DECLARATION"]
    done, _ = _run(document, ["validate", "--text", "--all"], capsys)
    assert done == 2


def _matrix() -> list[tuple[str, dict, list[str], int, str]]:
    """(name, frame, argv, exit code, text that the reason must contain)."""
    cases = []
    for status, code, reason in (
        (Status.PASS, 0, "PASS 1"),
        (Status.FAIL, 1, "FAIL 1"),
        (Status.UNKNOWN, 2, "UNKNOWN 1"),
    ):
        cases.append((f"plain-{status}", json.loads(frame(status)), ["validate"], code, reason))
    return cases


NAMES = [
    "plain-PASS",
    "plain-FAIL",
    "plain-UNKNOWN",
]


@pytest.mark.parametrize("name", NAMES)
def test_the_header_word_is_the_meaning_of_the_exit_code(
    name: str, capsys: pytest.CaptureFixture[str]
) -> None:
    """#1320: one exit table. The printed word, the code and the process exit agree."""
    _, document, argv, expected, reason = next(case for case in _matrix() if case[0] == name)
    done, text = _run(document, [*argv, "--text"], capsys)
    first = text.splitlines()[0]
    # AD-776: the header ends with the root and the configuration of the run.
    match = re.fullmatch(
        r"validate: (PASS|FAIL|UNKNOWN) -> exit (\d) \((.+)\) · root \S+ · config \S+", first
    )
    assert match, text
    assert done == expected == int(match[2])
    assert match[1] == core_exit.word_of(expected) == core_exit.EXIT_TABLE[expected][0]
    assert reason in match[3]


def test_a_frame_that_plants_the_retired_refused_collect_part_is_refused_by_name(
    capsys: pytest.CaptureFixture[str],
) -> None:
    """The core never writes `self_test.collect.refused` (the schema holds the request form only):
    a frame that carries it is no frame, and it never reads as a refused scan."""
    document = json.loads(frame(Status.PASS))
    document["self_test"]["collect"] = {"refused": "fixture refused"}
    done, text = _run(document, ["validate", "--json"], capsys)
    refusal = json.loads(text)["refusal"]
    assert done == 2 and refusal["kind"] != "collection_refused"
    assert "frame" in refusal["message"]


def test_a_refused_scan_exits_2_and_names_the_root_and_the_configuration(
    capsys: pytest.CaptureFixture[str],
) -> None:
    """#1320: a scan that did not run exits 2. AD-776: its header names the root and the config."""
    plain, text = _refused_scan(
        "collect: unsupported: config: gone", ["validate", "--text"], capsys
    )
    assert plain == 2
    assert text.splitlines()[0] == "validate: REFUSED -> exit 2 · root . · config archkeel.toml"


def _refused_scan(
    reason: str, argv: list[str], capsys: pytest.CaptureFixture[str]
) -> tuple[int, str]:
    """Run one command line against the frame of a scan that the core refused."""
    frame_ = {
        "protocol": "archkeel-core-frame-2",
        "engine": "archkeel-core " + "a" * 64,
        "mode": "verification",
        "outcome": "refused",
        "reason": reason,
        "refusal_kind": "unsupported",
    }
    with pytest.MonkeyPatch.context() as patch:
        patch.setattr(
            core_only, "exchange", lambda *_, **__: (json.dumps({"frame": frame_}).encode(), 3)
        )
        done = core_only.run(argv)
    return done, capsys.readouterr().out


def _many_gaps(count: int = 78) -> dict:
    document = json.loads(frame(Status.UNKNOWN))
    places = {f"E{n}": {"path": f"src/m{n}.py", "line": n} for n in range(1, count + 1)}
    document["locations"].update(places)
    document["collection_gaps"] = [
        {
            "id": f"CGAP-{n:016x}",
            "kind": "source_resolution_gap" if n % 4 else "import_system_change",
            "subjects": [f"app.m{n}"],
            "reason": "A name cannot be resolved by the scan",
            "evidence": [f"E{n}"],
        }
        for n in range(1, count + 1)
    ]
    document["scope"] = f"incomplete scope: the collector reports {count} coverage gaps"
    document["verification"] = result(
        "UNKNOWN",
        {"UNKNOWN": 1},
        gaps_count=count,
        gaps=[
            gap(
                f"CGAP-{n:016x}",
                "source_resolution_gap" if n % 4 else "import_system_change",
                "A name cannot be resolved by the scan",
                locations=[place(f"src/m{n}.py", n)],
            )
            for n in range(1, count + 1)
        ],
        unknown=[unknown("R1", "scope_incomplete", "pair gap at app.a -> app.b (src/a.ts:4)")],
    )
    return document


def test_a_project_with_78_gaps_counts_them_and_lists_a_bounded_part(
    capsys: pytest.CaptureFixture[str],
) -> None:
    """#1318: the verdict comes first; the gaps are counted, and the list is bounded.

    The old grouping of gaps by cause and the `Next:` jobs were Python aggregation. The core
    publishes the count (`gaps_count`); grouping by cause waits for an owner decision.
    """
    _, text = _run(_many_gaps(), ["validate", "--text"], capsys)
    lines = text.splitlines()
    assert lines[0].startswith("validate: UNKNOWN -> exit 2 (")
    assert "coverage gaps: 78" in text and "Coverage gaps (not violations) (78)" in text
    assert "and 58 more gaps; use --all or --json" in text
    assert "Next:" not in text and "Action:" not in text


def test_all_lists_every_item(capsys: pytest.CaptureFixture[str]) -> None:
    _, text = _run(_many_gaps(), ["validate", "--text", "--all"], capsys)
    assert "src/m78.py:78" in text and "more gaps" not in text


def test_an_error_of_the_command_comes_before_the_summary(
    capsys: pytest.CaptureFixture[str],
) -> None:
    """#1318: a file that could not be written is the second line, not the last."""
    document = json.loads(frame(Status.UNKNOWN))
    _, text = _run(document, ["report", "--text", "--output", "missing/dir/r.html"], capsys)
    assert text.splitlines()[1].startswith("Problem: ")


def test_no_internal_word_reaches_the_text(capsys: pytest.CaptureFixture[str]) -> None:
    """#1319: machine codes, issue numbers and decision numbers stay in the JSON."""
    document = _many_gaps(8)
    document["gaps"] = [
        {"kind": "rule_kind_not_ported", "subject": "R2", "reason": "rule kind X (#880) AD-522"}
    ]
    document["verification"]["gaps"].append(
        gap("R2", "rule_kind_not_ported", "rule kind X (#880) AD-522", source="contract")
    )
    document["verification"]["gaps_count"] = 9
    document["unsupported"]["rules"] = {"R2": "rule kind X (#880) AD-522"}
    document["unknown_kinds"] = {"R1": "scope_incomplete"}
    _, text = _run(document, ["validate", "--text", "--all"], capsys)
    machine = [str(kind) for kind in (*_UnknownKind, *GapKind) if "_" in kind or "." in kind]
    machine += ["import_system_change", "source_resolution_gap", "collect: unsupported"]
    for word in machine:
        assert word not in text, word
    assert not re.search(r"#\d+|AD-\d+|Core:|archkeel-core|contract hygiene", text)
    machine_json = json.loads(_run(document, ["validate", "--json"], capsys)[1])
    assert "rule_kind_not_ported" in json.dumps(machine_json)


def test_the_core_binary_is_named_only_with_verbose(capsys: pytest.CaptureFixture[str]) -> None:
    _, plain = _run(json.loads(frame()), ["validate", "--text"], capsys)
    _, loud = _run(json.loads(frame()), ["validate", "--text", "--verbose"], capsys)
    assert "Core:" not in plain and "Core: core;" in loud and "code digest:" in loud


def test_a_path_is_shown_as_typed(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    """#1319: the resolved `/private/...` path of the root does not replace what was typed."""
    real = tmp_path.resolve()
    reason = f"collect: unsupported: config: cannot read {real}/x"
    _, text = _refused_scan(reason, ["validate", "--text", "--root", "."], capsys)
    assert str(real) not in text and "cannot read ./x" in text


def test_a_reason_of_the_core_is_put_in_plain_words() -> None:
    from archkeel.cli.core_words import plain

    reason = "contract hygiene boundary_type_position: c.json/rules/39 a.b: unresolved_name: Order"
    assert plain(reason) == "c.json/rules/39 a.b: name not resolved: Order"
    assert plain("collect: unsupported: config: cannot read x (#880) AD-522") == (
        "config: cannot read x"
    )


def _scan(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
    mutate: Callable[[Path], None],
) -> list[str]:
    root = v6_project(
        tmp_path / "p",
        "python",
        {"src/app/__init__.py": "", "src/app/a/__init__.py": "", "src/app/b/__init__.py": ""},
        nodes={"src/app/a": node("a"), "src/app/b": node("b")},
    )
    mutate(root)
    monkeypatch.undo()
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    core_only.run(["validate", "--root", str(root), "--text"])
    return capsys.readouterr().out.splitlines()


def _edit_node(root: Path, change: Callable[[dict], object]) -> None:
    path = root / "src/app/a/.archkeel.json"
    document = json.loads(path.read_text())
    change(document)
    path.write_text(json.dumps(document))


def _refusal(lines: list[str]) -> tuple[str, str]:
    """The Problem and the Fix line of a refused contract, after the header."""
    assert lines[0] == "validate: REFUSED -> exit 2" or lines[0].startswith(
        "validate: REFUSED -> exit 2 "
    ), lines[0]
    return lines[1], lines[2]


def test_a_broken_root_names_its_file_the_place_and_the_fix(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    """#1324, v6: file, what the core read, what to write; the error is the second line."""
    lines = _scan(
        tmp_path,
        release_core,
        monkeypatch,
        capsys,
        lambda root: (root / ".archkeel.json").write_text("{ broken"),
    )
    problem, fix = _refusal(lines)
    assert problem.startswith(
        'Problem: contract: directory contract: ".archkeel.json": invalid JSON: '
    )
    assert problem.endswith("at line 1 column 3")
    assert fix.startswith("Fix: edit .archkeel.json: fix the JSON syntax at line 1, column 3")


def test_a_grant_that_is_no_object_names_its_node_and_the_shape(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    lines = _scan(
        tmp_path,
        release_core,
        monkeypatch,
        capsys,
        lambda r: _edit_node(r, lambda d: d.update(requires=["X"])),
    )
    problem, fix = _refusal(lines)
    assert "src/app/a/.archkeel.json" in problem and "expected struct Grant" in problem
    assert fix.startswith("Fix: edit src/app/a/.archkeel.json: write a grant object there")
    assert '"component": "model"' in fix


def test_a_grant_of_a_missing_component_refuses_the_contract_and_runs_no_rule(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    """A grant names a component id: no label exists in v6, so the `use the label` hint is gone."""
    grant = {"component": "nope", "rationale": "Read it.", "through": []}
    lines = _scan(
        tmp_path,
        release_core,
        monkeypatch,
        capsys,
        lambda r: _edit_node(r, lambda d: d.update(requires=[grant])),
    )
    problem, fix = _refusal(lines)
    assert 'SM2 component "a" requires "nope", which no node declares' in problem
    assert fix.startswith("Fix: edit src/app/a/.archkeel.json: name the id of a component")


def test_a_missing_root_node_names_the_setting_that_points_at_it(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    lines = _scan(
        tmp_path, release_core, monkeypatch, capsys, lambda root: (root / ".archkeel.json").unlink()
    )
    problem, fix = _refusal(lines)
    assert "the core cannot read the contract .archkeel.json" in problem
    assert fix.startswith("Fix: check that the root node `.archkeel.json` exists")


@pytest.mark.parametrize(
    ("make", "expected"),
    [
        # AD-776: the shell reads a relative --config from the current folder and names the path.
        (lambda path: None, "other.toml is no file"),
        (lambda path: path.mkdir(), "archkeel.toml is a folder"),
    ],
    ids=["missing", "folder"],
)
def test_a_configuration_error_says_missing_or_not_a_file(
    make: Callable[[Path], None],
    expected: str,
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    """#1324: `cannot read archkeel.toml` is split into its causes, each with the way forward."""
    # AD-638: a missing `archkeel.toml` is drafted, so the missing file here is another name.
    name = "other.toml" if expected.startswith("other") else "archkeel.toml"
    (tmp_path / "archkeel.toml").unlink()
    make(tmp_path / name)
    (tmp_path / "README").write_text("x")
    for step in (["init", "-q"], ["add", "-A"], ["commit", "-qm", "x"]):
        subprocess.run(
            ["git", "-c", "user.email=a@b", "-c", "user.name=n", *step], cwd=tmp_path, check=True
        )
    monkeypatch.undo()
    monkeypatch.chdir(tmp_path)
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    core_only.run(["validate", "--text", "--config", name])
    text = capsys.readouterr().out
    assert text.splitlines()[0] == "validate: REFUSED -> exit 2"
    assert expected in text and name in text
    assert "archkeel init" in text or "--config" in text


def test_the_summary_is_text_in_a_pipe(
    capsys: pytest.CaptureFixture[str],
) -> None:
    """#1355: `--summary` is the CI path, also when stdout is no terminal."""
    document = json.loads(frame(Status.FAIL))
    row = document["details"]["R1"][0]
    document["details"]["R1"] = [dict(row, source=f"app.m{n}") for n in range(40)]
    document["violations"] = {"R1": 40}
    document["verification"] = result(
        "FAIL",
        {"FAIL": 1},
        findings_count=40,
        findings=[finding("R1", f"app.m{n}", "app.b") for n in range(40)],
    )
    done, text = _run(document, ["validate", "--summary"], capsys)
    lines = text.splitlines()
    assert done == 1 and not text.startswith("{")
    assert lines[0].startswith("validate: FAIL -> exit 1 (")
    assert "Findings (proven violations): 40" in text
    assert "and 20 more findings; use --all or --json" in text


@pytest.mark.parametrize(
    "kind",
    ["collection_refused", "request_mismatch", "invalid_input", "io_error",
     "core_binary_not_found", "not_on_this_development_line", "core_error", "internal_error"],
)  # fmt: skip
def test_each_refusal_kind_has_plain_words_and_its_own_fix(
    kind: str, capsys: pytest.CaptureFixture[str]
) -> None:
    """#1353: no OS error code, no `development line`, and a fix for the kind."""
    from archkeel.cli.core_frame import RefusalKind

    message = "cannot open x [Errno 2] No such file or directory: 'x' (os error 2)"
    core_only._refused(core_only.Command.VALIDATE, RefusalKind(kind), message, False)
    lines = capsys.readouterr().out.splitlines()
    assert lines[0] == "validate: REFUSED -> exit 2"
    assert not re.search(r"Errno|os error|development line|No such file", "\n".join(lines))
    assert "file or folder not found" in lines[1] and lines[2].startswith("Fix: ")
    FIXED.setdefault(lines[2], kind)
    assert FIXED[lines[2]] == kind, f"{kind} shares its fix with {FIXED[lines[2]]}"


FIXED: dict[str, str] = {}


def _hygiene_gaps(kinds: list[str]) -> dict:
    """A run whose one rule passes and whose named parts are contract-hygiene rows."""
    document = json.loads(frame(Status.PASS))
    document["status"] = "UNKNOWN"
    rows = {
        f"hygiene:{kind}:{n}": f"contract hygiene {kind}: C{n} is open"
        for n, kind in enumerate(kinds)
    }
    document["unsupported"]["rules"] = rows
    document["gaps"] = [
        {
            "kind": kind,
            "subject": f"hygiene:{kind}:{n}",
            "reason": f"contract hygiene {kind}: C{n} is open",
        }
        for n, kind in enumerate(kinds)
    ]
    document["verification"] = result(
        "UNKNOWN",
        {"PASS": 1},
        gaps_count=len(kinds),
        gaps=[
            gap(
                f"hygiene:{kind}:{n}",
                kind,
                f"contract hygiene {kind}: C{n} is open",
                source="contract",
            )
            for n, kind in enumerate(kinds)
        ],
    )
    return document


def test_a_draft_with_missing_rationales_lists_each_open_decision_and_stays_unknown(
    capsys: pytest.CaptureFixture[str],
) -> None:
    """K13: every rule passes; the missing draft content holds the run, and each gap is named."""
    kinds = ["rationale.placeholder", "rationale.placeholder", "responsibility.missing"]
    done, text = _run(_hygiene_gaps(kinds), ["validate", "--text"], capsys)
    assert done == 2 and text.splitlines()[0].startswith("validate: UNKNOWN -> exit 2 (")
    assert "ArchKeel verification: [UNKNOWN]" in text and "coverage gaps: 3" in text
    assert text.count("a rationale that is still a placeholder (contract)") == 2
    assert text.count("a component without a written responsibility (contract)") == 1


def test_a_gap_of_another_kind_is_listed_under_its_own_name(
    capsys: pytest.CaptureFixture[str],
) -> None:
    done, text = _run(
        _hygiene_gaps(["responsibility.missing", "reference.provenance"]),
        ["validate", "--text"],
        capsys,
    )
    assert done == 2 and "contract draft" not in text
    assert "coverage gaps: 2" in text and "a component without a written responsibility" in text


def test_a_rule_without_a_row_is_named_and_the_run_is_not_a_pass(
    capsys: pytest.CaptureFixture[str],
) -> None:
    """#1507: an unported rule has no row and no UNKNOWN row; the text never says "all pass"."""
    document = json.loads(frame(Status.PASS))
    document["status"] = "UNKNOWN"
    reason = "unsupported: rule kind SymbolPlacement: the slice of its family ports it"
    document["unsupported"]["rules"] = {"PROTOCOLS-IN-SERVICE": reason}
    document["gaps"] = [
        {"kind": "rule_kind_not_ported", "subject": "PROTOCOLS-IN-SERVICE", "reason": reason}
    ]
    document["verification"] = result(
        "UNKNOWN",
        {"PASS": 1},
        gaps_count=1,
        gaps=[gap("PROTOCOLS-IN-SERVICE", "rule_kind_not_ported", reason, source="contract")],
    )
    done, text = _run(document, ["validate", "--text"], capsys)
    assert done == 2 and "all 1 rules pass" not in text.splitlines()[0]
    assert "ArchKeel verification: [UNKNOWN]" in text
    assert "PROTOCOLS-IN-SERVICE" in text and "rule kind that the core does not decide yet" in text
