# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Core-only command delivery, process fault refusals and binary lookup."""

from __future__ import annotations

import hashlib
import json
import os
import sys
from pathlib import Path

import pytest
from test_cli_core_only_boundary import (
    EXIT,
    _read,
    _response,
    _stated_once_frame,
    frame,
    no_environment,  # noqa: F401
)
from verification_literals import gap, result

from archkeel.cli import core_only, core_text
from archkeel.delivery.core_exit import Outcome
from archkeel.delivery.words import readable
from archkeel.exchange import core_binary, native_scan
from archkeel.exchange import scan as scan_request
from archkeel.exchange.core_frame import CoreError, Status


@pytest.mark.parametrize(
    "status,expected", [(Status.PASS, 0), (Status.FAIL, 1), (Status.UNKNOWN, 3)]
)
def test_one_decoded_frame_selects_command_exit_and_supplies_the_report(
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
    tmp_path: Path,
    status: Status,
    expected: int,
) -> None:
    reply = _response(json.loads(frame(status)))
    decoded: list[str] = []
    raw_decode = json.JSONDecoder.raw_decode

    def count(decoder: json.JSONDecoder, text: str, idx: int = 0) -> tuple[object, int]:
        decoded.append(text)
        return raw_decode(decoder, text, idx)

    monkeypatch.setattr(json.JSONDecoder, "raw_decode", count)
    monkeypatch.setattr(core_only, "locate_core", lambda: Path("core"))
    monkeypatch.setattr(scan_request, "exchange", lambda *_, **__: (reply, 0))
    target = tmp_path / "report.json"
    args = ["report", "--json", "--output", str(target), "--format", "json"]
    assert core_only.run(args) == expected
    assert json.loads(capsys.readouterr().out)["status"] == status
    assert decoded.count(reply.decode("utf-8").strip()) == 1
    assert json.loads(target.read_bytes()) == json.loads(frame(status))


