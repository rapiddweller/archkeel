# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check the linked producer list against FACTS and locate remaining language branches."""

import re
from pathlib import Path

ENGINE = Path(__file__).resolve().parents[1] / "src/engine"
RUNNER = ENGINE / "collection/runner/src"
PRODUCERS = RUNNER / "producers"


def _profiles() -> set[str]:
    source = (ENGINE / "facts/src/envelope_vocab.rs").read_text(encoding="utf-8")
    variants = source.split("pub enum Profile {", 1)[1].split("}", 1)[0]
    profiles = set(re.findall(r"^\s*([A-Z]\w*)\s*,", variants, re.M))
    assert profiles
    return profiles


def test_each_profile_has_one_registered_producer() -> None:
    source = (PRODUCERS / "mod.rs").read_text(encoding="utf-8")
    registry = source.split("languages! {", 1)[1].split("}", 1)[0]
    entries = re.findall(r"(\w+)\s*:\s*(\w+)\s*,", registry)
    assert sorted(entries) == sorted((name.lower(), name) for name in _profiles())
    modules = [path.stem for path in PRODUCERS.glob("*.rs") if path.name != "mod.rs"]
    assert sorted(modules) == sorted(module for module, _ in entries)


def test_runner_language_sites_outside_producers() -> None:
    # Remove each exception with its last use. See docs/adding-a-language.md.
    allowed = {
        "config.rs": {"Profile::Python", "Profile::TypeScript"},
        "config_resolve.rs": {"Profile::TypeScript"},
        "config_scope.rs": {"Profile::TypeScript"},
        "syntax.rs": {"Profile::Java", "Profile::Kotlin"},
    }
    site = re.compile(r"\b(Profile|Language)\s*::\s*(" + "|".join(sorted(_profiles())) + r")\b")
    found = {}
    for path in RUNNER.rglob("*.rs"):
        if PRODUCERS in path.parents:
            continue
        source = re.sub(r"//[^\n]*", "", path.read_text(encoding="utf-8"))
        if matches := site.findall(source):
            found[path.relative_to(RUNNER).as_posix()] = {
                f"{kind}::{name}" for kind, name in matches
            }
    assert found == allowed
