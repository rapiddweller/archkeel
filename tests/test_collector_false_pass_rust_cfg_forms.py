# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-2406: a `cfg` or `cfg_attr` on any node that only another platform builds is listed.

Consumer: `archkeel validate` with the compiler facts. The driver reads every `cfg` and `cfg_attr`
attribute through one hook, wherever it stands, and decides it with the cfg set of the build.
The host is `unix`. A node that `cfg(not(unix))` removes here is listed in `platform_coverage`
and holds no rule: PASS is the verdict of the host scope. It proves that the excluded node is
listed, not that the code that only Windows builds conforms. A condition that names a feature
holds the rules instead (UNKNOWN). `cfg(any())` builds in no configuration: no row. A node
without a `cfg` gives a proved edge: FAIL.
"""

from __future__ import annotations

from pathlib import Path

import pytest
from rust_repository import claims
from test_collector_false_pass_rust_param_receiver import _check, _plant

B = "pub fn f() {}\npub fn g() -> u8 { 0 }\npub struct T;\n"
FORMS = {
    "statement": "pub fn run() {{\n{gate}    crate::b::f();\n}}\n",
    "let": "pub fn run() {{\n{gate}    let _r = crate::b::g();\n}}\n",
    "arm": "pub fn run(k: u8) {{\n    match k {{\n{gate}        1 => crate::b::f(),\n"
    "        _ => {{}}\n    }}\n}}\n",
    "block": "pub fn run() {{\n{gate}    {{\n        crate::b::f();\n    }}\n}}\n",
    "field": "pub struct W {{\n{gate}    pub t: crate::b::T,\n}}\n",
    "variant": "pub enum E {{\n{gate}    V(crate::b::T),\n}}\n",
}
GATES = ["cfg(not(unix))", "cfg_attr(unix, cfg(not(unix)))"]


def _source(form: str, gate: str | None) -> tuple[str, int | None]:
    """The module `a` and the line of the attribute (None without a gate)."""
    text = "" if gate is None else f"    #[{gate}]\n"
    source = FORMS[form].format(gate=text)
    return source, None if gate is None else source.splitlines().index(text.rstrip("\n")) + 1


@pytest.mark.parametrize("form", FORMS)
@pytest.mark.parametrize("gate", GATES)
def test_a_node_that_only_another_platform_builds_is_listed(
    tmp_path: Path, core_binary: Path, capsys: pytest.CaptureFixture[str], form: str, gate: str
) -> None:
    source, line = _source(form, gate)
    result, verdict = _check(tmp_path, core_binary, capsys, _plant(source, b=B))
    assert verdict == "PASS", claims(result)
    assert result["frame"]["platform_coverage"] == [
        {"file": "crates/app/src/a.rs", "line": line, "cfg": gate}
    ], result["frame"].get("platform_coverage")


@pytest.mark.parametrize("form", FORMS)
def test_without_a_cfg_the_same_node_is_a_proved_edge(
    tmp_path: Path, core_binary: Path, capsys: pytest.CaptureFixture[str], form: str
) -> None:
    source, _ = _source(form, None)
    result, verdict = _check(tmp_path, core_binary, capsys, _plant(source, b=B))
    assert verdict == "FAIL", claims(result)
    assert "platform_coverage" not in result["frame"]


@pytest.mark.parametrize("form", ["statement", "field"])
def test_a_condition_that_builds_nowhere_needs_no_row(
    tmp_path: Path, core_binary: Path, capsys: pytest.CaptureFixture[str], form: str
) -> None:
    source, _ = _source(form, "cfg(any())")
    result, verdict = _check(tmp_path, core_binary, capsys, _plant(source, b=B))
    assert verdict == "PASS", claims(result)
    assert "platform_coverage" not in result["frame"]


@pytest.mark.parametrize("form", ["statement", "arm", "field"])
def test_a_feature_condition_on_a_node_holds_the_rules_that_read_it(
    tmp_path: Path, core_binary: Path, capsys: pytest.CaptureFixture[str], form: str
) -> None:
    source, _ = _source(form, 'cfg(feature = "extra")')
    result, verdict = _check(tmp_path, core_binary, capsys, _plant(source, b=B))
    assert verdict == "UNKNOWN", claims(result)
    assert "platform_coverage" not in result["frame"]
