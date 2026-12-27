# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""#880: a Rust source that hides an edge must never give a PASS. The probes of the reviews of #916.

Consumer: the default `archkeel validate`, which the Rust core decides (AD-432). Each probe is a
small workspace whose source hid an edge in a review. The core runs its own Rust collector on it.
The expected verdict is FAIL (an edge) or UNKNOWN, never PASS.
"""

from __future__ import annotations

from pathlib import Path

import pytest
from rust_repository import APP, CRATE_RULES, component, repository, rule, statuses, validate

# The false-PASS cases of the reviews of #916 (the Rust collector). The app crate does not require
# the crate `base_crate`, so a path that names it must be a FAIL (an edge) or UNKNOWN, never a PASS.
# The sources are the ones that hid an edge in a review: each family has its own list.
SHADOWED = {
    "module": "pub mod base_crate {}\nmod tests { fn t() { base_crate::make(); } }\n",
    "type": "pub struct base_crate;\nmod m { fn t() { base_crate::make(); } }\n",
    "import of a function": "use crate::util::base_crate;\nfn t() { base_crate::make(); }\n",
    "function": "fn base_crate() {}\npub fn run() { base_crate::make(); }\n",
}
MACRO_BODY = {
    "macro argument": "pub fn run() { other::call!(base_crate); }\n",
    "path in a macro": 'pub fn run() { println!("{}", base_crate::make()); }\n',
    "macro_rules": (
        "macro_rules! m { ($c:ident) => { $c::make() }; }\npub fn run() { m!(base_crate); }\n"
    ),
    "raw identifier": "pub fn run() { r#base_crate::make(); }\n",
}
ATTRIBUTE = {
    "string with a path": '#[serde(getter = "base_crate::get")]\npub struct S;\n',
    "string with a name": '#[serde(with = "base_crate")]\npub struct S;\n',
    "attribute argument": "#[other::attr(base_crate)]\npub struct S;\n",
    "doc expression": "#![doc = base_crate::readme!()]\n",
}
RUST_PROBES = {**SHADOWED, **MACRO_BODY, **ATTRIBUTE}


@pytest.mark.parametrize("source", RUST_PROBES.values(), ids=RUST_PROBES.keys())
def test_a_rust_source_that_hides_a_crate_edge_gives_no_pass(
    tmp_path: Path, core_binary: Path, capsys: pytest.CaptureFixture[str], source: str
) -> None:
    parts = (component("base", "base_crate"), component("app", "app"))
    files = {"crates/app/src/lib.rs": source}
    result = validate(repository(tmp_path, core_binary, files, components=parts), capsys)

    assert statuses(result).get("REQUIRES") != "PASS"
    assert result["status"] in {"FAIL", "UNKNOWN"}


# AD-2406 (accepted 2026-12-02): test-only code (`cfg(test)`) is outside the checked scope. The
# probe `module` above has no `cfg(test)`, so its edge is production code and must not pass. The
# same edge in test-only code is outside the scope: the rule `REQUIRES` reads PASS, and the frame
# states the scope. The only reference to the shadowed name is outside that scope.
TEST_ONLY = "pub mod base_crate {}\n#[cfg(test)]\nmod tests { fn t() { base_crate::make(); } }\n"


def test_a_crate_edge_in_test_only_code_is_outside_the_checked_scope(
    tmp_path: Path, core_binary: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    parts = (component("base", "base_crate"), component("app", "app"))
    files = {"crates/app/src/lib.rs": TEST_ONLY}
    result = validate(repository(tmp_path, core_binary, files, components=parts), capsys)

    assert statuses(result)["REQUIRES"] == "PASS"
    assert (
        "test-only code (`cfg(test)`) is not part of the checked scope"
        in result["frame"]["premise"]
    )
    assert result["status"] == "PASS"


# 5b-2c: the module `a` of the app crate must not use the module `b`. Each source below uses `b`
# (a path, a name that hides it, a glob, a macro or a re-export), so the verdict is FAIL, or UNKNOWN
# when the scan cannot say. It is never PASS.
MODULE_LIB = "mod a;\nmod b;\nmod c;\n"
MODULE_FILES = {"crates/app/src/b.rs": "pub fn make() {}\n", "crates/app/src/c.rs": ""}
MODULE_PROBES = {
    "a path in a body": {"a.rs": "pub fn run() { crate::b::make(); }\n"},
    "a use group": {"a.rs": "use crate::{b::make};\npub fn run() { make(); }\n"},
    "a local name": {"a.rs": "use crate::b as local;\npub fn run() { local::make(); }\n"},
    "a glob import": {"a.rs": "use crate::b::*;\npub fn run() { make(); }\n"},
    "a glob of the parent": {"a.rs": "use super::*;\npub fn run() { b::make(); }\n"},
    "a self import": {"a.rs": "use crate::b::{self};\npub fn run() { b::make(); }\n"},
    "super in an inline module": {
        "a.rs": "mod inner { pub fn run() { super::super::b::make(); } }\n"
    },
    "extern crate self": {"a.rs": "extern crate self as me;\npub fn run() { me::b::make(); }\n"},
    "a macro body": {
        "a.rs": "macro_rules! m { () => { crate::b::make() }; }\npub fn run() { m!(); }\n"
    },
    "a macro body of the parent": {
        "lib.rs": "macro_rules! m { () => { crate::b::make() }; }\n" + MODULE_LIB,
        "a.rs": "pub fn run() { m!(); }\n",
    },
    "a relative path in a macro": {
        "a.rs": "macro_rules! m { () => { super::b::make() }; }\npub fn run() { m!(); }\n"
    },
    "a path module": {
        "lib.rs": '#[path = "x.rs"]\nmod a;\nmod b;\nmod c;\n',
        "x.rs": "use crate::b::make;\n",
    },
    "a name declared twice": {"a.rs": "mod b {}\nuse crate::b;\npub fn run() { b::make(); }\n"},
    # A re-exporting module is the dependency (AD-335): the forbidden target of these two is `c`.
    "a re-exporting module is the dependency": {
        "a.rs": "pub use crate::c::make;\n",
        "c.rs": "pub use crate::b::make;\n",
    },
    "a glob of a re-exporting module is the dependency": {
        "a.rs": "use crate::c::*;\npub fn run() { make(); }\n",
        "c.rs": "pub use crate::b::*;\n",
    },
    "edition 2015 use path": {
        "crates/app/Cargo.toml": APP.replace('edition = "2021"\n', ""),
        "a.rs": "use b::make;\n",
    },
    "edition 2015 colon path": {
        "crates/app/Cargo.toml": APP.replace('edition = "2021"\n', ""),
        "a.rs": "pub fn run() { ::b::make(); }\n",
    },
}
RE_EXPORTED = {
    "a re-exporting module is the dependency",
    "a glob of a re-exporting module is the dependency",
}


@pytest.mark.parametrize(("name", "probe"), MODULE_PROBES.items(), ids=MODULE_PROBES.keys())
def test_a_rust_source_that_hides_a_module_edge_gives_no_pass(
    tmp_path: Path,
    core_binary: Path,
    capsys: pytest.CaptureFixture[str],
    name: str,
    probe: dict[str, str],
) -> None:
    files = {"crates/app/src/lib.rs": MODULE_LIB, **MODULE_FILES}
    files.update(
        {
            (file if file.startswith("crates/") else f"crates/app/src/{file}"): text
            for file, text in probe.items()
        }
    )
    # The module `a` uses `c`, which re-exports `b`: the forbidden edge is the one to `c`.
    target = "native.app.c" if name in RE_EXPORTED else "native.app.b"
    forbidden = rule(
        "NO-A-TO-B",
        "forbidden_dependency",
        source="native.app.a",
        target=target,
        include_type_checking=True,
    )
    rules = (*CRATE_RULES, forbidden)
    result = validate(repository(tmp_path, core_binary, files, rules=rules), capsys)

    # An UNKNOWN rule has no status: it is never PASS.
    assert statuses(result).get("NO-A-TO-B") != "PASS"
    assert result["status"] in {"FAIL", "UNKNOWN"}


# #954: a macro defined in `macros` names `b` in its body, and the module `a` calls it. The path
# is a use of `b` by `a`, so a rule that forbids the edge is FAIL. A call that the scan cannot
# place (inside another macro, or by a module path) must give UNKNOWN, never PASS.
EXPANDS = "macro_rules! m { () => { $crate::b::make() }; }\n"
EXPANSION_LIB = "#[macro_use] mod macros;\nmod a;\nmod b;\nmod c;\n"
UNPLACED = {
    "a call inside another macro": "pub fn run() { other::wrap! { m!(); } }\n",
    "a call by a module path": "pub fn run() { macros::m!(); }\n",
}
# The body names `b` by a path from the crate name: the root needs `extern crate self as app`.
ABSOLUTE_BODY = "macro_rules! m { () => { ::app::b::make() }; }\n"


def _expansion(
    tmp_path: Path,
    binary: Path,
    capsys: pytest.CaptureFixture[str],
    files: dict[str, str],
    *rules,
    allow_build: bool = True,
) -> dict[str, object]:
    sources = {"crates/app/src/lib.rs": EXPANSION_LIB, "crates/app/src/macros.rs": EXPANDS}
    sources.update({f"crates/app/src/{name}": text for name, text in files.items()})
    sources.setdefault("crates/app/src/b.rs", "pub fn make() {}\n")
    sources.setdefault("crates/app/src/c.rs", "")
    root = repository(tmp_path, binary, sources, rules=(*CRATE_RULES, *rules))
    return validate(root, capsys, allow_build=allow_build)


def test_a_module_that_calls_a_macro_uses_the_module_that_its_body_names(
    tmp_path: Path, core_binary: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    forbidden = rule(
        "NO-A-TO-B",
        "forbidden_dependency",
        source="native.app.a",
        target="native.app.b",
        include_type_checking=True,
    )
    result = _expansion(
        tmp_path, core_binary, capsys, {"a.rs": "pub fn run() { m!(); }\n"}, forbidden
    )

    assert statuses(result)["NO-A-TO-B"] == "FAIL"


def test_a_cycle_through_the_expansion_of_a_macro_is_found(
    tmp_path: Path, core_binary: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    cycles = rule("MODULE-CYCLES", "no_component_cycles", level="module")
    files = {"a.rs": "pub fn run() { m!(); }\n", "b.rs": "use crate::a;\npub fn make() {}\n"}
    result = _expansion(tmp_path, core_binary, capsys, files, cycles)

    assert statuses(result)["MODULE-CYCLES"] == "FAIL"


def test_the_template_of_a_macro_is_no_edge_of_its_module_in_a_cycle_rule(
    tmp_path: Path, core_binary: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    """`macros` holds a template: only a call puts the path in a module that compiles it."""
    cycles = rule("MODULE-CYCLES", "no_component_cycles", level="module")
    files = {"a.rs": "", "b.rs": "pub fn make() {}\nfn t() { m!(); }\n"}
    result = _expansion(tmp_path, core_binary, capsys, files, cycles)

    assert statuses(result)["MODULE-CYCLES"] == "PASS"


def _no_use_of_b(source: str) -> dict[str, object]:
    return rule(
        f"NO-{source.upper()}-TO-B",
        "forbidden_dependency",
        source=f"native.app.{source}",
        target="native.app.b",
        include_type_checking=True,
    )


CALLERS = {**dict.fromkeys(UNPLACED, EXPANDS), "a body with the crate name": ABSOLUTE_BODY}


@pytest.mark.parametrize(
    ("body", "call"),
    [(body, UNPLACED.get(name, "pub fn run() { m!(); }\n")) for name, body in CALLERS.items()],
    ids=CALLERS,
)
def test_the_path_of_a_macro_body_belongs_to_the_module_of_the_macro(
    tmp_path: Path, core_binary: Path, capsys: pytest.CaptureFixture[str], body: str, call: str
) -> None:
    """Without a build, the caller writes no path to `b`. The macro module holds it (AD-4107)."""
    files = {
        "lib.rs": "extern crate self as app;\n" + EXPANSION_LIB,
        "macros.rs": body,
        "a.rs": call,
    }
    rules = (_no_use_of_b("a"), _no_use_of_b("macros"))
    found = statuses(_expansion(tmp_path, core_binary, capsys, files, *rules, allow_build=False))

    assert (found["NO-A-TO-B"], found["NO-MACROS-TO-B"]) == ("PASS", "FAIL")


# AD-2260: Cargo declarations make names available to rustc. Checked doors come from bound uses.
MANIFEST = '[package]\nname = "{name}"\nversion = "0.0.0"\nedition = "2021"\n{rest}'
BASE_DEP = 'base-crate = { path = "../base" }\n'
PROC_MACRO = (
    "use proc_macro::TokenStream;\n"
    "#[proc_macro_derive(D)]\n"
    "pub fn d(_: TokenStream) -> TokenStream {\n"
    '    "fn g() { ::base_crate::make() }".parse().unwrap()\n'
    "}\n"
)
EXPORTED_MACRO = "#[macro_export]\nmacro_rules! call_b { () => { ::base_crate::make() } }\n"


def _crate(name: str, rest: str = "") -> dict[str, str]:
    return {f"crates/{name}/Cargo.toml": MANIFEST.format(name=name, rest=rest)}


def _app(manifest: str, **sources: str) -> dict[str, str]:
    """The app crate: its manifest, and its sources by name (`src__lib` is `src/lib.rs`)."""
    files = {"crates/app/Cargo.toml": MANIFEST.format(name="app", rest=manifest)}
    files.update({f"crates/app/{key.replace('__', '/')}.rs": text for key, text in sources.items()})
    return files


PROC_FILES = {
    "crates/Cargo.toml": '[workspace]\nmembers = ["base", "app", "d"]\n',
    **_crate("d", "[lib]\nproc-macro = true\n"),
    "crates/d/src/lib.rs": PROC_MACRO,
    **_app(
        f'[dependencies]\n{BASE_DEP}d = {{ path = "../d" }}\n',
        src__lib="#[derive(d::D)]\npub struct S;\n",
    ),
}
VENDOR_DEPS = f'[dependencies]\n{BASE_DEP}c = {{ path = "../../vendor/c" }}\n'
VENDOR_FILES = {
    "vendor/c/Cargo.toml": MANIFEST.format(name="c", rest=""),
    "vendor/c/src/lib.rs": EXPORTED_MACRO,
}
HIDDEN_DEPENDENCY = {
    # AD-2190, AD-3426: rustc expands the derive, so the compiler binds `::base_crate::make()` in
    # `app` and the edge is proved: FAIL (the old scan could not read the expansion: UNKNOWN).
    "a proc-macro crate builds the path from a string": (
        PROC_FILES,
        ("base", "d", "app"),
        ("d",),
        "FAIL",
    ),
    # #3053: rustc binds `::base_crate::make()` of the macro body in `app`, so the edge is proved:
    # FAIL, as for the proc macro above. The old scan did not see the call: a wrong PASS.
    "an exported macro of a crate outside the scan": (
        {**VENDOR_FILES, **_app(VENDOR_DEPS, src__lib="pub fn f() { c::call_b!(); }\n")},
        ("base", "app"),
        (),
        "FAIL",
    ),
    "a derive helper of a crate outside the scan": (
        {
            **VENDOR_FILES,
            "vendor/c/Cargo.toml": MANIFEST.format(name="c", rest="[lib]\nproc-macro = true\n"),
            "vendor/c/src/lib.rs": PROC_MACRO.replace(
                "derive(D)", "derive(D, attributes(base_crate))"
            ),
            **_app(
                VENDOR_DEPS,
                src__lib="use c::D;\n#[derive(D)]\n#[base_crate]\npub struct S;\n",
            ),
        },
        ("base", "app"),
        (),
        "UNKNOWN",
    ),
    "dev_dependencies with an underscore": (
        _app(
            f"[dev_dependencies]\n{BASE_DEP}",
            src__lib="",
            tests__t="fn t() { base_crate::make(); }\n",
        ),
        ("base", "app"),
        (),
        "PASS",
    ),
    "build_dependencies with an underscore": (
        _app(
            f"[build_dependencies]\n{BASE_DEP}",
            src__lib="",
            build="fn main() { base_crate::make(); }\n",
        ),
        ("base", "app"),
        (),
        "FAIL",
    ),
    "a declared dependency that no source uses": (
        _app(f"[dependencies]\n{BASE_DEP}", src__lib="pub fn f() {}\n"),
        ("base", "app"),
        (),
        "PASS",
    ),
}


@pytest.mark.parametrize(
    ("files", "labels", "app_requires", "expected"),
    HIDDEN_DEPENDENCY.values(),
    ids=HIDDEN_DEPENDENCY.keys(),
)
def test_a_cargo_declaration_does_not_prove_a_written_door(
    tmp_path: Path,
    core_binary: Path,
    capsys: pytest.CaptureFixture[str],
    files: dict[str, str],
    labels: tuple[str, ...],
    app_requires: tuple[str, ...],
    expected: str,
) -> None:
    crates = {"base": "base_crate", "d": "d", "app": "app"}
    parts = tuple(
        component(label, crates[label], app_requires if label == "app" else ()) for label in labels
    )
    result = validate(repository(tmp_path, core_binary, files, components=parts), capsys)

    assert statuses(result)["REQUIRES"] == expected


# Review of #916 (issue #946): each manifest compiles with `cargo build`, and the app crate uses
# `base` without a `requires` entry. A string form that the reader decoded wrongly or dropped hid
# the dependency. The reader now decodes it as Cargo does, so the verdict is FAIL.
ESCAPED = "base\\u002dcrate"
BASE_PATH = 'path = "../base"'
USES_BASE = {"src__lib": "use base_crate::make;\npub fn r() { make(); }\n"}
USES_FOO = {"src__lib": "pub fn r() { foo::make(); }\n"}
STRING_FORMS = {
    "a unicode escape in the key": _app(
        f'[dependencies]\n"{ESCAPED}" = {{ {BASE_PATH} }}\n', **USES_BASE
    ),
    "a unicode escape in package": _app(
        f'[dependencies]\nfoo = {{ package = "{ESCAPED}", {BASE_PATH} }}\n', **USES_FOO
    ),
    "a unicode escape in a workspace rename": {
        "crates/Cargo.toml": (
            '[workspace]\nmembers = ["base", "app"]\n'
            f'[workspace.dependencies]\nfoo = {{ package = "{ESCAPED}", path = "base" }}\n'
        ),
        **_app("[dependencies]\nfoo.workspace = true\n", **USES_FOO),
    },
    "a multi-line basic string in package": _app(
        f'[dependencies]\nfoo = {{ package = """base-crate""", {BASE_PATH} }}\n', **USES_FOO
    ),
    "a multi-line literal string in package": _app(
        f"[dependencies.foo]\npackage = '''base-crate'''\n{BASE_PATH}\n", **USES_FOO
    ),
}
NO_REQUIRES = (component("base", "base_crate"), component("app", "app"))


@pytest.mark.parametrize("files", STRING_FORMS.values(), ids=STRING_FORMS.keys())
def test_a_string_form_of_a_dependency_is_decoded_as_cargo_does_and_fails(
    tmp_path: Path, core_binary: Path, capsys: pytest.CaptureFixture[str], files: dict[str, str]
) -> None:
    result = validate(repository(tmp_path, core_binary, files, components=NO_REQUIRES), capsys)

    assert statuses(result)["REQUIRES"] == "FAIL"


PATH_OUT = '#[path = "../../base/src/lib.rs"]\nmod b;\npub fn r() { b::make(); }\n'


def test_a_path_attribute_into_a_file_of_another_crate_gives_no_pass(
    tmp_path: Path, core_binary: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    files = _app("", src__lib=PATH_OUT)
    result = validate(repository(tmp_path, core_binary, files, components=NO_REQUIRES), capsys)

    assert statuses(result).get("REQUIRES") != "PASS"
    assert result["status"] in {"FAIL", "UNKNOWN"}
