# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Fail-closed command mapping, command scope and binary lookup."""

import hashlib
import json
from pathlib import Path

import pytest
from verification_literals import finding, gap, place, result, unknown

from archkeel.cli import core_only, core_text
from archkeel.exchange import scan as scan_request
from archkeel.exchange.core_exit import Outcome
from archkeel.exchange.core_frame import CoreError, RefusalKind, Status

HEAD = "a" * 40
EXIT = {Status.PASS: 0, Status.FAIL: 1, Status.UNKNOWN: 3}
OLD_STAGE_ONE_VARIABLE = "ARCHKEEL_NATIVE_CORE"
CORE_ONLY_VARIABLE = "ARCHKEEL_CORE_ONLY"


def test_interrupted_discovery_identifies_the_scan_without_claiming_a_cause() -> None:
    from archkeel.exchange.core_document import read_discovery
    from archkeel.exchange.core_json import CoreExecutionError

    with pytest.raises(CoreExecutionError, match=r"Discovery.*project.*signal 9"):
        read_discovery(b'{"frame":', -9, {"root": "/project"})
    with pytest.raises(CoreExecutionError, match="without a valid frame"):
        read_discovery(b"", 0, {"root": "/project"})


@pytest.mark.parametrize(
    "gap",
    [
        None,
        {},
        [{"kind": "source"}],
        [
            {
                "kind": "source",
                "subjects": [1],
                "reason": "unreadable",
                "evidence": [],
            }
        ],
    ],
)
def test_malformed_collection_gap_metadata_refuses(gap: object) -> None:
    from archkeel.exchange.core_frame import read_frame

    document = json.loads(frame())
    document["collection_gaps"] = gap
    with pytest.raises(CoreError):
        read_frame(_response(document), 0, scan=True, require_protocol=True)


def _read(document: dict) -> object:
    from archkeel.exchange.core_frame import read_frame

    return read_frame(_response(document), 0, scan=True, require_protocol=True)


def _response(document: dict) -> bytes:
    return json.dumps({"frame": document}).encode()


def test_a_frame_may_state_the_assumption_of_its_collector() -> None:
    document = json.loads(frame())
    document["premise"] = "code outside the scan roots hands in no global object"
    assert _read(document).premise == document["premise"]
    document["premises"] = ["a second word is no field"]
    with pytest.raises(CoreError):
        _read(document)


@pytest.mark.parametrize("value", [1, True, None, ["a"], {"a": "b"}, "", "  "])
def test_a_premise_that_is_no_text_is_refused(value: object) -> None:
    document = json.loads(frame())
    document["premise"] = value
    with pytest.raises(CoreError):
        _read(document)


# The resolver of each language whose collector states a premise, in the form of the frame schema.
RESOLVERS = {
    "typescript": {"language": "typescript", "tsconfig": "tsconfig.json"},
    "python": {
        "language": "python",
        "phase": "imports",
        "interpreter": {
            "version": "3.12.10",
            "stdlib_module_names": [],
            "builtin_module_names": [],
        },
    },
}


@pytest.mark.parametrize("language", sorted(RESOLVERS))
def test_a_scan_frame_of_a_language_with_a_premise_must_state_it(language: str) -> None:
    document = json.loads(frame())
    document["self_test"]["collect"]["request"]["resolver"] = RESOLVERS[language]
    with pytest.raises(CoreError):
        _read(document)
    document["premise"] = "code outside the scan roots hands in no global object"
    assert _read(document).premise is not None


@pytest.mark.parametrize("status", [Status.PASS, Status.FAIL, Status.UNKNOWN])
def test_the_text_verdict_prints_the_assumption(status: Status) -> None:
    document = json.loads(frame(status))
    document["premise"] = "code outside the scan roots hands in no global object"
    document["verification"]["assumption"] = document["premise"]
    lines = core_text.render("validate", _read(document), EXIT[status], outcome=Outcome.VERDICT)
    assert lines[0].startswith(f"validate: {status} -> exit {EXIT[status]} (")
    assert "Assumption: code outside the scan roots hands in no global object" in "\n".join(lines)


def _stated_once_frame() -> dict:
    document = json.loads(frame(Status.UNKNOWN))
    places = {f"E{n}": {"path": f"src/u{n}.ts", "line": n} for n in range(1, 8)}
    document["locations"].update(places)
    document["collection_gaps"] = [
        {
            "id": "UNKNOWN-test",
            "kind": "source_resolution_gap",
            "subjects": ["app.a"],
            "reason": "A form that can write any global keeps every free name from a proof",
            "evidence": list(places),
            "detail": "7 uses of 2 free standard names depend on it",
        }
    ]
    document["verification"] = result(
        "UNKNOWN",
        {"UNKNOWN": 1},
        rules=document["verification"]["rules"],
        gaps_count=1,
        gaps=[
            gap(
                "UNKNOWN-test",
                "source_resolution_gap",
                "A form that can write any global keeps every free name from a proof",
                detail="7 uses of 2 free standard names depend on it",
                locations=[place(f"src/u{n}.ts", n) for n in range(1, 8)],
            )
        ],
        unknown=[unknown("R1", "scope_incomplete", "pair gap at app.a -> app.b (src/a.ts:4)")],
    )
    return document


