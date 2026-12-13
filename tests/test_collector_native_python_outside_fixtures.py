# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Positive/negative controls for out-of-scan malformed Python fixtures (P0-3)."""

from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path

from corpus_support import commit_tree


def _write_repo(root: Path, include_broken_in_scope: bool) -> None:
    root.mkdir(parents=True, exist_ok=True)
    (root / "archkeel.toml").write_text(
        '[scan]\nlanguage = "python"\nroots = ["demo"]\nnamespace = "demo"\n',
        encoding="utf-8",
    )
    (root / ".archkeel.json").write_text(
        json.dumps(
            {
                "schema": "archkeel-contract-6",
                "id": "demo",
                "responsibilities": ["Demo."],
                "rules": [
                    {
                        "id": "REQUIRES-COMPLETE",
                        "kind": "complete_requires",
                        "rationale": "All cross-component imports are declared.",
                        "provenance": ["docs/architecture.md"],
                        "decided_by": "architect",
                    }
                ],
            }
        ),
        encoding="utf-8",
    )
    (root / "demo" / "app").mkdir(parents=True, exist_ok=True)
    (root / "demo" / "__init__.py").write_text("", encoding="utf-8")
    (root / "demo" / "app" / "__init__.py").write_text("", encoding="utf-8")
    (root / "demo" / "app" / "main.py").write_text(
        "def ok() -> int:\n    return 1\n", encoding="utf-8"
    )
    if include_broken_in_scope:
        (root / "demo" / "app" / "broken.py").write_text("  import sys\n", encoding="utf-8")
    (root / "demo" / "app" / ".archkeel.json").write_text(
        json.dumps({"schema": "archkeel-contract-6", "id": "app", "responsibilities": ["App."]}),
        encoding="utf-8",
    )

    fixture = root / "tests_ce" / "fixtures" / "nested" / "indented_import.scr.py"
    fixture.parent.mkdir(parents=True, exist_ok=True)
    fixture.write_text("  import json\n", encoding="utf-8")
    commit_tree(root)


def _validate_json(root: Path) -> tuple[int, dict[str, object]]:
    proc = subprocess.run(
        [
            sys.executable,
            "-m",
            "archkeel.cli",
            "validate",
            "--config",
            str(root / "archkeel.toml"),
            "--json",
        ],
        capture_output=True,
        text=True,
        check=False,
    )
    return proc.returncode, json.loads(proc.stdout)


def test_out_of_scan_fixture_emits_no_gap_while_in_scope_malformed_file_keeps_gap(
    tmp_path: Path, release_core: Path
) -> None:
    clean_root = tmp_path / "clean"
    _write_repo(clean_root, include_broken_in_scope=False)
    _, clean = _validate_json(clean_root)
    assert clean["frame"]["collection_gaps"] == [], clean["frame"]["collection_gaps"]
    assert clean["frame"]["rules"]["REQUIRES-COMPLETE"][1] == "PASS", clean["frame"]["rules"]
    assert "indented_import.scr.py" not in json.dumps(clean)

    broken_root = tmp_path / "broken"
    _write_repo(broken_root, include_broken_in_scope=True)
    broken_rc, broken = _validate_json(broken_root)
    assert broken_rc != 0
    gaps_text = json.dumps(broken["frame"]["collection_gaps"])
    assert "demo/app/broken.py" in gaps_text
    assert "indented_import.scr.py" not in gaps_text
    assert "outside_file_withholds_symbols" not in gaps_text
