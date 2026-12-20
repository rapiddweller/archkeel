# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The unknowns query distinguishes a missing premise from a missing verdict."""

import shutil
import sqlite3
from collections.abc import Iterator
from pathlib import Path

import pytest
from corpus_support import Case, materialized

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.explorer.publish.current_store import current_store
from archkeel.explorer.query.dispatch import query


@pytest.fixture(scope="module")
def verification(
    tmp_path_factory: pytest.TempPathFactory, release_core: Path
) -> Iterator[tuple[Path, Path]]:
    source = 'import type { Thing } from "missing-package";\nexport const wrong: number = "text";\n'
    case = Case("premise", "fixtures/H-typescript-checkout", files={"src/domain/broken.ts": source})
    with materialized(case) as root:
        store = current_store(
            ProjectRoot.of(root, None),
            release_core,
            discovery=False,
            cache=tmp_path_factory.mktemp("scope-premise"),
        )
        yield store.base_path, root


def test_unknowns_carry_the_recorded_scan_premise(verification: tuple[Path, Path]) -> None:
    snapshot, root = verification
    answer = query(snapshot, root, "unknowns", {"kind": "source_resolution_gap"})
    premise = answer["scope_premise"]
    assert "typescript_diagnostics" in premise["text"] and "TS2322" in premise["text"]
    assert premise["frame"] is True
    [gap] = answer["items"]
    assert "missing-package" in gap["reason"]["text"]


@pytest.mark.parametrize("premise", [None, ""])
def test_a_verdict_without_premise_text_keeps_its_unknowns(
    verification: tuple[Path, Path], tmp_path: Path, premise: str | None
) -> None:
    snapshot, root = verification
    original = query(snapshot, root, "unknowns", {})
    copy = shutil.copyfile(snapshot, tmp_path / snapshot.name)
    with sqlite3.connect(copy) as db:
        db.execute("UPDATE verification_summary SET premise=?", (premise,))
    answer = query(copy, root, "unknowns", {})
    assert answer["items"] == original["items"]
    assert answer["scope_premise"] == original["scope_premise"] | {"text": ""}


def test_gaps_alone_cannot_replace_the_verification_summary(
    verification: tuple[Path, Path], tmp_path: Path
) -> None:
    snapshot, root = verification
    copy = shutil.copyfile(snapshot, tmp_path / snapshot.name)
    with sqlite3.connect(copy) as db:
        db.execute("DELETE FROM verification_summary")
    with pytest.raises(ValueError, match="no contract verdict"):
        query(copy, root, "unknowns", {})
