# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Observe the compiler inputs and receipts of real Rust scans."""

import os
import shlex
import shutil
from pathlib import Path

import pytest
from rust_repository import APP, CRATE_RULES, repository, rule, validate
from rustc_dev_support import needs_rustc_dev, use_worker_facts_cache

pytestmark = [needs_rustc_dev, pytest.mark.skipif(os.name != "posix", reason="Uses a shell shim")]


def _observe_cargo(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    release_fault: str = "",
    *,
    fail_resolve: bool = False,
) -> Path:
    bin_dir = tmp_path / "bin"
    bin_dir.mkdir()
    trace = tmp_path / "cargo-trace"
    log = shlex.quote(str(trace))
    for program in ("rustup", "cargo"):
        real = shutil.which(program)
        assert real
        shim = bin_dir / program
        command = f'{shlex.quote(real)} "$@" || status=$?\n'
        if fail_resolve:
            command = (
                'case " $* " in\n'
                "  *' metadata '*' --all-features '*) status=101 ;;\n"
                f"  *) {command.rstrip()} ;;\n"
                "esac\n"
            )
        shim.write_text(
            "#!/bin/sh\n"
            'case " $* " in\n'
            "  *' metadata '*)\n"
            f"    printf 'metadata {program} %s\\n' \"$*\" >> {log} ;;\n"
            "esac\n"
            "status=0\n"
            f"{command}"
            'case " $* " in\n'
            f"  *' metadata '*) printf 'metadata-status %s\\n' \"$status\" >> {log} ;;\n"
            "esac\n"
            '[ "$status" = 0 ] || exit "$status"\n'
            'if [ -n "${AK_FACTS_DIR:-}" ]; then\n'
            '  stage=check; [ "${AK_FACTS_INDIRECT_CALLS:-}" != 1 ] || stage=release\n'
            '  for receipt in "$AK_FACTS_DIR"/*.jsonl; do\n'
            '    [ -f "$receipt" ] || continue\n'
            r"""    kinds=$(sed -n 's/^{"k":"\([^"]*\)".*/\1/p' "$receipt" | sort -u)"""
            "\n"
            f'    printf \'receipt %s %s %s\\n\' "$stage" "$AK_FACTS_CFG" '
            f'"$(echo $kinds)" >> {log}\n'
            f'    case "$stage:{release_fault}:$AK_FACTS_CFG" in\n'
            "      release:missing:* | release:partial:all-features | "
            "release:partial:feature:app/slot)\n"
            '        mv "$receipt" "$receipt.missing" ;;\n'
            """      release:corrupt:*) awk 'NR==3 {$0="corrupt"} {print}' "$receipt" """
            '> "$receipt.tmp" && mv "$receipt.tmp" "$receipt" ;;\n'
            "    esac\n"
            "  done\n"
            f'  [ "$stage:{release_fault}" != release:failed ] || exit 1\n'
            "fi\n"
        )
        shim.chmod(0o755)
    monkeypatch.setenv("PATH", f"{bin_dir}{os.pathsep}{os.environ['PATH']}")
    return trace


@pytest.mark.parametrize(
    ("configured", "release_fault"),
    [
        (True, ""),
        (False, ""),
        (True, "missing"),
        (True, "failed"),
        (True, "corrupt"),
        (True, "partial"),
    ],
    ids=["written", "windows-only", "missing", "failed", "corrupt", "partial"],
)
def test_release_door_coverage_requires_verified_receipts(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    configured: bool,
    release_fault: str,
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    forbidden = rule(
        "RELEASE-DOOR",
        "forbidden_dependency",
        source="native.app.release_only",
        target="native.base_crate",
        include_type_checking=True,
    )
    check_door = rule(
        "CHECK-DOOR",
        "forbidden_dependency",
        source="native.app.check_only",
        target="native.base_crate",
        include_type_checking=True,
    )
    release_feature = {**forbidden, "id": "FEATURE-DOOR", "source": "native.app.feature_only"}
    root = repository(
        tmp_path / "repo",
        release_core,
        files={
            "crates/app/Cargo.toml": APP + "\n[features]\nslot = []\n",
            "crates/app/src/lib.rs": "pub mod release_only;\npub mod check_only;\n"
            "pub mod feature_only;\n"
            "pub fn apply(f: fn()) { f(); }\n",
            "crates/app/src/release_only.rs": "#[cfg_attr(debug_assertions, cfg(any()))]\n"
            "pub fn run() { base_crate::make(); }\n",
            "crates/app/src/check_only.rs": "#[cfg(debug_assertions)]\n"
            "pub fn run() { base_crate::make(); }\n",
            "crates/app/src/feature_only.rs": "#[cfg_attr(debug_assertions, cfg(any()))]\n"
            '#[cfg_attr(not(feature = "slot"), cfg(any()))]\n'
            "pub fn run() { base_crate::make(); }\n",
        },
        rules=(CRATE_RULES[0], forbidden, check_door, release_feature)
        if configured
        else (CRATE_RULES[0],),
        type_reach=configured,
    )
    trace = _observe_cargo(tmp_path, monkeypatch, release_fault)
    frame = validate(root)["frame"]
    if configured:
        assert frame["rules"]["CHECK-DOOR"][1] == "FAIL", frame["rules"]
    if release_fault:
        expected = "FAIL" if release_fault == "partial" else "UNKNOWN"
        assert frame["rules"]["RELEASE-DOOR"][1] == expected, frame["rules"]
        missing_rule = "FEATURE-DOOR" if release_fault == "partial" else "RELEASE-DOOR"
        assert frame["rules"][missing_rule][1] == "UNKNOWN", frame["rules"]
        assert "written site coverage" in str(frame["explained"][missing_rule])
        return
    assert frame["rust_indirect_calls"]["complete"], frame["rust_indirect_calls"]
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL", frame["rules"]
    assert any(
        row["site"]["file"] == "crates/app/src/lib.rs" and "fn_pointer" in row["kinds"]
        for row in frame["rust_indirect_calls"]["windows"]
    )
    if configured:
        assert frame["rules"]["RELEASE-DOOR"][1] == "FAIL", frame["rules"]
        assert frame["rules"]["FEATURE-DOOR"][1] == "FAIL", frame["rules"]
        assert any(
            frame["locations"][site]["path"] == "crates/app/src/release_only.rs"
            and frame["locations"][site]["line"] == 2
            for row in frame["details"]["RELEASE-DOOR"]
            for site in row["evidence"]
        )
    records: dict[tuple[str, str], set[str]] = {}
    for line in trace.read_text().splitlines():
        if line.startswith("receipt "):
            _, stage, config, *kinds = line.split()
            records.setdefault((stage, config), set()).update(kinds)
    configs = ("default", "no-default-features", "all-features", "feature:app/slot")
    stages = ("check", "release") if configured else ("release",)
    assert set(records) == {(stage, config) for stage in stages for config in configs}
    window_rows = {"build", "str", "end", "indirect_inventory", "indirect_call"}
    door_rows = {"door_bindings", "door_site"}
    for config in configs:
        kinds = records["release", config]
        if configured:
            assert window_rows | door_rows <= kinds <= window_rows | door_rows | {"door_unlocated"}
            check_rows = {"build", "str", "end", "cfg_gate"} | door_rows
            assert check_rows <= records["check", config] <= check_rows | {"door_unlocated"}
        else:
            assert kinds == window_rows
