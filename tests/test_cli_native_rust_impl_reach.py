# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-1910: the file of a trait impl does not decide who can run it."""

import subprocess
from pathlib import Path

import pytest
from rust_repository import assert_open_pair, repository, rule, validate
from rustc_dev_support import needs_rustc_dev

pytestmark = needs_rustc_dev

APP = "crates/app/src/"
CYCLES = rule("CYCLES", "no_component_cycles", level="module")
REQUIRES = rule("REQUIRES", "complete_requires")
FORBIDDEN_IMPL = rule(
    "FORBIDDEN-IMPL",
    "forbidden_dependency",
    source="native.app.caller",
    target="native.base_crate.implementation",
    include_type_checking=True,
)


def test_moving_a_private_visitor_impl_does_not_create_a_path_from_an_unrelated_caller(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("ARCHKEEL_FACTS_CACHE", str(tmp_path / "cache"))
    owner = 'struct Walk;\npub(super) fn show() -> String { format!("{}", Walk) }\n'
    implementation = """\
impl std::fmt::Display for Walk {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(out, "{}", crate::target::measure())
    }
}
"""
    files = {
        f"{APP}lib.rs": (
            "pub mod caller;\nmod owner;\nmod target;\npub fn show() -> String { owner::show() }\n"
        ),
        f"{APP}caller.rs": 'pub fn bytes() -> String { String::from("caller") }\n',
        f"{APP}target.rs": """\
trait Mark { fn mark(&self) -> usize; }
impl Mark for String {
    fn mark(&self) -> usize { crate::caller::bytes().len() }
}
pub(super) fn measure() -> usize { String::new().mark() }
""",
        f"{APP}owner.rs": owner + implementation,
    }
    inline = repository(tmp_path / "inline", release_core, files, rules=(CYCLES,), type_reach=True)
    moved_files = {
        **files,
        f"{APP}owner.rs": "mod display;\n" + owner,
        f"{APP}owner/display.rs": "use super::Walk;\n" + implementation,
    }
    moved = repository(
        tmp_path / "moved", release_core, moved_files, rules=(CYCLES,), type_reach=True
    )
    for root in (inline, moved):
        frame = validate(root)["frame"]
        assert frame["rules"]["CYCLES"][1] == "PASS", frame["collection_gaps"]
        assert all(
            gap["subjects"] != ["native.app.caller"]
            for gap in frame["collection_gaps"]
            if "native.app.owner.display" in gap["reason"] or "native.app.target" in gap["reason"]
        )
    assert validate(moved, allow_build=False)["frame"]["rules"]["CYCLES"][1] == "UNKNOWN"

    real_caller = repository(
        tmp_path / "real-caller",
        release_core,
        {
            **moved_files,
            f"{APP}owner.rs": moved_files[f"{APP}owner.rs"].replace(
                "struct Walk", "pub(super) struct Walk"
            ),
            f"{APP}caller.rs": files[f"{APP}caller.rs"]
            + 'pub fn render() -> String { format!("{}", crate::owner::Walk) }\n',
        },
        rules=(CYCLES,),
        type_reach=True,
    )
    frame = validate(real_caller)["frame"]
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "UNKNOWN", frame["collection_gaps"]
    assert_open_pair(frame, "CYCLES", "native.app.caller", "native.app.owner.display")


DISPLAY = """\
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str("reached")
    }
"""


@pytest.mark.parametrize(
    ("definition", "implementation", "call"),
    [
        pytest.param(
            "struct Value;",
            "impl std::fmt::Display for super::Value {\n" + DISPLAY + "}",
            'format!("{}", Value)',
            id="type-definition",
        ),
        pytest.param(
            "trait Label { fn label(&self) -> String; }",
            'impl super::Label for String { fn label(&self) -> String { "reached".into() } }',
            "Label::label(&String::new())",
            id="trait-definition",
        ),
    ],
)
def test_the_definition_module_can_call_its_moved_impl(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    definition: str,
    implementation: str,
    call: str,
) -> None:
    monkeypatch.setenv("ARCHKEEL_FACTS_CACHE", str(tmp_path / "cache"))
    source, target = "native.app.owner", "native.app.owner.implementation"
    forbidden = rule(
        "FORBIDDEN-IMPL",
        "forbidden_dependency",
        source=source,
        target=target,
        include_type_checking=True,
    )
    files = {
        f"{APP}lib.rs": "pub mod owner;\n",
        f"{APP}owner.rs": (
            f"mod implementation;\n{definition}\n"
            f"pub fn check() -> String {{ {call} }}\n"
            '#[test]\nfn runs_the_impl() { assert_eq!(check(), "reached"); }\n'
        ),
        f"{APP}owner/implementation.rs": implementation,
    }
    root = repository(
        tmp_path / "implicit", release_core, files, rules=(forbidden,), type_reach=True
    )
    subprocess.run(
        ["cargo", "test", "--quiet", "--locked", "-p", "app", "runs_the_impl"],
        cwd=root / "crates",
        check=True,
    )
    frame = validate(root)["frame"]
    assert any(
        (pair["source"], pair["target"], pair["cause"]) == (source, target, "Reached")
        for gap in frame["collection_gaps"]
        if (pair := gap.get("rust_dispatch")) is not None
    ), frame["collection_gaps"]
    assert frame["rules"].get("WINDOWS-ACCEPTED") == ["windows_accepted", "UNKNOWN"], frame["rules"]

    files[f"{APP}owner.rs"] += "pub fn named() { implementation::marker(); }\n"
    files[f"{APP}owner/implementation.rs"] += "\npub(super) fn marker() {}\n"
    written = repository(
        tmp_path / "written", release_core, files, rules=(forbidden,), type_reach=True
    )
    assert validate(written)["frame"]["rules"]["FORBIDDEN-IMPL"][1] == "FAIL"


@pytest.mark.parametrize(
    ("api", "implementation", "call", "feature"),
    [
        pytest.param(
            "pub struct Value;",
            "impl std::fmt::Display for super::Value {\n" + DISPLAY + "}",
            'format!("{}", base_crate::Value)',
            False,
            id="public-type-across-crates",
        ),
        pytest.param(
            "pub struct Value;",
            "impl std::fmt::Display for super::Value {\n" + DISPLAY + "}",
            'format!("{}", base_crate::Value)',
            True,
            id="feature-gated-impl",
        ),
        pytest.param(
            "pub trait Label { fn label(&self) -> &'static str; }",
            'impl super::Label for String { fn label(&self) -> &\'static str { "reached" } }',
            "base_crate::Label::label(&String::new())",
            False,
            id="local-trait-for-foreign-type",
        ),
        pytest.param(
            "pub struct Value;\npub type Alias = Value;",
            "impl std::fmt::Display for super::Alias {\n" + DISPLAY + "}",
            'format!("{}", base_crate::Value)',
            False,
            id="self-type-alias",
        ),
        pytest.param(
            "pub struct Value<T>(pub T);",
            "impl<T> std::fmt::Display for super::Value<T> {\n" + DISPLAY + "}",
            'format!("{}", base_crate::Value(1_u8))',
            False,
            id="generic-self-type",
        ),
        pytest.param(
            "pub trait Label { fn label(&self) -> &'static str; }\npub trait Bound {}",
            "impl<T: super::Bound> super::Label for T { "
            'fn label(&self) -> &\'static str { "reached" } }',
            "{ struct Value;\nimpl base_crate::Bound for Value {}\n"
            "base_crate::Label::label(&Value) }",
            False,
            id="blanket-impl",
        ),
    ],
)
def test_a_real_call_can_still_reach_an_impl_in_a_child_file(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    api: str,
    implementation: str,
    call: str,
    feature: bool,
) -> None:
    monkeypatch.setenv("ARCHKEEL_FACTS_CACHE", str(tmp_path / "cache"))
    gate = '#[cfg(feature = "extra")]\n' if feature else ""
    dependency = 'base-crate = { path = "../base" }'
    files = {
        f"{APP}lib.rs": "pub mod caller;\n",
        f"{APP}caller.rs": (
            gate
            + f'pub fn check() {{ assert_eq!({call}, "reached"); }}\n'
            + gate
            + "#[test]\nfn runs_the_impl() { check(); }\n"
        ),
        "crates/base/src/lib.rs": gate + "mod implementation;\n" + api,
        "crates/base/src/implementation.rs": implementation,
    }
    if feature:
        files["crates/app/Cargo.toml"] = (
            '[package]\nname = "app"\nversion = "0.0.0"\nedition = "2021"\n[dependencies]\n'
            + dependency
            + '\n[features]\nextra = ["base-crate/extra"]\n'
        )
        files["crates/base/Cargo.toml"] = (
            '[package]\nname = "base-crate"\nversion = "0.0.0"\nedition = "2021"\n'
            "[features]\nextra = []\n"
        )
    root = repository(
        tmp_path / "repo", release_core, files, rules=(REQUIRES, FORBIDDEN_IMPL), type_reach=True
    )
    subprocess.run(
        ["cargo", "test", "--quiet", "--locked", "--all-features", "-p", "app", "runs_the_impl"],
        cwd=root / "crates",
        check=True,
    )
    frame = validate(root)["frame"]
    collection_gaps = frame["collection_gaps"]
    if frame["rules"]["FORBIDDEN-IMPL"][1] == "UNKNOWN":
        reading = "FORBIDDEN-IMPL"
    else:
        assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "UNKNOWN", collection_gaps
        reading = "REQUIRES"
    assert_open_pair(frame, reading, "native.app.caller", "native.base_crate.implementation")
    assert any(
        pair["source"] == "native.app.caller"
        and pair["target"] == "native.base_crate.implementation"
        for gap in collection_gaps
        if (pair := gap.get("rust_dispatch")) is not None
    ), collection_gaps
