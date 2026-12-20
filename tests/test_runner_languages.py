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
    source = _runner_source(PRODUCERS / "mod.rs")
    profiles = _profiles()
    modules = re.findall(r"^\s*(?:pub\(crate\)\s+)?mod\s+(\w+)\s*;", source, re.M)
    for profile in sorted(profiles):
        module = profile.lower()
        assert modules.count(module) == 1, profile
        assert (PRODUCERS / f"{module}.rs").is_file() or (PRODUCERS / module / "mod.rs").is_file()
    arms = set(re.findall(r"\bProfile\s*::\s*(\w+)\s*=>", source))
    assert profiles == arms


def test_registration_uses_plain_rust_dispatch() -> None:
    source = _runner_source(PRODUCERS / "mod.rs")
    assert not re.search(
        r"\bmacro_rules!\s*(?:languages|dispatch)\b|\b(?:languages|dispatch)\s*!", source
    )


def _runner_source(path: Path) -> str:
    return re.sub(r"//[^\n]*", "", path.read_text(encoding="utf-8"))


def test_runner_language_sites_outside_producers() -> None:
    site = re.compile(r"\b(Profile|Language)\s*::\s*(" + "|".join(sorted(_profiles())) + r")\b")
    found = {}
    for path in RUNNER.rglob("*.rs"):
        if PRODUCERS in path.parents:
            continue
        source = _runner_source(path)
        if matches := site.findall(source):
            found[path.relative_to(RUNNER).as_posix()] = {
                f"{kind}::{name}" for kind, name in matches
            }
    assert not found, found
