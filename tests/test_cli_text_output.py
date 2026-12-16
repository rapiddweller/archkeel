# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The text of a run is for a person: header with exit code and reason, grouped causes, plain words.

UX issues #1317 (default output), #1318 (structure), #1319 (vocabulary), #1320 (exit table).
"""

import json
import re
from pathlib import Path

import pytest
from test_cli_core_only_boundary import HEAD, frame
from verification_literals import gap, place, result, unknown

from archkeel.cli import core_only
from archkeel.exchange import core_exit
from archkeel.exchange import scan as scan_request
from archkeel.exchange.core_frame import GapKind, Status, _UnknownKind


@pytest.fixture(autouse=True)
def environment(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    monkeypatch.chdir(tmp_path)
    (tmp_path / "archkeel.toml").write_text("[scan]\n")
    (tmp_path / ".archkeel.json").write_bytes(b"contract")
    monkeypatch.setattr(scan_request, "identity", lambda _: (HEAD, False))
    monkeypatch.setattr(core_only, "locate_core", lambda: Path("core"))


def _run(document: dict, argv: list[str], capsys: pytest.CaptureFixture[str]) -> tuple[int, str]:
    """Run one command line against a planted frame; the core exits 3 when the frame names parts."""
    names_parts = bool(document["gaps"] or document["unsupported"]["rules"])
    code = 3 if names_parts else 0
    with pytest.MonkeyPatch.context() as patch:
        patch.setattr(
            scan_request,
            "exchange",
            lambda *_, **__: (json.dumps({"frame": document}).encode(), code),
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
        (Status.UNKNOWN, 3, "UNKNOWN 1"),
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
            scan_request, "exchange", lambda *_, **__: (json.dumps({"frame": frame_}).encode(), 3)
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
        rules=document["verification"]["rules"],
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
    assert lines[0].startswith("validate: UNKNOWN -> exit 3 (")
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
    from archkeel.exchange.words import contract_fix, plain

    reason = "contract hygiene boundary_type_position: c.json/rules/39 a.b: unresolved_name: Order"
    assert plain(reason) == "c.json/rules/39 a.b: name not resolved: Order"
    assert plain("collect: unsupported: config: cannot read x (#880) AD-522") == (
        "config: cannot read x"
    )
    wrapped = (
        'system: {"protocol":"archkeel-core-refusal-1","kind":"unsupported",'
        '"subject":"contract","reason":"directory contract: missing root"}'
    )
    assert plain(wrapped) == "system: contract: directory contract: missing root"
    provenance = (
        "the core cannot read the provenance files AD-001: each must be a regular file "
        "inside the repository, not a link"
    )
    assert plain(provenance) == provenance
    fix = contract_fix("SM2 invalid node")
    assert "schema/archkeel-contract-6.schema.json" not in fix
    assert "archkeel contract edit --help" in fix


@pytest.mark.parametrize(
    "status,expected", [(Status.PASS, 0), (Status.FAIL, 1), (Status.UNKNOWN, 3)]
)
@pytest.mark.parametrize("mode", ["--json", "--text"])
def test_unknown_exit_keeps_the_native_verdict(status, expected, mode, capsys):
    document = json.loads(frame(status))
    done, output = _run(document, ["validate", mode], capsys)
    assert done == expected
    if mode == "--json":
        result = json.loads(output)
        assert result["outcome"] == "verdict"
        assert result["status"] == status
        assert result["exit_code"] == expected
    else:
        assert output.startswith(f"validate: {status} -> exit {expected} (")


def test_unknown_does_not_accept_a_refused_scan(capsys):
    done, output = _refused_scan(
        "collect: unsupported: fixture refused",
        ["validate", "--json"],
        capsys,
    )
    result = json.loads(output)
    assert done == 2
    assert result["outcome"] == "command_refused"
    assert result["exit_code"] == 2


def test_unknown_does_not_accept_a_refused_argument(capsys):
    done = core_only.run(["validate", "--not-an-option", "--json"])
    result = json.loads(capsys.readouterr().out)
    assert done == 2
    assert result["outcome"] == "command_refused"
    assert result["exit_code"] == 2


def test_unknown_does_not_accept_a_frame_without_verification(capsys):
    document = json.loads(frame(Status.UNKNOWN))
    document.pop("verification")
    done, output = _run(document, ["validate", "--json"], capsys)
    result = json.loads(output)
    assert done == 2
    assert result["exit_code"] == 2


def test_unknown_rejects_report_delivery_failure(capsys, monkeypatch):
    def fail_write(*args, **kwargs):
        raise OSError("disk is unavailable")

    monkeypatch.setattr("archkeel.cli.core_delivery.write_output", fail_write)
    done, output = _run(
        json.loads(frame(Status.UNKNOWN)),
        ["report", "--output", "report.json", "--json"],
        capsys,
    )
    result = json.loads(output)
    assert done == 2
    assert result["outcome"] == "delivery_failed"
    assert result["exit_code"] == 2


def test_unknown_rejects_a_frame_with_a_fail_rule(capsys):
    document = json.loads(frame(Status.FAIL))
    document["status"] = "UNKNOWN"
    done, output = _run(document, ["validate", "--json"], capsys)
    assert done == 2
    assert json.loads(output)["exit_code"] == 2


def test_unknown_rejects_a_conflicting_verification(capsys):
    document = json.loads(frame(Status.UNKNOWN))
    document["verification"] = json.loads(frame(Status.FAIL))["verification"]
    done, output = _run(document, ["validate", "--json"], capsys)
    assert done == 2
    assert json.loads(output)["exit_code"] == 2


def test_unknown_does_not_print_a_verdict_before_a_summary_write_failure(
    capsys, monkeypatch, tmp_path
):
    monkeypatch.setenv("GITHUB_STEP_SUMMARY", str(tmp_path))
    done, output = _run(json.loads(frame(Status.UNKNOWN)), ["validate", "--summary"], capsys)
    assert done == 2
    assert "UNKNOWN -> exit 3" not in output
    assert "REFUSED -> exit 2" in output


@pytest.mark.parametrize("part", ["contract", "reply"])
def test_unknown_rejects_refused_frame_parts(part, capsys, monkeypatch):
    document = json.loads(frame(Status.UNKNOWN))
    document["self_test"][part] = {"refused": "input refused"}
    monkeypatch.setattr(
        scan_request, "exchange", lambda *_, **__: (json.dumps({"frame": document}).encode(), 3)
    )
    done = core_only.run(["validate", "--json"])
    assert done == 2
    assert json.loads(capsys.readouterr().out)["exit_code"] == 2


@pytest.mark.parametrize("kind", ["finding", "rule"])
def test_unknown_rejects_fail_evidence_in_the_publication(kind, capsys):
    document = json.loads(frame(Status.UNKNOWN))
    if kind == "finding":
        failing = json.loads(frame(Status.FAIL))["verification"]
        document["verification"]["findings"] = failing["findings"]
        document["verification"]["findings_count"] = failing["findings_count"]
    else:
        document["verification"]["rules"] = [
            {
                "id": "R1",
                "kind": "forbidden_dependency",
                "origin": "declared",
                "status": "FAIL",
                "rationale": None,
            }
        ]
    done, output = _run(document, ["validate", "--json"], capsys)
    assert done == 2
    assert json.loads(output)["exit_code"] == 2


@pytest.mark.parametrize("conflict", ["status", "finding", "rule"])
def test_a_pass_frame_with_published_fail_evidence_is_refused(conflict, capsys):
    document = json.loads(frame(Status.PASS))
    failing = json.loads(frame(Status.FAIL))["verification"]
    if conflict == "status":
        document["verification"] = failing
    elif conflict == "finding":
        document["verification"]["findings"] = failing["findings"]
        document["verification"]["findings_count"] = failing["findings_count"]
    else:
        document["verification"]["rules"] = [
            {
                "id": "R1",
                "kind": "forbidden_dependency",
                "origin": "declared",
                "status": "FAIL",
                "rationale": None,
            }
        ]
    args = ["validate", "--json"]
    done, output = _run(document, args, capsys)
    result = json.loads(output)
    assert done == 2
    assert result["outcome"] == "command_refused"


@pytest.mark.parametrize("conflict", ["unknown", "conditional"])
def test_a_pass_frame_cannot_publish_a_weaker_rule(conflict, capsys):
    document = json.loads(frame(Status.PASS))
    if conflict == "unknown":
        document["verification"] = json.loads(frame(Status.UNKNOWN))["verification"]
        document["verification"]["status"] = "PASS"
    else:
        document["verification"]["counts"]["PASS"] = 0
        document["verification"]["counts"]["CONDITIONAL_PASS"] = 1
        document["verification"]["rules"] = [
            {
                "id": "R1",
                "kind": "forbidden_dependency",
                "origin": "declared",
                "status": "CONDITIONAL_PASS",
                "rationale": None,
            }
        ]
    done, output = _run(document, ["validate", "--json"], capsys)
    result = json.loads(output)
    assert done == 2
    assert result["outcome"] == "command_refused"


def test_conditional_pass_keeps_its_approved_rule_in_both_views(capsys):
    document = json.loads(frame(Status.PASS))
    document["status"] = "CONDITIONAL_PASS"
    document["rules"]["R1"][1] = "CONDITIONAL_PASS"
    document["premises"] = {
        "R1": [
            {
                "kind": "approved_window",
                "subject": "P1",
                "approval": {
                    "premise_id": "P1",
                    "decided_by": "architect",
                    "authored_by": "agent",
                    "approved_by": "reviewer",
                    "pattern_id": "entry-1",
                },
            }
        ]
    }
    published = document["verification"]
    published["status"] = "CONDITIONAL_PASS"
    published["counts"].update(PASS=0, CONDITIONAL_PASS=1)
    published["rules"][0]["status"] = "CONDITIONAL_PASS"
    code, output = _run(document, ["validate", "--json"], capsys)
    assert code == 0
    assert json.loads(output)["status"] == "CONDITIONAL_PASS"
    published["counts"].update(PASS=1, CONDITIONAL_PASS=0)
    published["rules"][0]["status"] = "PASS"
    code, output = _run(document, ["validate", "--json"], capsys)
    assert code == 2
    assert json.loads(output)["outcome"] == "command_refused"


@pytest.mark.parametrize("mutation", ["id", "kind", "duplicate", "count"])
def test_rule_views_must_match_by_identity_and_verdict(mutation, capsys):
    document = json.loads(frame(Status.UNKNOWN))
    published = document["verification"]
    if mutation == "id":
        published["rules"][0]["id"] = "another-rule"
    elif mutation == "kind":
        published["rules"][0]["kind"] = "another-kind"
    elif mutation == "duplicate":
        published["rules"].append(published["rules"][0].copy())
    else:
        published["counts"]["UNKNOWN"] = 0
    code, output = _run(document, ["validate", "--json"], capsys)
    assert code == 2
    assert json.loads(output)["outcome"] == "command_refused"
