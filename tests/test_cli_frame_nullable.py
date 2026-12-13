# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Validate real nullable collector symbols against the generated core frame schema."""

import copy
import json
import subprocess
import zlib
from pathlib import Path

import pytest
from conftest import build_native_copy
from test_cli_core_only_scan import command
from test_cli_native_python_imports import project, rules

from archkeel.cli import core_schema


def test_access_location_validation_handles_optional_and_malformed_fields() -> None:
    from archkeel.cli.core_evidence import Location, check_access_locations
    from archkeel.cli.core_frame import CoreError

    locations = {"E": Location("a.py", 1)}
    valid: list[dict[str, object]] = [
        {},
        {"access_conformance": {}},
        {"access_conformance": {"items": [{}]}},
    ]
    for verification in valid:
        check_access_locations(verification, locations)
    check_access_locations({"access_conformance": {"items": [{"evidence": ["E"]}]}}, locations)
    for bad in (
        None,
        {"access_conformance": None},
        {"access_conformance": {"items": None}},
        {"access_conformance": {"items": [{"evidence": None}]}},
        {"access_conformance": {"items": [{"evidence": ["missing"]}]}},
    ):
        with pytest.raises(CoreError):
            check_access_locations(bad, locations)


def test_real_symbol_parameters_fit_frame_schema_and_real_frame_passes_shell(
    release_core: Path, tmp_path: Path, tmp_path_factory: pytest.TempPathFactory
) -> None:
    root = project(
        tmp_path,
        {
            "src/app/__init__.py": "",
            "src/app/client.py": "def probe(first: int, second='present'):\n    return first\n",
            "src/app/service.py": "VALUE = 1\n",
        },
        # The default FORBID rule contradicts the grant of `client` to `service`: the core refuses.
        contract_rules=rules()[1:],
    )
    scan = subprocess.run(
        [str(release_core), "scan"],
        input=json.dumps(
            {
                "protocol": "archkeel-core-scan-2",
                "mode": "verification",
                "root": str(root),
                "config": "archkeel.toml",
            }
        ),
        text=True,
        capture_output=True,
        check=False,
    )
    assert scan.returncode == 0, scan.stderr
    request = json.loads(scan.stdout)["frame"]["self_test"]["collect"]["request"]
    collector = build_native_copy(
        tmp_path_factory, "native-python", binary="archkeel-python-collector"
    )
    reply = subprocess.run(
        [str(collector)],
        input=json.dumps(request).encode(),
        capture_output=True,
        check=True,
    ).stdout
    facts = json.loads(zlib.decompress(reply))["facts"]
    symbols = next(
        section["records"] for section in facts["sections"] if section["name"] == "symbols"
    )
    record = next(record for record in symbols if record["data"].get("name") == "probe")
    parameters = record["data"]["parameters"]
    assert parameters[0]["annotation"] == "int" and parameters[0]["default"] is None
    assert parameters[1]["annotation"] is None and parameters[1]["default"] == "'present'"
    schema = core_schema._schema("archkeel-core-frame-2.schema.json")
    symbol_schema = schema["$defs"]["Record_SymbolFact"]
    assert core_schema._problem(record, symbol_schema, schema, "symbol") is None
    core_schema.check_frame(json.loads(scan.stdout)["frame"])

    done = command(release_core, root, "--json")
    assert "breaks its schema" not in done.stderr, done.stderr
    assert json.loads(done.stdout)["frame"]

    for field in ("annotation", "default"):
        changed = copy.deepcopy(record)
        changed["data"]["parameters"][0][field] = 123
        assert core_schema._problem(changed, symbol_schema, schema, "symbol") is not None
    for bad in (None, 123, True):
        changed = copy.deepcopy(record)
        changed["data"]["parameters"][0]["name"] = bad
        assert core_schema._problem(changed, symbol_schema, schema, "symbol") is not None
    changed = copy.deepcopy(record)
    del changed["data"]["parameters"][0]["default"]
    assert core_schema._problem(changed, symbol_schema, schema, "symbol") is not None