def test_text_names_each_failure_cause_edge_location_and_action(
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    monkeypatch.setattr(core_only, "locate_core", lambda: Path("core"))
    monkeypatch.setattr(
        scan_request, "exchange", lambda *_, **__: (_response(json.loads(frame(Status.FAIL))), 0)
    )
    assert core_only.run(["validate", "--text"]) == 1
    text = capsys.readouterr().out
    for word in ("R1", "forbidden dependency", "app.a -> app.b", "src/a.ts:4"):
        assert word in text


def test_text_names_each_unknown_kind_cause_location_and_action(
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    monkeypatch.setattr(core_only, "locate_core", lambda: Path("core"))
    monkeypatch.setattr(
        scan_request, "exchange", lambda *_, **__: (_response(json.loads(frame(Status.UNKNOWN))), 0)
    )
    assert core_only.run(["validate", "--text"]) == 3
    text = capsys.readouterr().out
    for word in ("R1", "pair gap", "src/a.ts:4"):
        assert word in text
    assert "scope_incomplete" not in text


def test_an_unported_rule_names_its_missing_kind(
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    document = json.loads(frame())
    document["status"] = "UNKNOWN"
    reason = "unsupported: rule kind symbol_placement"
    document["unsupported"]["rules"] = {"R2": reason}
    document["gaps"] = [{"kind": "rule_kind_not_ported", "subject": "R2", "reason": reason}]
    document["verification"] = result(
        "UNKNOWN",
        {"PASS": 1},
        rules=document["verification"]["rules"],
        gaps_count=1,
        gaps=[gap("R2", "rule_kind_not_ported", reason, source="contract")],
    )
    monkeypatch.setattr(core_only, "locate_core", lambda: Path("core"))
    monkeypatch.setattr(scan_request, "exchange", lambda *_, **__: (_response(document), 3))
    assert core_only.run(["validate", "--text"]) == 3
    text = capsys.readouterr().out
    assert "R2" in text and "rule kind that the core does not decide yet" in text
    assert "symbol_placement" in text and "rule_kind_not_ported" not in text


@pytest.mark.parametrize(
    "fault", ["empty", "bad-json", "protocol", "signal", "nonzero", "missing", "timeout"]
)
def test_a_failed_exchange_never_falls_back_or_passes(
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
    fault: str,
) -> None:
    monkeypatch.setattr(core_only, "locate_core", lambda: Path("core"))

    def exchange(*_: object, **__: object) -> tuple[bytes, int]:
        if fault in {"missing", "timeout"}:
            raise CoreError(fault)
        if fault == "protocol":
            return _response(json.loads(frame())).replace(
                b"archkeel-core-frame-2", b"wrong-protocol"
            ), 0
        return {
            "empty": (b"", 0),
            "bad-json": (b"broken", 0),
            "signal": (b"", -9),
            "nonzero": (b"", 7),
        }[fault]

    monkeypatch.setattr(scan_request, "exchange", exchange)
    assert core_only.run(["validate", "--json"]) == 2
    result_doc = json.loads(capsys.readouterr().out)
    assert result_doc["status"] is None
    assert "frame" not in result_doc


@pytest.mark.parametrize("status", [Status.PASS, Status.FAIL, Status.UNKNOWN])
def test_failed_delivery_text_never_presents_a_current_success(status: Status) -> None:
    value = _read(json.loads(frame(status)))
    line = core_text.header(
        "report", value, EXIT[status] if status is not Status.PASS else 2, Outcome.DELIVERY_FAILED
    )
    assert "DELIVERY FAILED" in line
    assert f"recorded frame status is {status}" in line
    assert "the run is" not in line


@pytest.mark.skipif(os.name == "nt", reason="this executable test uses a POSIX shebang")
@pytest.mark.parametrize(
    "action", ["empty", "bad-json", "protocol", "signal", "nonzero", "timeout", "collector"]
)
def test_real_process_faults_are_typed_refusals(
    action: str,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    wrong_protocol = _response(json.loads(frame())).replace(b"archkeel-core-frame-2", b"wrong")
    actions = {
        "empty": "pass",
        "bad-json": "print('broken')",
        "protocol": f"print({wrong_protocol.decode()!r})",
        "signal": "os.kill(os.getpid(), signal.SIGTERM)",
        "nonzero": "sys.exit(7)",
        "timeout": "time.sleep(60)",
        "collector": "sys.stderr.write('parse_work_limit: src/a.ts'); sys.exit(2)",
    }
    binary = tmp_path / "core"
    binary.write_text(f"#!{sys.executable}\nimport os, signal, sys, time\n" + actions[action])
    binary.chmod(0o755)
    monkeypatch.setattr(core_only, "locate_core", lambda: binary)
    if action == "timeout":
        monkeypatch.setattr(native_scan, "_TIMEOUT_SECONDS", 0.05)
    assert core_only.run(["validate", "--json"]) == 2
    result_doc = json.loads(capsys.readouterr().out)
    assert result_doc["status"] is None
    assert "frame" not in result_doc


def test_lookup_uses_checkout_or_verified_installed_layout(tmp_path: Path) -> None:
    package = tmp_path / "src" / "archkeel"
    crate = tmp_path / "src" / "engine" / "core"
    crate.mkdir(parents=True)
    (crate / "Cargo.toml").touch()
    (tmp_path / "pyproject.toml").touch()
    source = tmp_path / "src" / "engine" / "target" / "release" / "archkeel-core"
    source.parent.mkdir(parents=True)
    source.write_bytes(b"source")
    assert core_binary.locate_core(package) == source
    installed = package / "_native" / "archkeel-core"
    installed.parent.mkdir(parents=True)
    installed.write_bytes(b"installed")
    with pytest.raises(CoreError, match="missing"):
        core_binary.locate_core(package)
    digest = installed.with_name(installed.name + ".sha256")
    digest.write_text(hashlib.sha256(installed.read_bytes()).hexdigest())
    assert core_binary.locate_core(package) == installed
    installed.write_bytes(b"changed")
    with pytest.raises(CoreError, match="digest"):
        core_binary.locate_core(package)


@pytest.mark.parametrize("layout", ["site-packages", "no pyproject.toml", "no core crate"])
def test_lookup_uses_the_build_output_only_from_a_real_checkout(
    tmp_path: Path, layout: str
) -> None:
    """AD-436: an installed package has no checkout, so a build output beside it never runs."""
    package = tmp_path / ("lib" if layout == "site-packages" else "src") / "archkeel"
    built = tmp_path / "native" / "target" / "release" / "archkeel-core"
    built.parent.mkdir(parents=True)
    built.write_bytes(b"planted")
    if layout != "no core crate":
        (tmp_path / "native" / "core").mkdir()
        (tmp_path / "native" / "core" / "Cargo.toml").touch()
    if layout != "no pyproject.toml":
        (tmp_path / "pyproject.toml").touch()
    with pytest.raises(core_binary.CoreBinaryNotFound, match="holds no core binary"):
        core_binary.locate_core(package)


@pytest.mark.parametrize(
    "encoded,display",
    [
        ("a_x20_b", "a b"),
        ("x_x2d_y_x2e_z", "x-y.z"),
        ("_xe9_", "é"),
        ("_x5f_x2e_x5f_", "_x2e_"),
        ("a_x41_b", "a_x41_b"),
        ("a_x7_b", "a_x7_b"),
        ("pkg_xyz_name_x", "pkg_xyz_name_x"),
        ("a_x2e", "a_x2e"),
        ("_x110000_", "_x110000_"),
    ],
)
def test_module_display_decodes_printable_escapes_once(encoded: str, display: str) -> None:
    assert readable(f"ns.{encoded}") == f"ns.{display}"


def test_the_text_shows_the_real_characters_of_an_escaped_module_name() -> None:
    """#1617: a TypeScript module identity escapes `.`, `-` and `_` (`_x2e_`, `_x2d_`, `_x5f_`).
    The text shows the real characters; the JSON keeps the identity."""
    planted = json.dumps(_stated_once_frame())
    planted = planted.replace("app.a", "web.src._x2e_dependency_x2d_cruiser_x2e_js")
    document = json.loads(planted.replace("app.b", "web.src._x5f__x5f_tests_x5f__x5f_"))
    lines = core_text.render("validate", _read(document), 2, outcome=Outcome.VERDICT, show_all=True)
    text = "\n".join(lines)
    assert "_x2e_" not in text and "_x5f_" not in text, text
    assert "web.src..dependency-cruiser.js" in text and "web.src.__tests__" in text, text
