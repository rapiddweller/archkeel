# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check the Rust production scope (AD-2406) and optional test-source filter (AD-313).

Consumer: the core. It sends `scope.exclude_test_sources`. The collector owns the `cfg(test)`
rule, so the sources below cover each form of test code of Rust: a sibling file, a `path` file,
an inline module with a file, a `#[test]` function, the `tests/`, `benches/` and `examples/`
targets and a production file that only has a name like a test. A build script stays in scope.
"""

from __future__ import annotations

import json
import subprocess
import zlib
from pathlib import Path
from typing import Any

SOURCES = {
    "crates/Cargo.toml": '[package]\nname = "app"\nbuild = "build.rs"\n'
    '[dev-dependencies]\nserde_json = "1"\n',
    "crates/src/lib.rs": "mod prod_tests;\n#[cfg(test)] mod tests;\n"
    '#[cfg(test)] #[path = "lib_cases.rs"] mod cases;\n#[cfg(test)] mod inline { mod deep; }\n'
    "#[test] fn alone() { let _ = serde_json::json!(1); }\n",
    "crates/src/prod_tests.rs": "pub fn p() {}\n",
    "crates/src/tests.rs": "fn t() { let _ = serde_json::json!(1); }\n",
    "crates/src/lib_cases.rs": "fn c() {}\n",
    "crates/src/inline/deep.rs": "fn d() {}\n",
    "crates/tests/it.rs": "fn i() {}\n",
    "crates/benches/b.rs": "fn b() {}\n",
    "crates/examples/e.rs": "fn e() {}\n",
    "crates/build.rs": "fn main() {}\n",
}
PRODUCTION = ["crates/build.rs", "crates/src/lib.rs", "crates/src/prod_tests.rs"]


def _reply(root: Path, binary: Path, *, exclude: bool) -> dict[str, Any]:
    for name, text in SOURCES.items():
        (root / name).parent.mkdir(parents=True, exist_ok=True)
        (root / name).write_text(text)
    request = {
        "protocol_version": "9.0.0",
        "snapshot": {"root": str(root), "git_head": "a" * 40, "dirty": False},
        "scope": {"roots": ["crates"], "namespace": "native", "exclude_test_sources": exclude},
        "resolver": {"language": "rust"},
    }
    done = subprocess.run(
        [str(binary)], input=json.dumps(request).encode(), capture_output=True, check=True
    )
    reply: dict[str, Any] = json.loads(zlib.decompress(done.stdout))
    return reply


def test_an_excluding_request_selects_only_production_files(
    tmp_path: Path, rust_binary: Path
) -> None:
    facts = _reply(tmp_path, rust_binary, exclude=True)["facts"]

    selected = [rel for rel in facts["coverage"]["selected_files"] if rel.endswith(".rs")]
    assert selected == PRODUCTION
    assert [item["rel_path"] for item in facts["files"] if item["rel_path"].endswith(".rs")] == (
        PRODUCTION
    )
    assert facts["coverage"]["gaps"] == []


def test_a_request_keeps_test_targets_without_widening_production_cfg(
    tmp_path: Path, rust_binary: Path
) -> None:
    facts = _reply(tmp_path, rust_binary, exclude=False)["facts"]

    selected = [rel for rel in facts["coverage"]["selected_files"] if rel.endswith(".rs")]
    expected = sorted(
        [*PRODUCTION, "crates/benches/b.rs", "crates/examples/e.rs", "crates/tests/it.rs"]
    )
    assert selected == expected
    assert [
        item["rel_path"] for item in facts["files"] if item["rel_path"].endswith(".rs")
    ] == expected
    reasons = [gap["data"]["reason"] for gap in facts["coverage"]["gaps"]]
    assert len(reasons) == 1
    assert reasons[0].startswith("The macro serde_json::json! is no macro_rules!")
