# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Compiler-bound Rust door consumers (AD-2260)."""

import json
import subprocess
from pathlib import Path

import pytest
from rust_repository import component, repository, rule, validate
from rustc_dev_support import needs_rustc_dev, use_worker_facts_cache

pytestmark = needs_rustc_dev


@pytest.mark.parametrize(
    ("source", "separate_bridge", "expected", "known_limit"),
    [
        pytest.param(
            "mod prelude { pub use base_crate::Choice; }\n"
            "use base_crate::*;\nuse prelude::*;\n"
            "pub fn run() { let _ = Choice::First; }",
            False,
            "PASS",
            None,
            id="two-globs-select-a-granted-member",
        ),
        pytest.param(
            "mod bridge { pub use base_crate::Choice; }\nuse bridge::*;\n"
            "pub fn run() { let _ = Choice::Second; }",
            False,
            "FAIL",
            "The local bridge glob loses the member restriction of the base grant.",
            id="bridge-glob-selects-an-ungranted-member",
        ),
        pytest.param(
            "use base_crate::Choice;\nmod child { use super::*;\n"
            "pub fn run() { let _ = Choice::Second; } }",
            False,
            "FAIL",
            "The parent glob loses the member restriction of the base grant.",
            id="parent-glob-selects-an-ungranted-member",
        ),
        pytest.param(
            "mod bridge;\nuse crate::bridge::*;\npub fn run() { let _ = self::Choice::First; }",
            True,
            "PASS",
            None,
            id="separate-bridge-grants-the-selected-member",
        ),
    ],
)
def test_local_module_globs_keep_compiler_facts(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    source: str,
    separate_bridge: bool,
    expected: str,
    known_limit: str | None,
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    base = component("base", "base_crate")
    base["public"] = ["native.base_crate:Choice"]
    enumeration = {"kind": "enumeration", "name": "Choice", "values": ["First", "Second"]}
    base["types"] = [{**enumeration, "binding": "native.base_crate:Choice"}]
    consumer = "bridge" if separate_bridge else "base"
    app = component("app", "app", (consumer,))
    app["requires"][0]["uses"] = [{"type": "Choice", "members": ["First"]}]
    components = (base, app)
    files = {
        "crates/base/src/lib.rs": "mod inner;\npub use inner::Choice;\n",
        "crates/base/src/inner.rs": "pub enum Choice { First, Second }\n",
        "crates/app/src/lib.rs": source + "\n",
    }
    if separate_bridge:
        bridge = component("bridge", "app.bridge", ("base",))
        bridge["public"] = ["native.app.bridge:Choice"]
        bridge["types"] = [{**enumeration, "binding": "native.app.bridge:Choice"}]
        components += (bridge,)
        files["crates/app/src/bridge.rs"] = "pub use base_crate::Choice;\n"
    root = repository(
        tmp_path, release_core, files, components, rules=(rule("REQUIRES", "complete_requires"),)
    )
    frame = validate(root)["frame"]
    assert not frame["collection_gaps"], frame["collection_gaps"]
    verdict = frame["rules"]["REQUIRES"][1]
    if known_limit and verdict == "PASS":
        pytest.xfail(known_limit)
    assert verdict == expected, frame.get("verification")
    assert known_limit is None, "Remove the resolved known limit from this test and the docs."


@pytest.mark.parametrize(
    ("source", "expected", "denied", "allow_build", "grant"),
    [
        ("pub fn run() { let _ = base_crate::Choice::First; }", "PASS", None, True, "list"),
        ("pub fn run() { let _ = base_crate::Choice::Second; }", "FAIL", "Second", True, "list"),
        (
            "pub fn run() { use base_crate::Choice; let _ = Choice::First; }",
            "PASS",
            None,
            True,
            "list",
        ),
        (
            "pub fn run() { use base_crate::Choice; let _ = Choice::Second; }",
            "FAIL",
            "Second",
            True,
            "list",
        ),
        (
            "use base_crate::Choice as Alias;\npub fn run() { let _ = Alias::Second; }",
            "FAIL",
            "Second",
            True,
            "list",
        ),
        (
            "type Alias = base_crate::Choice;\npub fn run() { let _ = Alias::Second; }",
            "FAIL",
            "Second",
            True,
            "list",
        ),
        (
            "use base_crate::Choice::*;\npub fn run() { let _ = Second; }",
            "FAIL",
            "Second",
            True,
            "list",
        ),
        (
            "use base_crate::Choice::*;\npub fn run() { let _ = First; }",
            "PASS",
            None,
            True,
            "list",
        ),
        (
            "use base_crate::Choice;\npub fn run(v: Choice) -> bool {\n"
            "    matches!(v, Choice::Second)\n}",
            "FAIL",
            "Second",
            True,
            "list",
        ),
        ("pub fn run() { let _ = base_crate::Choice::First; }", "UNKNOWN", None, False, "list"),
        ("pub fn run() { let _ = base_crate::Choice::Second; }", "PASS", None, True, "port"),
        ("pub fn run() { let _ = base_crate::Choice::Second; }", "PASS", None, True, "transport"),
        ("use base_crate::*;\npub fn run() { let _ = Choice::First; }", "PASS", None, True, "list"),
        (
            "use base_crate::*;\npub fn run() { let _ = Choice::Second; }",
            "PASS",
            None,
            True,
            "port",
        ),
        (
            "use base_crate::*;\npub fn run() { let _ = Choice::First; }",
            "PASS",
            None,
            True,
            "inherited",
        ),
        (
            "use base_crate::*;\npub fn run() { let _ = Choice::Second; }",
            "FAIL",
            "Second",
            True,
            "inherited",
        ),
        (
            "use base_crate::prelude::*;\npub fn run() { let _ = Choice::First; }",
            "PASS",
            None,
            True,
            "prelude",
        ),
        (
            "use base_crate::prelude::*;\npub fn run() { let _ = Choice::Second; }",
            "FAIL",
            "Second",
            True,
            "prelude",
        ),
        (
            "use base_crate::Choice::*;\npub fn run() { let _ = Second; }",
            "FAIL",
            None,
            True,
            "none",
        ),
        ("pub fn run() { let _ = <base_crate::Choice>::Second; }", "FAIL", None, True, "none"),
        (
            "use base_crate::Choice;\npub fn run() { let _ = self::Choice::Second; }",
            "FAIL",
            "Second",
            True,
            "list",
        ),
        (
            "mod bridge { pub use base_crate::Choice as X; }\n"
            "pub fn run() { let _ = bridge::X::Second; }",
            "FAIL",
            "Second",
            True,
            "list",
        ),
    ],
    ids=[
        "listed",
        "unlisted",
        "block-listed",
        "block-unlisted",
        "import-alias",
        "type-alias",
        "glob-unlisted",
        "glob-listed",
        "pattern",
        "no-facts",
        "no-list",
        "transport",
        "module-glob-listed",
        "module-glob-type-only",
        "module-glob-inherited",
        "module-glob-inherited-denied",
        "prelude-glob-listed",
        "prelude-glob-unlisted",
        "no-grant-enum-glob",
        "no-grant-qualified-variant",
        "self-qualified-import",
        "consumer-reexport",
    ],
)
def test_enum_variant_grants(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    source: str,
    expected: str,
    denied: str | None,
    allow_build: bool,
    grant: str,
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    base = component("base", "base_crate")
    binding = (
        "native.base_crate.prelude:Choice" if grant == "prelude" else "native.base_crate:Choice"
    )
    base["public"] = [binding]
    base["types"] = [
        {
            "kind": "enumeration",
            "name": "Choice",
            "binding": binding,
            "values": ["First", "Second"],
        }
    ]
    app = component("app", "app", ("base",))
    members = [{"type": "Choice", "members": ["First"]}]
    if grant in {"list", "prelude"}:
        app["requires"][0]["uses"] = members
    if grant == "none":
        app["requires"][0]["through"] = []
    if grant == "transport":
        app["requires"][0]["types"] = ["Choice"]
        app["requires"][0]["through"] = []
    root = repository(
        tmp_path,
        release_core,
        {
            "crates/base/src/lib.rs": (
                "mod inner;\npub use inner::Choice;\n"
                + ("pub mod prelude;\n" if grant == "prelude" else "")
                + "macro_rules! example { ($member:ident) => {\n"
                "    impl Choice { pub fn sample() -> Self { Self::$member } }\n"
                "} }\n"
                "example!(Second);\n"
                "mod sibling {\n"
                "    pub fn use_value() { use crate::Choice as Local; let _ = Local::Second; }\n"
                "}\n"
            ),
            "crates/base/src/inner.rs": "pub enum Choice { First, Second }\n",
            **(
                {"crates/base/src/prelude.rs": "pub use crate::inner::Choice;\n"}
                if grant == "prelude"
                else {}
            ),
            "crates/app/src/lib.rs": source + "\n",
        },
        components=(base, app),
        rules=(rule("REQUIRES", "complete_requires"),),
    )
    if grant == "inherited":
        base_node = root / "crates/base/.archkeel.json"
        app_node = root / "crates/app/.archkeel.json"
        provider = json.loads(base_node.read_text())
        consumer = json.loads(app_node.read_text())
        provider["provides"][0]["operations"] = []
        provider["provides"][0]["uses"] = members
        consumer["requires"][0]["through"] = [provider["provides"][0]["id"]]
        base_node.write_text(json.dumps(provider))
        app_node.write_text(json.dumps(consumer))
    frame = validate(root, allow_build=allow_build)["frame"]
    assert frame["rules"]["REQUIRES"][1] == expected, frame.get("rule_holds")
    if grant == "none":
        [finding] = frame["details"]["REQUIRES"]
        assert finding["target"] == "native.base_crate"
    if denied:
        rows = frame["details"]["REQUIRES"]
        assert any(
            row["target"].endswith(f":uses:Choice.{denied}")
            and any(
                frame["locations"][site]["path"] == "crates/app/src/lib.rs"
                for site in row["evidence"]
            )
            for row in rows
        ), rows


@pytest.mark.parametrize(
    ("body", "a_needs", "c_needs", "denied", "line"),
    [
        ("drop(crate::c::make());", ("c",), (), ("c", "b"), 1),
        ("let value = crate::c::make(); value.method();", ("c",), ("b",), ("a", "b"), 1),
        ("crate::c::opaque().run();", ("c",), ("b",), ("a", "b"), 2),
        ("crate::c::generic(crate::c::make());", ("c",), (), ("c", "b"), 2),
    ],
)
@pytest.mark.parametrize("grant", [False, True])
def test_written_doors_use_the_compiler_owner(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    body: str,
    a_needs: tuple[str, ...],
    c_needs: tuple[str, ...],
    denied: tuple[str, str],
    line: int,
    grant: bool,
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)

    def part(name: str, needs: tuple[str, ...], items: tuple[str, ...]) -> dict:
        module = f"native.app.{name}"
        return {
            **component(name, "app", needs),
            "packages": [],
            "exact_modules": [module],
            "public": [f"{module}:{item}" for item in items],
        }

    a_source = f"pub fn run() {{ {body} }}\n"
    if "opaque" in body:
        a_source = "use crate::b::Run;\n" + a_source
    c_source = "pub fn make() -> crate::b::T { crate::b::T }\n"
    c_items = ("make",)
    if "opaque" in body:
        c_source += "pub fn opaque() -> impl crate::b::Run { make() }\n"
        c_items += ("opaque",)
    if "generic" in body:
        c_source += "pub fn generic<X: crate::b::Run>(x: X) { x.run(); }\n"
        c_items += ("generic",)
    root = repository(
        tmp_path / "repo",
        release_core,
        {
            "crates/app/src/lib.rs": "pub mod a;\npub mod b;\npub mod c;\n",
            "crates/app/src/a.rs": a_source,
            "crates/app/src/b.rs": (
                "pub struct T;\npub trait Run { fn run(&self); }\n"
                "impl Run for T { fn run(&self) {} }\nimpl T { pub fn method(&self) {} }\n"
            ),
            "crates/app/src/c.rs": c_source,
        },
        components=(
            component("base", "base_crate"),
            {
                **component("root", "app", ("a", "b", "c")),
                "packages": [],
                "exact_modules": ["native.app", "native.app.cargo_toml"],
            },
            part("a", ("b", "c") if grant else a_needs, ("run",)),
            part("b", (), ("T", "Run")),
            part("c", ("b",) if grant else c_needs, c_items),
        ),
        rules=(rule("REQUIRES", "complete_requires"), rule("INTERFACE", "interface_boundary")),
    )
    subprocess.run(
        [
            "cargo",
            "check",
            "--offline",
            "--locked",
            "--manifest-path",
            str(root / "crates/Cargo.toml"),
        ],
        check=True,
        capture_output=True,
    )
    frame = validate(root)["frame"]
    if "opaque" in body or "generic" in body:
        # AD-2403: an open `T` or `impl Trait` binds to the trait item; `b` publishes both items.
        assert frame["rules"]["INTERFACE"][1] == "PASS", frame["explained"]
        assert frame["rules"]["REQUIRES"][1] == ("PASS" if grant else "FAIL"), frame["explained"]
        return
    assert frame["rules"]["INTERFACE"][1] == "PASS", frame["explained"]
    if grant:
        assert frame["rules"]["REQUIRES"][1] == "PASS", frame["explained"]
        return
    assert frame["rules"]["REQUIRES"][1] == "FAIL", frame["explained"]
    source, target = (f"native.app.{name}" for name in denied)
    rows = [
        r for r in frame["details"]["REQUIRES"] if (r["source"], r["target"]) == (source, target)
    ]
    assert any(frame["locations"][e]["line"] == line for r in rows for e in r["evidence"])
    if "method" not in body and "opaque" not in body:
        assert not any(
            r["source"] == "native.app.a" and r["target"] == "native.app.b"
            for r in frame["details"]["REQUIRES"]
        )