def test_a_collection_gap_may_carry_a_detail_and_the_text_names_it_once() -> None:
    lines = core_text.render("validate", _read(_stated_once_frame()), 2, outcome=Outcome.VERDICT)
    text = "\n".join(lines)
    assert text.count("7 uses of 2 free standard names depend on it") == 1
    assert "src/u1.ts:1" in text and "source_resolution_gap" not in text


@pytest.mark.parametrize("detail", [1, ["a"], None, {"a": 1}])
def test_a_collection_gap_detail_that_is_no_text_is_refused(detail: object) -> None:
    document = _stated_once_frame()
    document["collection_gaps"][0]["detail"] = detail
    with pytest.raises(CoreError):
        _read(document)


def test_the_frame_schema_closes_a_collection_gap_and_the_topology() -> None:
    from schema_oracle import FRAME, validator

    gap = _stated_once_frame()["collection_gaps"][0]
    assert validator(FRAME, "CollectionGap").is_valid(gap)
    assert not validator(FRAME, "CollectionGap").is_valid({**gap, "note": "x"})


def _document(status: Status) -> dict:
    snapshot = {"root": str(Path.cwd()), "git_head": HEAD, "dirty": False}
    return {
        "protocol": "archkeel-core-frame-2",
        "mode": "verification",
        "outcome": "completed",
        "coverage": [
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
                snapshot=snapshot,
            )
        ],
        "engine": "archkeel-core " + "a" * 64,
        "contract_digest": hashlib.sha256(b"contract").hexdigest(),
        "contract_revision": hashlib.sha256(b"contract").hexdigest(),
        "status": status,
        "rules": {"R1": ["forbidden_dependency", status]},
        "explained": {"R1": "pair gap at app.a -> app.b (src/a.ts:4)"}
        if status is Status.UNKNOWN
        else {},
        "violations": {"R1": 1} if status is Status.FAIL else {},
        "details": {
            "R1": [
                {
                    "source": "app.a",
                    "target": "app.b",
                    "source_component": None,
                    "target_component": None,
                    "evidence_origin": "observed",
                    "evidence": ["E1"],
                    "cause": "forbidden dependency",
                }
            ]
        }
        if status is Status.FAIL
        else {},
        "locations": {"E1": {"path": "src/a.ts", "line": 4}},
        "beyond": {},
        "scope": "complete",
        "sections": {},
        "unknown_kinds": {"R1": "scope_incomplete"} if status is Status.UNKNOWN else {},
        "unsupported": {"rules": {}, "sections": {}, "report": None},
        "gaps": [],
        "collection_gaps": [],
        "measures": None,
        "self_test": {
            "contract": {"rules": {"R1": "forbidden_dependency"}},
            "reply": {"files": 2},
            "collect": {
                "contract_files": {".archkeel.json": hashlib.sha256(b"contract").hexdigest()},
                "request": {
                    "protocol_version": "9.0.0",
                    "snapshot": snapshot,
                    "scope": {
                        "roots": ["src"],
                        "namespace": "app",
                        "exclude_test_sources": False,
                    },
                    "resolver": {"language": "rust"},
                },
            },
        },
    }


_FOUND = finding(
    "R1",
    "app.a",
    "app.b",
    evidence=["E1"],
    locations=[place("src/a.ts", 4)],
)
_VERIFICATION = {
    Status.PASS: result("PASS", {"PASS": 1}),
    Status.FAIL: result("FAIL", {"FAIL": 1}, findings_count=1, findings=[_FOUND]),
    Status.UNKNOWN: result(
        "UNKNOWN",
        {"UNKNOWN": 1},
        unknown=[unknown("R1", "scope_incomplete", "pair gap at app.a -> app.b (src/a.ts:4)")],
    ),
}


def frame(status: Status = Status.PASS) -> bytes:
    document = _document(status)
    document["verification"] = _VERIFICATION[status] | {
        "rules": [
            {
                "id": "R1",
                "kind": "forbidden_dependency",
                "origin": "declared",
                "status": status,
                "rationale": None,
            }
        ]
    }
    return json.dumps(document).encode()


def test_shell_copies_the_core_scope_without_redeciding_the_verdict() -> None:
    document = json.loads(frame())
    document["scope"] = "incomplete scope: test reason"
    result = _read(document)
    assert result.status is Status.PASS
    assert result.scope == document["scope"]


def test_call_measure_is_checked_before_the_frame_is_accepted() -> None:
    document = json.loads(frame())
    measure = dict.fromkeys(
        (
            "calls_total",
            "calls_resolved",
            "calls_partial",
            "calls_builtin",
            "calls_external",
            "calls_unresolved",
            "unresolved_self",
            "unresolved_attribute",
            "unresolved_name",
            "unresolved_dynamic",
            "typing_positions",
            "untyped_private_accesses",
        ),
        0,
    )
    document["measures"] = measure
    _read(document)
    measure["calls_unresolved"] = 1
    with pytest.raises(CoreError, match="inconsistent call measures"):
        _read(document)


