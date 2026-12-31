# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Constructing a record does not run its Serde callback."""

from __future__ import annotations

import os
import re
import shutil
import subprocess
from pathlib import Path
from typing import Any

import pytest
from core_support import runtime_statuses as statuses
from rust_repository import APP, BASE, claims, component, repository, rule, validate

pytestmark = pytest.mark.skipif(shutil.which("cargo") is None, reason="Rust runs the fixtures")

PRODUCER = "native.app.producer"
RECORD = "native.base_crate.record"
SKIP = "native.base_crate.skip"
RECORD_FILE = "crates/base/src/record/mod.rs"
RECORD_SOURCE = """\
use serde::Serialize;
#[derive(Serialize)]
pub struct Record {
    #[serde(default, skip_serializing_if = "crate::skip::omitted")]
    pub field: Option<u8>,
}
"""
SKIP_SOURCE = """\
use std::sync::atomic::{AtomicBool, Ordering};
pub(crate) static HIT: AtomicBool = AtomicBool::new(false);
pub(crate) trait Present { fn present(&self) -> bool; }
impl<T> Present for Option<T> {
    fn present(&self) -> bool {
        HIT.store(true, Ordering::Relaxed);
        self.is_some()
    }
}
pub(crate) fn omitted<T: Present>(value: &T) -> bool { !value.present() }
"""
PRIVATE_BOUND = """\
#[allow(private_bounds)]
pub fn encode_field<T: crate::skip::Present>(field: &T) -> bool {
    crate::skip::omitted(field)
}
"""


def _missing_crates() -> list[str]:
    lock = (Path(__file__).with_name("rust_serde_dispatch.lock")).read_text(encoding="utf-8")
    home = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo"))
    cached = {path.name for path in home.glob("registry/cache/*/*.crate")}
    needed = re.findall(r'name = "([^"]+)"\nversion = "([^"]+)"\nsource = "registry\+', lock)
    return [
        f"{name}-{version}" for name, version in needed if f"{name}-{version}.crate" not in cached
    ]


def _require_registry_crates() -> None:
    """The fixture builds `serde` and `serde_json` from the lock file. Locally, a test that cannot
    run reads NOT RUN with its reason, never as a pass and never as a silent UNKNOWN. In CI,
    `_fetch_registry_crates` gets the crates: the pinned versions are not those of `native/`."""
    missing = _missing_crates()
    if missing and not os.environ.get("CI"):
        pytest.skip(f"NOT RUN: the cargo registry cache lacks {', '.join(missing[:4])}")


def _fetch_registry_crates(root: Path) -> None:
    """The one online step of the fixture: the crates of its own lock file (`--locked`). The
    build and the check that follow stay offline."""
    if _missing_crates():
        done = subprocess.run(
            ["cargo", "fetch", "--locked", "--manifest-path", str(root / "crates/Cargo.toml")],
            capture_output=True,
            text=True,
            check=False,
        )
        assert done.returncode == 0, done.stderr


def _exact(
    label: str, needs: tuple[str, ...], *modules: str, public: tuple[str, ...] = ()
) -> dict[str, Any]:
    # v6 grants the operations that the provider publishes (`public`: the items of its modules).
    found = component(label, label, needs)
    return {**found, "packages": [], "exact_modules": list(modules), "public": list(public)}


def _check(result: dict[str, Any], allow_callback: bool) -> None:
    verdict = statuses(result)["REQUIRES"]
    frame = result["frame"]
    if not allow_callback:
        assert verdict == "FAIL", frame["rules"]
        locations = frame["locations"]
        assert any(
            row["source"] == RECORD
            and row["target"] == SKIP
            and any(
                (locations[key]["path"], locations[key]["line"]) == (RECORD_FILE, 4)
                for key in row["evidence"]
            )
            for row in frame["details"]["REQUIRES"]
        ), frame["details"]
    else:
        assert verdict == "PASS", (frame["explain"].get("blockers"), frame["collection_gaps"])


