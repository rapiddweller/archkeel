# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A tsconfig alias supplies a compiler target. The runtime needs the bundler premise (#828)."""

import hashlib
import json
from pathlib import Path

import pytest
from test_collector_false_pass_sources import BASE
from ts_validate import _validate


@pytest.mark.parametrize(
    ("resolution", "opt_in", "generated", "held"),
    [
        ("bundler", False, False, True),
        ("bundler", True, False, False),
        ("nodenext", True, False, True),
        ("bundler", True, True, False),
        ("bundler", False, True, True),
    ],
    ids=["default", "opt-in", "incompatible", "bundled-copy", "default-copy"],
)
def test_alias_runtime_premise(
    tmp_path: Path,
    release_core: Path,
    resolution: str,
    opt_in: bool,
    generated: bool,
    held: bool,
) -> None:
    compiler = {
        "module": "esnext" if resolution == "bundler" else resolution,
        "moduleResolution": resolution,
        "paths": {"@b/*": ["./src/b/*"]},
    }
    specifier = "@b/b"
    config = BASE["archkeel.toml"] + ("bundler = true\n" if opt_in else "")
    source = f'import {{hidden}} from "{specifier}";\nhidden();\n'
    copies = {}
    if generated:
        digest = hashlib.sha256(source.encode()).hexdigest()
        copies = {
            "dist/a.runtime.js": f"// Generated from ../src/a/a.ts; source-sha256={digest}\n"
            "// Owner: tools/gen.py. Edit the source.\n// Check: tools/check.py\n",
            "tools/gen.py": "pass\n",
            "tools/check.py": "pass\n",
        }
    frame = _validate(
        tmp_path,
        release_core,
        {
            "tsconfig.json": json.dumps({"compilerOptions": compiler, "include": ["src"]}),
            "archkeel.toml": config,
            "src/a/a.ts": source,
            **copies,
        },
    )["frame"]
    assert frame["rules"]["REQUIRES"][1] == "FAIL"
    # The gap leaves the runtime target of an import unknown, not a file or its owner: the rule on
    # the files has its verdict with or without the gap (AD-1560, a resolution gap reads no layout).
    assert frame["rules"]["ASSIGNMENT"][1] == "PASS"
    reasons = [gap["reason"] for gap in frame["collection_gaps"]]
    assert (f"Local alias runtime conditions are not proven: {specifier}" in reasons) == held
    active = opt_in and resolution == "bundler"
    assert ("the bundler's aliases match tsconfig paths" in frame["premise"]) == active
    assert "a stated generated copy" not in frame["premise"]


def test_package_tsconfig_paths_resolve_a_re_export(tmp_path: Path, release_core: Path) -> None:
    result = _validate(
        tmp_path,
        release_core,
        {
            "archkeel.toml": BASE["archkeel.toml"] + "bundler = true\n",
            "tsconfig.json": '{"extends":"@example/tsconfig/base.json","include":["src"]}',
            "node_modules/@example/tsconfig/package.json": '{"name":"@example/tsconfig"}',
            "node_modules/@example/tsconfig/base.json": json.dumps(
                {
                    "compilerOptions": {
                        "module": "esnext",
                        "moduleResolution": "bundler",
                        "paths": {"@ports/*": ["${configDir}/src/b/*"]},
                    }
                }
            ),
            "src/a/a.ts": 'export { hidden as door } from "@ports/b";\n',
        },
    )
    frame = result["frame"]
    assert (result["status"], frame["rules"]["REQUIRES"][1]) == ("FAIL", "FAIL"), frame
    assert frame["collection_gaps"] == []
    [detail] = frame["details"]["REQUIRES"]
    assert (detail["source"], detail["target"]) == ("app.src.a.a_x2e_ts", "app.src.b.b_x2e_ts")
    assert any(
        site["path"] == "src/a/a.ts" and site["line"] == 1
        for site in (frame["locations"][evidence] for evidence in detail["evidence"])
    )


def test_removed_base_url_refuses_before_reporting_a_verdict(
    tmp_path: Path, release_core: Path
) -> None:
    result = _validate(
        tmp_path,
        release_core,
        {"tsconfig.json": '{"compilerOptions":{"baseUrl":"./src"},"include":["src"]}'},
    )
    assert result["outcome"] == "command_refused", result
    assert result["status"] is None and result["exit_code"] == 2, result
    assert "frame" not in result, result
    assert "TS5102" in result["refusal"]["message"] and "baseUrl" in result["refusal"]["message"]