@pytest.fixture(autouse=True)
def no_environment(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    monkeypatch.delenv(CORE_ONLY_VARIABLE, raising=False)
    monkeypatch.delenv(OLD_STAGE_ONE_VARIABLE, raising=False)
    monkeypatch.setattr(scan_request, "identity", lambda _: (HEAD, False))
    monkeypatch.chdir(tmp_path)
    (tmp_path / "archkeel.toml").write_text("[scan]\n")
    (tmp_path / ".archkeel.json").write_bytes(b"contract")


@pytest.mark.parametrize("variable", [CORE_ONLY_VARIABLE, OLD_STAGE_ONE_VARIABLE])
@pytest.mark.parametrize("value", ["1", "0", "wrong"])
def test_an_old_engine_variable_selects_nothing(
    variable: str,
    value: str,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    monkeypatch.setenv(variable, value)
    monkeypatch.setattr(core_only, "locate_core", lambda: Path("core"))
    monkeypatch.setattr(
        scan_request, "exchange", lambda *_, **__: (_response(json.loads(frame())), 0)
    )
    assert core_only.run(["validate", "--json"]) == 0
    assert json.loads(capsys.readouterr().out)["status"] == Status.PASS
    assert core_only.run(["check", "--json"]) == 2
    refusal = json.loads(capsys.readouterr().out)["refusal"]
    assert refusal["kind"] == RefusalKind.NOT_ON_THIS_LINE


@pytest.mark.parametrize("command", ["validate", "report"])
def test_the_stage_one_switch_is_refused_by_name(
    command: str, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    def no_binary() -> Path:
        pytest.fail("a refused option must not start the core")

    monkeypatch.setattr(core_only, "locate_core", no_binary)
    assert core_only.run([command, "--native-core", "--json"]) == 2
    refusal = json.loads(capsys.readouterr().out)["refusal"]
    assert refusal["kind"] == RefusalKind.NOT_ON_THIS_LINE
    assert "--native-core" in refusal["message"] and "no release has it" in refusal["message"]


@pytest.mark.parametrize("fault", ["git_head", "dirty", "no-claim"])
def test_a_frame_of_another_commit_or_work_tree_state_is_refused(
    fault: str, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    """AD-432: the shell states the commit and the dirty state that it read. A frame that names
    another one answers another tree, so it is no verdict of this request."""
    claims = {"git_head": ("b" * 40, False), "dirty": (HEAD, True), "no-claim": None}
    monkeypatch.setattr(scan_request, "identity", lambda _: claims[fault])
    monkeypatch.setattr(core_only, "locate_core", lambda: Path("core"))
    monkeypatch.setattr(
        scan_request, "exchange", lambda *_, **__: (_response(json.loads(frame())), 0)
    )
    assert core_only.run(["validate", "--json"]) == 2
    result = json.loads(capsys.readouterr().out)
    assert result["status"] is None
    assert result["refusal"]["kind"] == RefusalKind.REQUEST_MISMATCH


@pytest.mark.parametrize("field", ["findings", "gaps", "unknown"])
def test_missing_rows(monkeypatch, capsys, field):
    document = json.loads(frame(Status.FAIL)) if field == "findings" else _stated_once_frame()
    assert document["verification"][field]
    document["verification"][field] = []
    monkeypatch.setattr(core_only, "locate_core", lambda: Path("core"))
    monkeypatch.setattr(scan_request, "exchange", lambda *a, **kw: (_response(document), 0))
    assert core_only.run(["validate", "--json"]) == 2
    refusal = json.loads(capsys.readouterr().out)["refusal"]
    assert refusal["kind"] == "core_error" and field in refusal["message"]


def test_uml_declaration_with_a_gap_has_no_evaluated_row():
    from archkeel.exchange.core_frame import read_frame

    document = json.loads(frame(Status.UNKNOWN))
    target = "UML-TARGET-a2e40c5592b1b06a"
    reason = "The model is unavailable"
    document["rules"] = document["explained"] = document["unknown_kinds"] = {}
    document["self_test"]["contract"]["rules"] = {}
    document["unsupported"]["rules"] = {target: reason}
    document["gaps"] = [dict(kind="other", subject=target, reason=reason)]
    document["verification"] = result(
        "UNKNOWN",
        {},
        declared_rules_count=1,
        gaps_count=1,
        gaps=[gap(target, "other", reason, source="contract")],
    )
    accepted = read_frame(_response(document), 3, scan=True)
    assert accepted.status is Status.UNKNOWN and not accepted.rules
    assert [item.subject for item in accepted.gaps] == [target]
    document["verification"]["declared_rules_count"] = 0
    with pytest.raises(CoreError, match="declared_rules_count"):
        read_frame(_response(document), 3, scan=True)
    document["verification"]["declared_rules_count"] = 1
    document["unsupported"]["rules"] = {"unrelated": reason}
    document["gaps"][0]["subject"] = document["verification"]["gaps"][0]["id"] = "unrelated"
    with pytest.raises(CoreError, match="declared_rules_count"):
        read_frame(_response(document), 3, scan=True)
