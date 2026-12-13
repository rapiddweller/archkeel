# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Validate the JSON field types of the release evidence."""

import json

Object = dict[str, object]


def require(condition: bool, message: str) -> None:
    if not condition:
        raise ValueError(message)


def loads(text: str) -> object:
    def unique(pairs: list[tuple[str, object]]) -> Object:
        result: Object = {}
        for key, value in pairs:
            require(key not in result, f"duplicate JSON key: {key}")
            result[key] = value
        return result

    return json.loads(text, object_pairs_hook=unique)


def obj(value: object) -> Object:
    if not isinstance(value, dict):
        raise ValueError("expected a JSON object")
    return value


def array(value: object) -> list[object]:
    if not isinstance(value, list):
        raise ValueError("expected a JSON array")
    return value


def text(value: object) -> str:
    if not isinstance(value, str) or not value:
        raise ValueError("expected nonempty text")
    return value
