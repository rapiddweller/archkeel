# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""One exact constant grant through the Python collector and native verification."""

import json
import subprocess
import sys
from pathlib import Path

import pytest
from contract_projects import project, rule
from contract_tree import node
from test_cli_core_only_scan import command

PROVIDER = "LIMIT: int = 7\nOTHER: int = 8\nOWN = LIMIT\n"
LIMIT = "from app.provider import LIMIT\nVALUE = LIMIT\n"
OTHER = "from app.provider import OTHER\nVALUE = OTHER\n"


def _project(
    tmp_path: Path, *, signatures: bool = False, module_grant: bool = False, **sources: str
) -> Path:
    files = {
        "src/app/__init__.py": "",
        "src/app/provider/__init__.py": PROVIDER,
        "src/app/allowed/__init__.py": "",
        "src/app/other/__init__.py": "",
    }
    files.update({f"src/app/{path}": text for path, text in sources.items()})
    return project(
        tmp_path,
        "python",
        files,
        rules=[rule("REQ", "complete_requires")]
        + ([rule("SIG", "signature_conformity")] if signatures else []),
        nodes={
            "src/app/provider": node(
                "provider",
                **({"modules": ["app.provider"]} if module_grant else {}),
                constants=[
                    {"name": name, "type": "integer", "binding": f"app.provider:{name}"}
                    for name in ("LIMIT", "OTHER")
                ],
            ),
            "src/app/allowed": node(
                "allowed",
                requires=[
                    {
                        "component": "provider",
                        "rationale": "Read the limit.",
                        "through": [],
                        "constants": ["LIMIT"],
                        **({"modules": ["app.provider"]} if module_grant else {}),
                    }
                ],
            ),
            "src/app/other": node("other"),
        },
    )


def _verify(core_binary: Path, root: Path) -> tuple[int, dict]:
    subprocess.run(
        [
            sys.executable,
            "-I",
            "-c",
            "import sys; sys.path.insert(0, 'src'); import app.allowed, app.other",
        ],
        cwd=root,
        check=True,
        capture_output=True,
    )
    result = command(core_binary, root, "--no-init", "--json")
    response = json.loads(result.stdout)
    assert response["outcome"] == "verdict", response
    return result.returncode, response["frame"]


@pytest.mark.parametrize(
    ("consumer", "text", "verdict", "target"),
    [
        ("allowed", LIMIT, "PASS", None),
        ("allowed", OTHER, "FAIL", "app.provider:OTHER"),
        (
            "allowed",
            "from app.provider import OTHER as LIMIT\nVALUE = LIMIT\n",
            "FAIL",
            "app.provider:OTHER",
        ),
        ("other", LIMIT, "FAIL", "app.provider"),
        ("allowed", "", "PASS", None),
    ],
)
def test_constant_grant_is_exact_and_optional(
    tmp_path: Path, core_binary: Path, consumer: str, text: str, verdict: str, target: str | None
) -> None:
    root = _project(tmp_path, **{f"{consumer}/__init__.py": text})
    code, frame = _verify(core_binary, root)
    assert frame["rules"]["REQ"] == ["complete_requires", verdict], frame
    if target is None:
        assert code == 0 and frame["rules"]["S8-CONFORMITY"][1] == "PASS", frame
    else:
        assert code == 1, frame
        cause = (
            "undeclared component dependency" if consumer == "other" else "missing dependency port"
        )
        assert [
            (row["source_component"], row["target_component"], row["target"], row["cause"])
            for row in frame["details"]["REQ"]
        ] == [(consumer, "provider", target, cause)]


@pytest.mark.parametrize("signatures", [False, True])
def test_same_name_with_changed_kind_does_not_pass(
    tmp_path: Path, core_binary: Path, signatures: bool
) -> None:
    root = _project(
        tmp_path,
        signatures=signatures,
        **{
            "provider/__init__.py": "def LIMIT() -> int:\n    return 7\nOTHER: int = 8\n",
            "allowed/__init__.py": LIMIT,
        },
    )
    code, frame = _verify(core_binary, root)
    assert code == 1 and frame["rules"]["REQ"] == ["complete_requires", "FAIL"], frame
    if signatures:
        assert frame["rules"]["SIG"] == ["signature_conformity", "FAIL"], frame


@pytest.mark.parametrize(
    ("provider", "verdict"),
    [
        (PROVIDER, "PASS"),
        (PROVIDER.replace("LIMIT: int", "LIMIT"), "PASS"),
        (PROVIDER.replace("LIMIT: int = 7", "LIMIT = 'seven'"), "FAIL"),
        ("from typing import Any\n" + PROVIDER.replace("LIMIT: int", "LIMIT: Any"), "UNKNOWN"),
    ],
)
def test_constant_annotation_proof_is_independent(
    tmp_path: Path, core_binary: Path, provider: str, verdict: str
) -> None:
    root = _project(
        tmp_path,
        signatures=True,
        **{"provider/__init__.py": provider, "allowed/__init__.py": LIMIT},
    )
    code, frame = _verify(core_binary, root)
    assert frame["rules"]["REQ"] == ["complete_requires", "PASS"], frame
    assert frame["rules"]["SIG"] == ["signature_conformity", verdict], frame
    assert code == {"PASS": 0, "FAIL": 1, "UNKNOWN": 3}[verdict], frame
    assert "S8-CONFORMITY" not in frame["rules"]


@pytest.mark.parametrize("module_grant", [False, True])
def test_unproven_constant_kind_only_holds_matching_selector(
    tmp_path: Path, core_binary: Path, module_grant: bool
) -> None:
    root = _project(
        tmp_path,
        module_grant=module_grant,
        **{
            "provider/__init__.py": "LIMIT: frozenset[int] = frozenset([7])\nOTHER: int = 8\n",
            "allowed/__init__.py": LIMIT,
        },
    )
    code, frame = _verify(core_binary, root)
    verdict = "PASS" if module_grant else "UNKNOWN"
    assert frame["rules"]["REQ"] == ["complete_requires", verdict], frame
    assert code == 3 and frame["rules"]["S8-CONFORMITY"][1] == "UNKNOWN", frame


def test_unresolved_constant_publication_does_not_pass(tmp_path: Path, core_binary: Path) -> None:
    root = _project(
        tmp_path,
        **{
            "provider/__init__.py": "from .values import *\n",
            "provider/values.py": PROVIDER + "__all__ = [name for name in ('LIMIT', 'OTHER')]\n",
            "allowed/__init__.py": LIMIT,
        },
    )
    _, frame = _verify(core_binary, root)
    assert frame["rules"]["REQ"] == ["complete_requires", "UNKNOWN"], frame
