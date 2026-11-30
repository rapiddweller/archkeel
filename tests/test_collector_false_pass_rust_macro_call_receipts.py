# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Compiler receipts for written method calls in a standard macro argument."""

from pathlib import Path

import pytest
from rust_resolved_support import A_D, _cargo_run, _scan
from rustc_dev_support import needs_rustc_dev

pytestmark = needs_rustc_dev


@pytest.mark.parametrize(
    "statement",
    [
        "assert!(make().m() == 0);",
        'let _ = "é"; ::std::assert!(make().m() == 0);',
        "let _ = matches!(make().m(), 0);",
        'let _ = format!("{}", make().m());',
    ],
)
def test_a_standard_macro_links_its_written_inner_call(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, statement: str
) -> None:
    root, found = _scan(tmp_path, release_core, monkeypatch, A_D.replace("make().m();", statement))
    assert _cargo_run(root) == "0 1"
    assert found["NO-A-TO-B"] == "PASS", found
    assert found["NO-A-TO-D"] == "FAIL", found


@pytest.mark.parametrize(
    ("prefix", "statement", "counts", "held"),
    [
        ("", 'let _ = format!("{} {}", make().m(), other().m());', "1 1", "NO-A-TO-B"),
        (
            "",
            'let _ = format!("{} {}", make().m(), { #[cfg(any())] let _ = other().m(); 0 });',
            "0 1",
            "NO-A-TO-B",
        ),
        (
            "macro_rules! assert { ($receiver:ident().$method:ident() == 0) => "
            "{{ let _ = crate::c::make().$method(); }}; }\n",
            "assert!(make().m() == 0);",
            "0 1",
            "NO-A-TO-B",
        ),
        (
            "macro_rules! assert { ($x:expr) => {{ let _ = $x; let _ = $x; }}; }\n",
            "assert!(make().m() == 0);",
            "0 2",
            "NO-A-TO-B",
        ),
        (
            "#[cfg(test)] macro_rules! assert { ($x:expr) => {{ let _ = $x; }}; }\n",
            "assert!(make().m() == 0);",
            "0 1",
            "NO-A-TO-B",
        ),
        ("", "#[cfg(any())] assert!(make().m() == 0);", "0 0", "NO-A-TO-B"),
        ("", "assert!(matches!(make().m(), 0));", "0 1", "NO-A-TO-B"),
    ],
)
def test_no_other_call_can_fill_a_macro_argument_receipt(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    prefix: str,
    statement: str,
    counts: str,
    held: str,
) -> None:
    source = prefix + A_D.replace("make().m();", "let other = crate::c::other;\n    " + statement)
    root, found = _scan(tmp_path, release_core, monkeypatch, source)
    assert _cargo_run(root) == counts
    assert found[held] in {"UNKNOWN", "FAIL"}, found
