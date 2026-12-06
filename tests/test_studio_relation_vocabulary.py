# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Studio's closed relation kinds and resolutions equal the values that the publisher writes.

The publisher lists are read from the source files that write them. The test holds no list of its own.
"""

import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def _text(path: str) -> str:
    return (ROOT / path).read_text(encoding="utf-8")


def publisher_kinds() -> set[str]:
    """The relation kinds: the table of sections in `explorer_queries.py` and the inferred receiver."""
    queries = _text("src/archkeel/explorer_queries.py")
    table = set(re.findall(r'^\s+\("[a-z_]+", "([a-z_]+)", (?:None|"[a-z]+"), ', queries, re.M))
    inferred = set(re.findall(r'relation_kind = "([a-z_]+)"', queries))
    return table | inferred


def publisher_resolutions() -> set[str]:
    """Call status (Rust enum), import resolution (Rust match), candidate and declared (Python)."""
    vocab = _text("native/facts/src/vocab.rs")
    status = re.search(r"pub enum Status \{(.*?)\n    \}", vocab, re.S)
    assert status, "vocab.rs has no Status enum"
    statuses = set(re.findall(r'= "([a-z_]+)",', status.group(1)))
    explorer = _text("native/report/src/explorer.rs")
    arms = re.search(r"let \(resolution, target, reason\) = match target \{(.*?)\n    \};", explorer, re.S)
    assert arms, "explorer.rs has no import resolution match"
    imports = set(re.findall(r'=> \(\s*"([a-z_]+)"', arms.group(1)))
    records = set(re.findall(r'"resolution": "([a-z_]+)"', _text("src/archkeel/explorer_records.py")))
    declared = set(re.findall(r'row\.get\("resolution", "([a-z_]+)"\)', _text("src/archkeel/explorer_queries.py")))
    return statuses | imports | records | declared


def studio_values(type_name: str, record_name: str) -> tuple[set[str], set[str]]:
    """The union in `studio-model.ts` and the record in `studio-api-source.ts`, which the compiler keeps equal."""
    model = re.search(rf"export type {type_name} =(.*?);", _text("studio/src/studio-model.ts"), re.S)
    record = re.search(
        rf"const {record_name}: Record<{type_name}, true> = \{{(.*?)\}};", _text("studio/src/studio-api-source.ts"), re.S
    )
    assert model and record, f"studio has no {type_name} list"
    return (
        set(re.findall(r'"([a-z_]+)"', model.group(1))),
        set(re.findall(r"([a-z_]+): true", record.group(1))),
    )


def differences(publisher: set[str], studio: set[str]) -> tuple[set[str], set[str]]:
    """Values that the publisher writes and Studio refuses, and values that Studio accepts and nobody writes."""
    return publisher - studio, studio - publisher


def test_studio_relation_kinds_equal_the_publisher_kinds() -> None:
    union, record = studio_values("RelationKind", "relationKinds")
    assert union == record
    assert len(publisher_kinds()) >= 6
    assert differences(publisher_kinds(), union) == (set(), set())


def test_studio_resolutions_equal_the_publisher_resolutions() -> None:
    union, record = studio_values("Resolution", "resolutions")
    assert union == record
    assert len(publisher_resolutions()) >= 10
    assert differences(publisher_resolutions(), union) == (set(), set())


def test_a_value_on_one_side_only_fails() -> None:
    kinds, _ = studio_values("RelationKind", "relationKinds")
    assert differences(publisher_kinds() | {"reexport"}, kinds) == ({"reexport"}, set())
    assert differences(publisher_kinds(), kinds | {"calls"}) == (set(), {"calls"})
    values, _ = studio_values("Resolution", "resolutions")
    assert differences(publisher_resolutions() | {"maybe"}, values) == ({"maybe"}, set())
    assert differences(publisher_resolutions() - {"decided"}, values) == (set(), {"decided"})
