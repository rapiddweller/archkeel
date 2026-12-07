# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Build a small Cargo workspace with an Archkeel contract, and validate it with the core.

Consumer: the tests of the Rust profile (AD-335). The workspace has two crates, `base` and `app`,
below `crates/`. A test changes the sources or the contract and reads the verdict of the core.
"""

from __future__ import annotations

import json
import re
import subprocess
from pathlib import Path
from typing import Any

import pytest
from core_support import run
from corpus_support import commit_tree

from archkeel.cli import core_only

WORKSPACE = """[workspace]
members = ["base", "app"]
"""
BASE = """[package]
name = "base-crate"
version = "0.0.0"
edition = "2021"
"""
APP = """[package]
name = "app"
version = "0.0.0"
edition = "2021"
[dependencies]
base-crate = { path = "../base" }
"""
BASE_SOURCE = "pub fn make() {}\n"
APP_SOURCE = "use base_crate::make;\npub fn run() { make(); }\n"
GRAPH_PAGE = """# Target

<!-- archkeel-component-graph -->
```mermaid
flowchart LR
{edges}
```
"""
PROVENANCE = ["docs/target.md"]


def component(label: str, crate: str, requires: tuple[str, ...] = ()) -> dict[str, Any]:
    """A component of the fixture. v6 grants the operations that a consumer may call (`through`):
    the base crate of the fixture publishes `make`, the one item that the app crate calls."""
    return {
        **({"public": ["native.base_crate:make"]} if crate == "base_crate" else {}),
        "id": f"COMP-{label.upper()}",
        "label": label,
        "packages": [f"native.{crate}"],
        "responsibilities": ["Own this crate."],
        "forbidden_responsibilities": [],
        "provenance": PROVENANCE,
        "requires": [
            {"component": name, "rationale": f"The {label} crate calls into the {name} crate."}
            for name in requires
        ],
        "decided_by": "architect",
    }


def rule(identifier: str, kind: str, **fields: Any) -> dict[str, Any]:
    return {
        "id": identifier,
        "kind": kind,
        "rationale": "The fixture states this rule.",
        "provenance": PROVENANCE,
        "decided_by": "architect",
        **fields,
    }


_CORES: dict[Path, Path] = {}
CRATE_RULES = (
    rule("ASSIGNED", "complete_assignment", source="native"),
    rule("REQUIRES", "complete_requires"),
    rule("NO-CYCLES", "no_component_cycles"),
)


_SUPPORTED = {
    "id", "label", "packages", "exact_modules", "public", "responsibilities",
    "forbidden_responsibilities", "provenance", "requires", "decided_by",
}  # fmt: skip


def _node(identifier: str, **fields: Any) -> dict[str, Any]:
    return {
        "schema": "archkeel-contract-6",
        "id": identifier,
        "responsibilities": ["Own this directory."],
        **fields,
    }


def _crate_dirs(sources: dict[str, str]) -> dict[str, str]:
    """The directory of each package: a v6 node owns a directory, not a package."""
    found = {}
    for name, text in sources.items():
        match = re.fullmatch(r"(.+)/Cargo\.toml", name)
        package = re.search(r'^name = "([^"]+)"', text, re.M) if match else None
        if match and package:
            found[package.group(1).replace("-", "_")] = match.group(1)
    return found


def _operations(public: Any, reads_public: bool) -> dict[str, str]:
    """A public item `module:symbol` is the operation `symbol` of the node, bound to the item.

    A whole module in the list (`native.app.b`) has no operation in v6. A rule that reads the public
    list needs it, so such a test must migrate; any other rule never reads it, so it is left out.
    """
    items = [item for item in public if ":" in item]
    assert not reads_public or len(items) == len(public), f"migrate the module items: {public}"
    found = {item.rsplit(":", 1)[-1]: item for item in items}
    assert len(found) == len(items), f"two public items with one name: {public}"
    return found


def _write_tree(
    root: Path,
    sources: dict[str, str],
    parts: tuple[dict[str, Any], ...],
    rules: tuple[dict[str, Any], ...],
) -> None:
    """Write a root node and one node for each component, in the directory that the component owns.

    A component that owns a module (`native.app.a`) owns the directory `a/` of its crate: the
    file `a.rs` moves to `a/mod.rs`, so the module keeps its path.
    """
    dirs = _crate_dirs(sources)
    reads_public = any(rule["kind"] in {"interface_boundary", "unused_public"} for rule in rules)
    provided = {part["label"]: _operations(part.get("public", ()), reads_public) for part in parts}
    (root / ".archkeel.json").write_text(json.dumps(_node("native", rules=list(rules))))
    for part in parts:
        extra = set(part) - _SUPPORTED
        assert not extra, f"a v6 node has no field {sorted(extra)}: migrate or delete the test"
        # The manifest and the targets of a crate (`cargo_toml`, `bin_*`) are no directory: the node
        # of the crate owns them.
        owned = [
            name
            for name in (*part["packages"], *part.get("exact_modules", ()))
            if not name.endswith(".cargo_toml") and not name.rsplit(".", 1)[-1].startswith("bin_")
        ]
        assert len(owned) == 1, f"a v6 node owns one directory, not {owned}: migrate the test"
        [package] = owned
        crate, *modules = package.removeprefix("native.").split(".")
        directory = dirs[crate]
        if modules:
            directory = f"{directory}/src/{'/'.join(modules)}"
            flat = root / f"{directory}.rs"
            if flat.exists():
                (root / directory).mkdir(parents=True, exist_ok=True)
                flat.rename(root / directory / "mod.rs")
        grants = [
            {**need, "through": [f"api.{name}" for name in provided.get(need["component"], ())]}
            for need in part["requires"]
        ]
        fields: dict[str, Any] = {"requires": grants}
        if provided[part["label"]]:
            fields["provides"] = [
                {
                    "id": "api",
                    "operations": [
                        {"name": name, "binding": symbol}
                        for name, symbol in provided[part["label"]].items()
                    ],
                }
            ]
        node = _node(part["label"], **fields)
        (root / directory).mkdir(parents=True, exist_ok=True)
        (root / directory / ".archkeel.json").write_text(json.dumps(node))


def repository(
    root: Path,
    binary: Path,
    files: dict[str, str] | None = None,
    components: tuple[dict[str, Any], ...] | None = None,
    rules: tuple[dict[str, Any], ...] = CRATE_RULES,
) -> Path:
    """Write the fixture below `root`. A file in `files` replaces or adds a file of the default.

    `binary` is the core that decides the fixture (the `core_binary` fixture). The marked graph
    draws the `requires` edges.
    """
    assert binary.is_file(), binary
    _CORES[root.resolve()] = binary
    sources = {
        "crates/Cargo.toml": WORKSPACE,
        "crates/base/Cargo.toml": BASE,
        "crates/base/src/lib.rs": BASE_SOURCE,
        "crates/app/Cargo.toml": APP,
        "crates/app/src/lib.rs": APP_SOURCE,
        **(files or {}),
    }
    parts = components or (
        component("base", "base_crate"),
        component("app", "app", ("base",)),
    )
    for name, text in sources.items():
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
    (root / "docs").mkdir(exist_ok=True)
    # The core still demands one marked component graph in a cited page (graph_check.rs).
    edges = "\n".join(
        f"    {part['label']} --> {need['component']}"
        for part in parts
        for need in part["requires"]
    )
    (root / "docs/target.md").write_text(GRAPH_PAGE.format(edges=edges or "    base"))
    _write_tree(root, sources, parts, rules)
    (root / "archkeel.toml").write_text(
        "[scan]\n"
        'language = "rust"\n'
        'roots = ["crates"]\n'
        'namespace = "native"\n'
        'contract = ".archkeel.json"\n'
    )
    # The producer runs `cargo check --locked`; the resolve graph (#2105) needs a lock file too.
    # Cargo never writes one into the scanned repository. No lock: no facts, no graph, UNKNOWN.
    if not (root / "crates/Cargo.lock").exists():
        subprocess.run(
            [
                "cargo",
                "generate-lockfile",
                "--offline",
                "--manifest-path",
                str(root / "crates/Cargo.toml"),
            ],
            check=False,
            capture_output=True,
        )
    commit_tree(root)
    return root


def validate(
    root: Path, capsys: pytest.CaptureFixture[str] | None = None, *, allow_build: bool = True
) -> dict[str, Any]:
    """Run `archkeel validate --json` on the fixture and return the result document."""
    return outcome(root, "validate", allow_build=allow_build)[1]


def report(root: Path, capsys: pytest.CaptureFixture[str] | None = None) -> dict[str, Any]:
    """Run `archkeel report --json` on the fixture and return the result document."""
    return outcome(root, "report")[1]


def outcome(
    root: Path, command: str = "validate", *, allow_build: bool = True
) -> tuple[int, dict[str, Any]]:
    """The exit code and the result document of `archkeel <command> --json` on the fixture.

    AD-1130: the operator allows compilation by the environment. A fixture run allows it unless
    `allow_build` is false.
    """
    binary = _CORES[root.resolve()]
    with pytest.MonkeyPatch.context() as patch:
        patch.setattr(core_only, "locate_core", lambda: binary)
        if allow_build:
            patch.setenv("ARCHKEEL_ALLOW_BUILD", "1")
        else:
            patch.delenv("ARCHKEEL_ALLOW_BUILD", raising=False)
        return run(command, "--root", str(root))


def assert_open_pair(frame: dict[str, Any], rule: str, source: str, target: str) -> None:
    """Check the pair on its hold or on the linked runtime window."""
    hold = frame["explain"]["holds"]["rules"].get(rule)
    if hold is not None and any(
        pair["source"] == source and pair["target"] == target for pair in hold["pairs"]
    ):
        return
    ids = frame["rule_windows"][rule]["ids"]
    assert any(
        window["id"] in ids
        and target in window["cause"]
        and window["evidence"]
        and any(
            gap["subjects"] == [source]
            and gap["reason"] == window["cause"]
            and gap["evidence"] == window["evidence"]
            for gap in frame["collection_gaps"]
        )
        for window in frame["windows"]["WINDOWS-ACCEPTED"]
    ), (rule, source, target)


def statuses(result: dict[str, Any]) -> dict[str, str]:
    """The status of each rule by id."""
    return {name: row[1] for name, row in result.get("frame", {}).get("rules", {}).items()}


def claims(result: dict[str, Any]) -> list[str]:
    """Each thing the run reports: the violations, the gaps, the source gaps and the refusal."""
    frame = result.get("frame", {})
    found = [
        f"{name}: {row['source']} -> {row['target']}: {row['cause']}"
        for name, rows in frame.get("details", {}).items()
        for row in rows
    ]
    found += [f"{gap['kind']}: {gap['subject']}: {gap['reason']}" for gap in result.get("gaps", ())]
    found += [
        f"{gap['kind']}: {', '.join(gap['subjects'])}: {gap['reason']}"
        for gap in frame.get("collection_gaps", ())
    ]
    found += [f"{name}: {reason}" for name, reason in frame.get("explained", {}).items()]
    if "refusal" in result:
        found.append(f"{result['refusal']['kind']}: {result['refusal']['message']}")
    return found
