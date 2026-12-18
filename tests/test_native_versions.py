# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT

"""The committed request schema refuses each request that the collector refuses.

A Rust test ties that schema to `Version::ALL` of the `archkeel-facts` protocol.
"""

import json
from pathlib import Path
from typing import Any

import pytest
from jsonschema import Draft202012Validator

SCHEMA = Path(__file__).parents[1] / "src/engine/facts/schema/archkeel-request.schema.json"


def _request(version: str = "17.0.0") -> dict[str, Any]:
    scope: dict[str, Any] = {"roots": ["src"], "namespace": "shop"}
    if version in {"18.0.0", "19.0.0"}:
        scope["exclude_test_sources"] = False
    return {
        "protocol_version": version,
        "source": {"root": "/repository", "git_head": "a" * 40, "dirty": False},
        "scope": scope,
        "resolver": {"language": "typescript", "tsconfig": "tsconfig.json"},
    }


def _refused() -> list[dict[str, Any]]:
    cases: list[dict[str, Any]] = []
    for mutate in [
        lambda r: r["scope"].update(exclude_test_sources=False),  # on 17.0.0
        lambda r: r["scope"].update(exclude_test_sources=None),
        lambda r: r["resolver"].update(bundler=False),
        lambda r: r["resolver"].update(bundler=None),
        lambda r: r.update(extra=1),
        lambda r: r["source"].update(dirty="yes"),
        lambda r: r.update(protocol_version="7.0.0"),
        lambda r: r.update(protocol_version="16.0.0"),
        lambda r: r["resolver"].update(language="python"),
    ]:
        case = _request()
        mutate(case)
        cases.append(case)
    nine = _request("18.0.0")
    del nine["scope"]["exclude_test_sources"]
    # 19.0.0 carries only the Python resolver, and the Python resolver only 19.0.0 (AD-334).
    ten = _request("19.0.0")
    ten["scope"]["exclude_test_sources"] = False
    # A retired version names the source `snapshot`; the schema refuses it (AD-4142).
    retired = []
    for version in ("3.0.0", "8.0.0", "9.0.0", "10.0.0"):
        old = _request()
        old["snapshot"] = old.pop("source")
        old["protocol_version"] = version
        retired.append(old)
    return [*cases, nine, ten, *retired]


@pytest.mark.parametrize("request_value", _refused())
def test_the_schema_refuses_what_the_collector_refuses(request_value: dict[str, Any]) -> None:
    validator = Draft202012Validator(json.loads(SCHEMA.read_text(encoding="utf-8")))
    assert not validator.is_valid(request_value)


@pytest.mark.parametrize("version", ["17.0.0", "18.0.0"])
def test_the_schema_accepts_what_the_collector_accepts(version: str) -> None:
    validator = Draft202012Validator(json.loads(SCHEMA.read_text(encoding="utf-8")))
    value = _request(version)
    assert validator.is_valid(value)
    value["resolver"]["bundler"] = True
    assert validator.is_valid(value)
