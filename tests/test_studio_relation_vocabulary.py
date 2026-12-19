# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Studio accepts the relation vocabulary published by the native store."""

from pathlib import Path

from ts_runner import read_syntax

from archkeel.exchange.store_schema import RelationKind, RelationResolution

ROOT = Path(__file__).resolve().parents[1]


def studio_values(type_name: str, record_name: str) -> tuple[set[str], set[str]]:
    sides = []
    for command, file, name in (
        ("union", "src/studio/src/model/studio-model.ts", type_name),
        ("record", "src/studio/src/api/studio-api-source.ts", record_name),
    ):
        result = read_syntax(command, ROOT / file, name)
        assert result["unreadable"] == 0, f"{file}: {name} cannot be read"
        names = result["names"]
        assert isinstance(names, list)
        sides.append({str(item) for item in names})
    return sides[0], sides[1]


def differences(publisher: set[str], studio: set[str]) -> tuple[set[str], set[str]]:
    return publisher - studio, studio - publisher


def test_studio_relation_kinds_equal_the_publisher_kinds() -> None:
    union, record = studio_values("RelationKind", "relationKinds")
    assert len(RelationKind) >= 6
    assert differences(set(RelationKind), union) == (set(), set())
    assert union == record


def test_studio_resolutions_equal_the_publisher_resolutions() -> None:
    union, record = studio_values("Resolution", "resolutions")
    assert len(RelationResolution) >= 10
    assert differences(set(RelationResolution), union) == (set(), set())
    assert union == record


def test_a_value_on_one_side_only_fails() -> None:
    kinds, _ = studio_values("RelationKind", "relationKinds")
    assert differences(set(RelationKind) | {"reexport"}, kinds) == ({"reexport"}, set())
    assert differences(set(RelationKind), kinds | {"calls"}) == (set(), {"calls"})
    values, _ = studio_values("Resolution", "resolutions")
    assert differences(set(RelationResolution) | {"maybe"}, values) == ({"maybe"}, set())
    assert differences(set(RelationResolution) - {"decided"}, values) == (set(), {"decided"})
