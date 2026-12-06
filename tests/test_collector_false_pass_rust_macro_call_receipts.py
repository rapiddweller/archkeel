# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Compiler receipts for written method calls in a standard macro argument."""

from pathlib import Path

import pytest
from core_support import runtime_statuses
from rust_repository import component, repository, rule, validate
from rust_resolved_support import A_D, B, C, D, T, _cargo_run
from rustc_dev_support import needs_rustc_dev

pytestmark = needs_rustc_dev

CONTROLS = {
    "assertion": "assert!(make().m() == 0);",
    "qualified": 'let _ = "é"; ::std::assert!(make().m() == 0);',
    "pattern": "let _ = matches!(make().m(), 0);",
    "formatting": 'let _ = format!("{}", make().m());',
}
COUNTER_EXAMPLES = {
    "two_receivers": ("", 'let _ = format!("{} {}", make().m(), other().m());', "1 1"),
    "inactive_argument": (
        "",
        'let _ = format!("{} {}", make().m(), { #[cfg(any())] let _ = other().m(); 0 });',
        "0 1",
    ),
    "rewritten_receiver": (
        "macro_rules! assert { ($receiver:ident().$method:ident() == 0) => "
        "{{ let _ = crate::c::make().$method(); }}; }\n",
        "assert!(make().m() == 0);",
        "0 1",
    ),
    "repeated_call": (
        "macro_rules! assert { ($x:expr) => {{ let _ = $x; let _ = $x; }}; }\n",
        "assert!(make().m() == 0);",
        "0 2",
    ),
    "test_shadow": (
        "#[cfg(test)] macro_rules! assert { ($x:expr) => {{ let _ = $x; }}; }\n",
        "assert!(make().m() == 0);",
        "0 1",
    ),
    "inactive_macro": ("", "#[cfg(any())] assert!(make().m() == 0);", "0 0"),
    "nested_macro": ("", "assert!(matches!(make().m(), 0));", "0 1"),
}
RESET_HITS = "\npub fn reset_hits() { HITS.store(0, Ordering::SeqCst); }\n"


def rule_id(case: str, target: str) -> str:
    return f"NO-{case.upper().replace('_', '-')}-TO-{target.upper()}"


@pytest.fixture(scope="module")
def macro_results(
    tmp_path_factory: pytest.TempPathFactory, release_core: Path
) -> tuple[dict[str, str], dict[str, str]]:
    cases = {
        name: ("app", A_D.replace("make().m();", statement)) for name, statement in CONTROLS.items()
    }
    for name, (definition, statement, _) in COUNTER_EXAMPLES.items():
        # The scanner holds the whole crate if it sees duplicate macro definitions.
        crate = name if definition else "app"
        body = A_D.replace("make().m();", f"let other = crate::c::other;\n    {statement}")
        cases[name] = (crate, definition + body)
    crates = sorted({crate for crate, _ in cases.values()})
    sources = {}
    for crate in crates:
        modules = {"b": B + RESET_HITS, "c": C, "d": D + RESET_HITS, "t": T}
        modules.update({name: text for name, (owner, text) in cases.items() if owner == crate})
        sources.update({f"crates/{crate}/src/{name}.rs": text for name, text in modules.items()})
        sources[f"crates/{crate}/src/lib.rs"] = "".join(f"pub mod {name};\n" for name in modules)
        if crate != "app":
            sources[f"crates/{crate}/Cargo.toml"] = (
                f'[package]\nname = "{crate}"\nversion = "0.0.0"\nedition = "2021"\n'
            )
    members = ", ".join(f'"{crate}"' for crate in ["base", *crates])
    sources["crates/Cargo.toml"] = f"[workspace]\nmembers = [{members}]\n"
    dependencies = "".join(f'{crate} = {{ path = "../crates/{crate}" }}\n' for crate in crates)
    sources["oracle/Cargo.toml"] = (
        '[package]\nname = "oracle"\nversion = "0.0.0"\nedition = "2021"\n'
        f"[dependencies]\n{dependencies}[workspace]\n"
    )
    calls = "".join(
        f"    {crate}::b::reset_hits();\n    {crate}::d::reset_hits();\n"
        f"    {crate}::{name}::run();\n"
        f'    println!("{{}} {{}}", {crate}::b::hits(), {crate}::d::hits());\n'
        for name, (crate, _) in cases.items()
    )
    directory = tmp_path_factory.mktemp("macro-receipts")
    root = repository(
        directory / "repo",
        release_core,
        {**sources, "oracle/src/main.rs": "fn main() {\n" + calls + "}\n"},
        components=(
            component("base", "base_crate"),
            component("app", "app", ("base",)),
            *(component(crate, crate) for crate in crates if crate != "app"),
        ),
        rules=tuple(
            rule(
                rule_id(name, target),
                "forbidden_dependency",
                source=f"native.{crate}.{name}",
                target=f"native.{crate}.{target}",
                include_type_checking=True,
            )
            for name, (crate, _) in cases.items()
            for target in (("b", "d") if name in CONTROLS else ("b",))
        ),
        type_reach=True,
    )
    with pytest.MonkeyPatch.context() as patch:
        patch.setenv("ARCHKEEL_FACTS_CACHE", str(directory / "cache"))
        found = runtime_statuses(validate(root))
    hits = dict(zip(cases, _cargo_run(root).splitlines(), strict=True))
    return found, hits


@pytest.mark.parametrize("case", CONTROLS)
def test_a_standard_macro_links_its_written_inner_call(
    macro_results: tuple[dict[str, str], dict[str, str]], case: str
) -> None:
    found, hits = macro_results
    assert hits[case] == "0 1"
    assert found[rule_id(case, "b")] == "PASS", found
    assert found[rule_id(case, "d")] == "FAIL", found


@pytest.mark.parametrize("case", COUNTER_EXAMPLES)
def test_macro_arguments_do_not_add_a_door_to_an_unselected_receiver(
    macro_results: tuple[dict[str, str], dict[str, str]], case: str
) -> None:
    found, hits = macro_results
    assert hits[case] == COUNTER_EXAMPLES[case][2]
    # AD-2260: holding a B value does not create a door to B's method.
    expected = "FAIL" if case == "two_receivers" else "PASS"
    assert found[rule_id(case, "b")] == expected, found
