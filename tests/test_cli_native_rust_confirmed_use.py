# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-1660: a method call that the compiler confirms is a named use of the type of the member.

`a` calls `S::m` of `b` on a value that it never names. The compiler proves the callee, so the
use of the type `S` is judged against the port of the type: the `public` list of `b` for the
interface rule, the `through` list of the `requires` entry of `a` for `REQUIRES`. A confirmed use
without a port is a violation, never a quiet hold. A second type with the same method name stays held.
"""

from __future__ import annotations

import shutil
from pathlib import Path
from typing import Any

import pytest
from rust_repository import CRATE_RULES, repository, rule, validate
from rust_resolved_support import B, _cargo_run, _parts, _sources
from rustc_dev_support import needs_rustc_dev

pytestmark = [
    pytest.mark.skipif(shutil.which("cargo") is None, reason="cargo is the oracle"),
    needs_rustc_dev,
]

# A function value hides the receiver type from the scan: each `m` of the file is a candidate.
A_VALUE = "pub fn run() {\n    let make = crate::c::other;\n    make().m();\n}\n"
TWO_TYPES = "\n\npub struct T;\n\nimpl T {\n    pub fn m(&self) -> usize {\n        7\n    }\n}\n"


def _scan(
    tmp_path: Path,
    core: Path,
    monkeypatch: pytest.MonkeyPatch,
    ports: tuple[list[str], list[str]],
    files: dict[str, str] | None = None,
) -> tuple[Path, dict[str, Any]]:
    """`ports` is the `public` list of `b` and the `through` list of the entry `a` to `b`."""
    monkeypatch.setenv("ARCHKEEL_FACTS_CACHE", str(tmp_path / "cache"))
    public, through = ports
    parts = []
    for part in _parts():
        if part["label"] == "b":
            part = {**part, "public": public}
        if part["label"] == "a":
            entry = {"component": "b", "rationale": "Call into b.", "through": through}
            part = {**part, "requires": [*part["requires"], entry]}
        parts.append(part)
    root = repository(
        tmp_path / "repo",
        core,
        {**_sources(A_VALUE), **(files or {})},
        components=tuple(parts),
        rules=(*CRATE_RULES[1:], rule("BOUNDARY", "interface_boundary")),
        type_reach=True,
    )
    return root, validate(root)["frame"]


def _sources_of(frame: dict[str, Any], name: str) -> set[str]:
    return {row["source"] for row in frame["details"].get(name, [])}


def test_a_confirmed_use_of_a_published_type_passes(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    ports = (["native.app.b:S", "native.app.b:mk"], ["native.app.b:S"])
    root, frame = _scan(tmp_path, release_core, monkeypatch, ports)
    assert _cargo_run(root) == "1 0", "`m` of `b` runs"
    assert frame["rules"]["BOUNDARY"][1] == "PASS", frame["details"]
    assert "native.app.a" not in _sources_of(frame, "REQUIRES")


def test_a_confirmed_use_of_a_type_without_a_public_entry_fails(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    ports = (["native.app.b:mk"], ["native.app.b:S"])
    root, frame = _scan(tmp_path, release_core, monkeypatch, ports)
    assert _cargo_run(root) == "1 0", "`m` of `b` runs"
    assert "native.app.a" in _sources_of(frame, "BOUNDARY"), frame["details"]
    assert frame["rules"]["BOUNDARY"][1] == "FAIL"


def test_a_confirmed_use_of_a_type_without_a_port_in_the_requires_entry_fails(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    ports = (["native.app.b:S", "native.app.b:mk"], ["native.app.b:mk"])
    root, frame = _scan(tmp_path, release_core, monkeypatch, ports)
    assert _cargo_run(root) == "1 0", "`m` of `b` runs"
    assert "native.app.a" in _sources_of(frame, "REQUIRES"), frame["details"]
    assert frame["rules"]["REQUIRES"][1] == "FAIL"


def test_a_second_type_with_the_same_method_name_in_the_file_keeps_the_hold(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """`T::m` is a candidate too. The compiler confirms `S::m`, not `T::m`: `b` stays held."""
    files = {"crates/app/src/b.rs": B + TWO_TYPES}
    ports = (["native.app.b:S", "native.app.b:T", "native.app.b:mk"], ["native.app.b"])
    root, frame = _scan(tmp_path, release_core, monkeypatch, ports, files)
    assert _cargo_run(root) == "1 0", "`m` of `S` runs"
    assert frame["rules"]["BOUNDARY"][1] == "UNKNOWN", frame["details"]