def test_requires_keeps_evidence_for_a_serialization_hook(
    tmp_path: Path, release_core: Path
) -> None:
    _require_registry_crates()
    cases = (
        ("construct", "", False, False, True),
        ("write", 'assert_eq!(serde_json::to_string(&value).unwrap(), "{}");', True, False, True),
        # Here the producer selects the Present impl, not the generated serializer.
        (
            "private-bound",
            "assert!(record::encode_field::<Option<u8>>(&value.field));",
            True,
            True,
            True,
        ),
        ("named-callback", "", False, False, False),
    )
    lock = Path(__file__).with_name("rust_serde_dispatch.lock").read_text(encoding="utf-8")
    for name, call, executes, selects_impl, allow_callback in cases:
        files = {
            "crates/Cargo.lock": lock,
            "crates/base/Cargo.toml": BASE
            + '[dependencies]\nserde = { version = "1", features = ["derive"] }\n',
            "crates/base/src/lib.rs": (
                "pub mod record; mod skip;\n"
                "pub fn take_hit() -> bool {\n"
                "    skip::HIT.swap(false, std::sync::atomic::Ordering::Relaxed)\n"
                "}\n"
            ),
            RECORD_FILE: RECORD_SOURCE + (PRIVATE_BOUND if selects_impl else ""),
            "crates/base/src/skip.rs": SKIP_SOURCE,
            "crates/app/Cargo.toml": APP + 'serde_json = "1"\n',
            "crates/app/src/lib.rs": "pub mod producer;",
            "crates/app/src/producer.rs": (
                "use base_crate::record;\n"
                "pub fn make() -> record::Record {\n"
                f"    let value = record::Record {{ field: None }};\n    {call}\n    value\n"
                "}\n"
            ),
            "crates/app/src/main.rs": (
                "fn main() {\n"
                "    let record = app::producer::make();\n"
                f"    assert_eq!(base_crate::take_hit(), {str(executes).lower()});\n"
                '    assert_eq!(serde_json::to_string(&record).unwrap(), "{}");\n'
                "    assert!(base_crate::take_hit());\n"
                "}\n"
            ),
        }
        parts = (
            _exact(
                "base",
                ("record", "skip"),
                "native.base_crate",
                "native.base_crate.cargo_toml",
                public=("native.base_crate:take_hit",),
            ),
            _exact(
                "record",
                ("skip",) if allow_callback else (),
                RECORD,
                public=(f"{RECORD}:encode_field",),
            ),
            _exact("skip", (), SKIP, public=(f"{SKIP}:omitted", f"{SKIP}:Present", f"{SKIP}:HIT")),
            _exact(
                "app",
                ("base", "producer", "record", "skip"),
                "native.app",
                "native.app.cargo_toml",
                "native.app.bin_app",
            ),
            _exact("producer", ("record",), PRODUCER, public=(f"{PRODUCER}:make",)),
        )
        parts[1]["types"] = [
            {
                "kind": "record",
                "name": "Record",
                "binding": f"{RECORD}:Record",
                "fields": [{"name": "field", "type": {"optional": "integer"}}],
            },
        ]
        for part in parts:
            for grant in part["requires"]:
                if grant["component"] == "record":
                    grant["uses"] = [
                        {
                            "type": "Record",
                            "members": ["field"] if part["label"] == "producer" else [],
                        }
                    ]
        root = repository(
            tmp_path / name,
            release_core,
            files,
            parts,
            (rule("REQUIRES", "complete_requires"),),
        )
        _fetch_registry_crates(root)
        _check(validate(root), allow_callback)

        witness = subprocess.run(
            [
                "cargo",
                "run",
                "--quiet",
                "--locked",
                "--offline",
                "--manifest-path",
                str(root / "crates/Cargo.toml"),
            ],
            cwd=Path(__file__).resolve().parents[1] / "src" / "engine",
            env={**os.environ, "CARGO_TARGET_DIR": str(tmp_path / "target")},
            capture_output=True,
            text=True,
            check=False,
        )
        assert witness.returncode == 0, (name, witness.stderr)


def test_derive_with_an_array_length_has_complete_written_coverage(
    tmp_path: Path, release_core: Path
) -> None:
    _require_registry_crates()
    lock = Path(__file__).with_name("rust_serde_dispatch.lock").read_text(encoding="utf-8")
    root = repository(
        tmp_path,
        release_core,
        {
            "crates/Cargo.lock": lock,
            "crates/base/Cargo.toml": BASE
            + '[dependencies]\nserde = { version = "1", features = ["derive"] }\n',
            "crates/base/src/lib.rs": (
                "use serde::Deserialize;\npub fn make() {}\n"
                "#[derive(Deserialize)]\npub struct Record { pub edges: Vec<[String; 2]> }\n"
            ),
            "crates/app/Cargo.toml": APP + 'serde_json = "1"\n',
        },
        rules=(rule("REQUIRES", "complete_requires"),),
    )
    _fetch_registry_crates(root)
    result = validate(root)
    assert statuses(result)["REQUIRES"] == "PASS", claims(result)
