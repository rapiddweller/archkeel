# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The parity tool checks the named Dart corpus without the removed demo catalogs."""

from pathlib import Path

import pytest

from tools import dart_grammar_parity


def test_named_corpus_skips_hidden_and_build_files(tmp_path: Path) -> None:
    for name in ("src/main.dart", ".hidden/hidden.dart", "build/generated.dart", "src/a.txt"):
        path = tmp_path / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text("void main() {}\n")
    assert dart_grammar_parity.corpora([f"fixture={tmp_path}"]) == [
        ("fixture", [tmp_path / "src/main.dart"])
    ]


def test_removed_demos_option_is_rejected_before_build(monkeypatch: pytest.MonkeyPatch) -> None:
    def unexpected_build() -> Path:
        pytest.fail("The removed option must not build the parser.")

    monkeypatch.setattr(dart_grammar_parity, "build_rust", unexpected_build)
    with pytest.raises(SystemExit) as error:
        dart_grammar_parity.main(["--demos"])
    assert error.value.code == 2
