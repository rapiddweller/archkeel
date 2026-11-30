# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The paired release capture keeps the compiler evidence of a system window."""

import hashlib
import json
import shutil
import subprocess
import zipfile
from pathlib import Path

import pytest
from core_support import run
from corpus_support import commit_tree
from rust_repository import repository, rule
from rustc_dev_support import needs_rustc_dev

from archkeel.cli import core_only
from archkeel.cli.core_binary import collector_workers
from tools import release_system


@needs_rustc_dev
def test_the_release_comparison_proves_a_move_from_real_system_frames(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("ARCHKEEL_ALLOW_BUILD", "1")
    monkeypatch.setenv("ARCHKEEL_FACTS_CACHE", str(tmp_path / "facts"))
    source = "native.app.owner"
    target = f"{source}.implementation"
    impl = "crates/app/src/owner/implementation.rs"
    root = repository(
        tmp_path / "repo",
        release_core,
        {
            "crates/app/src/lib.rs": "pub mod owner;\n",
            "crates/app/src/owner.rs": (
                "mod implementation;\nstruct Value;\n"
                'pub fn check() -> String { format!("{}", Value) }\n'
            ),
            impl: (
                "impl std::fmt::Display for super::Value {\n"
                "    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {\n"
                '        out.write_str("value")\n    }\n}\n'
            ),
        },
        rules=(
            rule(
                "NO-IMPL",
                "forbidden_dependency",
                source=source,
                target=target,
                include_type_checking=True,
            ),
        ),
        type_reach=True,
    )
    config = root / "system.json"
    config.write_text(
        json.dumps(
            {
                "schema_version": "archkeel-system-contract-1",
                "kind": "system",
                "title": "Release fixture",
                "parts": [
                    {
                        "id": "rust",
                        "title": "Rust",
                        "config": "archkeel.toml",
                        "responsibilities": ["Check the fixture."],
                        "forbidden_responsibilities": ["Check code outside the fixture."],
                        "provides": ["The Rust verdict."],
                    }
                ],
                "interfaces": [],
                "rules": [],
            }
        )
    )
    base = commit_tree(root)
    implementation = root / impl
    implementation.write_text(
        "// The implementation starts one line later.\n" + implementation.read_text()
    )
    commit_tree(root)

    # Replace the install step. The production capture still selects the CLI arguments.
    native = tmp_path / "_native"
    native.mkdir()
    binary = native / "archkeel-core"
    for original, installed in zip(
        (release_core, *collector_workers(release_core)),
        (binary, *collector_workers(binary)),
        strict=True,
    ):
        shutil.copy2(original, installed)
        installed.with_suffix(".sha256").write_text(
            hashlib.sha256(installed.read_bytes()).hexdigest()
        )
    monkeypatch.setattr(core_only, "locate_core", lambda: binary)
    wheel = tmp_path / "candidate.whl"
    with zipfile.ZipFile(wheel, "w") as archive:
        archive.write(release_core, release_system.MEMBER)
    real_run = subprocess.run

    def run_with_local_core(command, **kwargs):
        if command[0] != "uv":
            return real_run(command, **kwargs)
        code, result = run(*(argument for argument in command[9:] if argument != "--json"))
        assert result["outcome"] == "verdict", result
        frame = result["frame"]
        inventory = "WINDOWS-ACCEPTED/rust"
        assert frame["window_inventory"][inventory] == {
            "count": len(frame["windows"][inventory]),
            "complete": True,
        }
        assert frame["rules"][inventory] == ["windows_accepted", "UNKNOWN"]
        return subprocess.CompletedProcess(command, code, stdout=json.dumps(result), stderr="")

    monkeypatch.setattr(release_system.subprocess, "run", run_with_local_core)
    output = tmp_path / "comparison.json"
    assert (
        release_system.cli(
            [
                "compare",
                str(wheel),
                base,
                "--root",
                str(root),
                "--config",
                config.name,
                "--output",
                str(output),
            ]
        )
        == 0
    )
    report = json.loads(output.read_text())
    [move] = [
        row
        for row in report["moved_windows"]
        if (row["evidence"]["before"]["caller"], row["evidence"]["before"]["target"])
        == (source, target)
    ]
    assert move["before"]["id"] != move["after"]["id"]
    assert move["evidence"]["target_before"] == {"path": impl, "line": 1}
    assert move["evidence"]["target_after"] == {"path": impl, "line": 2}
    assert move["after"]["id"] not in {row["id"] for row in report["new_windows"]}
    assert move["before"]["id"] not in {row["id"] for row in report["removed_windows"]}
