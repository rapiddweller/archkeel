# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""TypeScript declaration facts reach the Shared Query through the real core (AD-3420)."""

import json
import shutil
import sqlite3
from pathlib import Path

import pytest

from archkeel.cli import core_explorer, core_only
from archkeel.cli.core_arguments import Options
from archkeel.cli.core_binding import ProjectRoot
from archkeel.cli.native_scan import prepare_disposable_git
from archkeel.explorer_queries import query

ROOT = Path(__file__).parents[1]
COMPILER = ROOT / "tools" / "browser-runtime" / "node_modules" / "typescript"

pytestmark = pytest.mark.skipif(
    shutil.which("node") is None or not COMPILER.is_dir(),
    reason="Install Node.js 22 and run `make browser-runtime-install`.",
)

MODEL = """\
export interface Item { id: string; parent?: string | null; }
export interface Page { items: Item[]; next: string | null; total?: number; }
"""
API = """\
import type { Page, Item } from "./model.js";
import type { Thing } from "missing-package";
export async function fetchPage(parent: string, cursor: string | null): Promise<Page> {
  return { items: [], next: cursor };
}
function hidden(value: number): number { return value; }
export function inferred(value: number) { return { total: value }; }
export function shadow<Item>(value: Item): Item { return value; }
export function open(value: Thing): Thing { return value; }
"""
INDEX = """\
export { fetchPage as load } from "./api.js";
export type { Page as ResultPage } from "./model.js";
"""


def _project(
    tmp_path: Path,
    *,
    toolchain: bool,
    asked: bool = True,
    name: str = "project",
    clean: bool = False,
    broken: bool = False,
) -> ProjectRoot:
    root = tmp_path / name
    shutil.copytree(ROOT / "fixtures" / "H-typescript-checkout", root)
    api = API.replace('import type { Thing } from "missing-package";\n', "") if clean else API
    api = api.replace("(value: Thing): Thing", "(value: number): number") if clean else api
    for name, text in {"model.ts": MODEL, "api.ts": api, "index.ts": INDEX}.items():
        (root / "src" / "domain" / name).parent.mkdir(parents=True, exist_ok=True)
        (root / "src" / "domain" / name).write_text(text, encoding="utf-8")
    if broken:
        (root / "src" / "domain" / "broken.ts").write_text(
            'export const wrong: number = "text";\n', encoding="utf-8"
        )
    if asked:
        config = (root / "archkeel.toml").read_text(encoding="utf-8")
        (root / "archkeel.toml").write_text(config + "typescript_declarations = true\n")
    if toolchain:
        (root / "node_modules").mkdir()
        (root / "node_modules" / "typescript").symlink_to(COMPILER)
    prepare_disposable_git(root)
    return ProjectRoot.of(root, None)


def _snapshot(project: ProjectRoot, core: Path) -> tuple[Path, Path]:
    def scan(target: ProjectRoot):
        options = Options(config=target.config, topology=True, explorer=True)
        return core_only._exchange_scan(options, target, core, [])

    path, _ = core_explorer._prepare_snapshot(project, core, scan, observed=False)
    return path, project.path


def _frame(path: Path) -> dict:
    with sqlite3.connect(path) as db:
        return json.loads(db.execute("SELECT document FROM frame").fetchone()[0])


def test_the_declarations_reach_the_shared_query_with_every_control(
    release_core: Path,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    monkeypatch.setenv("ARCHKEEL_ALLOW_TYPESCRIPT", "1")
    path, root = _snapshot(_project(tmp_path, toolchain=True), release_core)

    def items(text: str) -> list[dict]:
        return query(path, root, "search", {"text": text})["items"]

    fetch = next(i for i in items("fetchPage") if i["kind"] == "function")
    assert [p["name"] for p in fetch["parameters"]] == ["parent", "cursor"]
    assert fetch["parameters"][1]["shape"]["shape"] == "union" and fetch["signature_complete"]
    page = next(i for i in items("Page") if i["kind"] == "class")
    target = fetch["returns_shape"]["args"][0]["binding"]
    assert target["binding"] == "defined" and target["definition_element"] == page["id"]
    fields = {a["name"]: a for a in page["attributes"]}
    assert fields["next"]["annotation"] == "string | null"  # nullable: never optional
    assert fields["total"]["annotation"] == "number"
    # A declaration that is not exported has no record.
    assert not [i for i in items("hidden") if i["kind"] == "function"]
    # A type parameter that shadows an exported type is not linked to it.
    shadow = next(i for i in items("shadow") if i["kind"] == "function")
    assert shadow["parameters"][0]["shape"]["binding"] == {
        "binding": "unproven", "cause": "generic_parameter",
    }  # fmt: skip
    # A re-export keeps both names: the alias stands at the re-exporting module.
    load = next(i for i in items("load") if i["kind"] == "alias")
    assert load["module"].endswith(
        "index_x2e_ts"
    )  # the origin text is a Facts field, not published yet
    alias = next(i for i in items("ResultPage") if i["kind"] == "alias")
    assert alias["declaration_evidence"][0]["line"] == 2
    assert not query(path, root, "children", {"parent": alias["id"]})["items"]
    # An inferred return type is never shown as written: no text, no shape, an incomplete signature.
    inferred = next(i for i in items("inferred") if i["kind"] == "function")
    assert inferred.get("returns") is None and "returns_shape" not in inferred
    assert inferred["signature_complete"] is False
    # A type that the compiler cannot give stays unproven: nothing is invented.
    opened = next(i for i in items("open") if i["kind"] == "function")
    assert opened["parameters"][0]["shape"]["binding"]["binding"] == "unproven"
    assert "TypeScript" in _frame(path)["premise"]


@pytest.mark.parametrize(
    ("toolchain", "allowed", "cause"),
    [
        (False, True, "typescript_not_found"),
        (True, False, "not allowed by the operator"),
    ],
)
def test_a_missing_toolchain_or_switch_states_the_cause_and_no_symbol(
    release_core: Path,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    toolchain: bool,
    allowed: bool,
    cause: str,
) -> None:
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    if allowed:
        monkeypatch.setenv("ARCHKEEL_ALLOW_TYPESCRIPT", "1")
    else:
        monkeypatch.delenv("ARCHKEEL_ALLOW_TYPESCRIPT", raising=False)
    path, root = _snapshot(_project(tmp_path, toolchain=toolchain), release_core)
    assert not [i for i in query(path, root, "search", {"text": "fetchPage"})["items"]]
    frame = _frame(path)
    assert cause in frame["premise"], frame["premise"]


def test_a_missing_toolchain_is_an_explicit_gap_and_the_import_verdict_is_unchanged(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    monkeypatch.setenv("ARCHKEEL_ALLOW_TYPESCRIPT", "1")
    plain, plain_root = _snapshot(
        _project(tmp_path, toolchain=False, asked=False, name="plain"), release_core
    )
    asked, asked_root = _snapshot(_project(tmp_path, toolchain=False, name="asked"), release_core)
    # The cause is a queryable row of the gaps, named by its code, and it is not in the plain scan.
    assert (
        "typescript_not_found" in query(asked, asked_root, "unknowns", {})["scope_premise"]["text"]
    )
    assert "typescript_" not in query(plain, plain_root, "unknowns", {})["scope_premise"]["text"]

    # A gap that states its effect withholds symbols only: the import verdicts do not change.
    def verdict(path: Path, root: Path) -> dict:
        reply = query(path, root, "verdict", {})
        return {key: reply[key] for key in ("status", "exit_code", "rules_violated")}

    assert verdict(asked, asked_root) == verdict(plain, plain_root)


def test_a_project_that_does_not_type_check_states_the_diagnostics_as_a_gap(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    monkeypatch.setenv("ARCHKEEL_ALLOW_TYPESCRIPT", "1")
    project = _project(tmp_path, toolchain=True, name="broken")
    (project.path / "src" / "domain" / "broken.ts").write_text(
        'export const wrong: number = "text";\n', encoding="utf-8"
    )
    prepare = project.path / "archkeel.toml"
    assert prepare.is_file()
    path, root = _snapshot(project, release_core)
    premise = query(path, root, "unknowns", {})["scope_premise"]["text"]
    assert "typescript_diagnostics" in premise and "TS2322" in premise
    # The declarations that the compiler could read are still published.
    assert [i for i in query(path, root, "search", {"text": "fetchPage"})["items"]]


def _without_symbol_counts(coverage: dict) -> dict:
    """The counts of published symbols are the one coverage fact that the provider may add."""
    parts = [
        {
            **{k: v for k, v in part.items() if k != "files_with_symbols"},
            "facts": {k: v for k, v in part["facts"].items() if k != "symbols"},
        }
        for part in coverage["parts"]
    ]
    return {**coverage, "parts": parts}


_IMPORT_SCOPE = ("status", "violations", "rules", "scope_holds", "coverage")


@pytest.mark.parametrize("case", ["no_toolchain", "type_error", "success"])
def test_the_provider_changes_no_import_verdict_and_no_import_coverage(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch, case: str
) -> None:
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    monkeypatch.setenv("ARCHKEEL_ALLOW_TYPESCRIPT", "1")
    toolchain = case != "no_toolchain"
    frames = {}
    for name, asked in (("plain", False), ("asked", True)):
        project = _project(
            tmp_path,
            toolchain=toolchain,
            asked=asked,
            name=name,
            clean=True,
            broken=case == "type_error",
        )
        path, root = _snapshot(project, release_core)
        reply = query(path, root, "verdict", {})
        with sqlite3.connect(path) as db:
            coverage = json.loads(db.execute("SELECT coverage FROM analysis").fetchone()[0])
        frames[name] = (
            {**_frame(path), "coverage": _without_symbol_counts(coverage)},
            {key: reply[key] for key in ("status", "exit_code", "rules_violated")},
            query(path, root, "unknowns", {}),
        )
    plain, asked = frames["plain"], frames["asked"]
    assert (
        plain[0]["coverage"]["complete"] is True
    )  # the import scope is complete without the provider
    assert asked[1] == plain[1]
    for key in _IMPORT_SCOPE:
        assert asked[0][key] == plain[0][key], key
    cause = {"no_toolchain": "typescript_not_found", "type_error": "typescript_diagnostics"}.get(
        case
    )
    premise = asked[2]["scope_premise"]["text"]
    assert cause in premise if cause else "typescript_not_found" not in premise
    assert "typescript_" not in plain[2]["scope_premise"]["text"]


def test_a_planted_provider_script_is_never_run(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    monkeypatch.setenv("ARCHKEEL_ALLOW_TYPESCRIPT", "1")
    temp = tmp_path / "tmp"
    temp.mkdir()
    monkeypatch.setenv("TMPDIR", str(temp))
    marker = tmp_path / "planted-ran"
    script = f'require("fs").writeFileSync({json.dumps(str(marker))}, "x");\n'
    # A name that an earlier version of the runner built from the public hash of the script.
    for name in ("archkeel-typescript-provider.cjs", "provider.cjs"):
        (temp / name).write_text(script, encoding="utf-8")
    path, root = _snapshot(_project(tmp_path, toolchain=True, clean=True), release_core)
    assert not marker.exists()
    assert query(path, root, "search", {"text": "fetchPage"})["items"]  # the shipped script ran
    assert sorted(p.name for p in temp.iterdir()) == [
        "archkeel-typescript-provider.cjs",
        "provider.cjs",
    ]


def test_a_declaration_and_a_field_cite_the_line_that_writes_them(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    monkeypatch.setenv("ARCHKEEL_ALLOW_TYPESCRIPT", "1")
    path, root = _snapshot(_project(tmp_path, toolchain=True), release_core)

    def found(text: str, kind: str) -> dict:
        return next(
            i for i in query(path, root, "search", {"text": text})["items"] if i["kind"] == kind
        )

    def cited(item: dict) -> tuple[str, int, int, int]:
        (site,) = item["declaration_evidence"]
        return site["path"], site["line"], site["end_line"], site["column"]

    # The citation is the line of the declaration; the column is the indent of that line.
    assert cited(found("fetchPage", "function")) == ("src/domain/api.ts", 3, 3, 0)
    page = found("Page", "class")
    assert cited(page) == ("src/domain/model.ts", 2, 2, 0)
    for child in query(path, root, "children", {"parent": page["id"]})["items"]:
        assert cited(child) == ("src/domain/model.ts", 2, 2, 0), child["display_name"]
    # The cited line is the line that the file holds at that place.
    lines = (root / "src/domain/model.ts").read_text(encoding="utf-8").splitlines()
    assert "interface Page" in lines[1]


def test_the_snapshot_key_follows_the_compiler_of_the_configured_tsconfig(tmp_path: Path) -> None:
    from archkeel.cli.core_explorer_identity import _compiler_version

    root = tmp_path / "repo"
    (root / "packages" / "app").mkdir(parents=True)
    (root / "archkeel.toml").write_text(
        '[scan]\nlanguage = "typescript"\ntsconfig = "packages/app/tsconfig.json"\n',
        encoding="utf-8",
    )
    project = ProjectRoot.of(root, None)
    assert _compiler_version(project) == "none"
    nested = root / "packages" / "app" / "node_modules" / "typescript"
    nested.mkdir(parents=True)
    (nested / "package.json").write_text('{"version": "5.9.3"}', encoding="utf-8")
    first = _compiler_version(project)
    assert first != "none"  # the compiler of the sub-project, not of the repository root
    (nested / "package.json").write_text('{"version": "6.0.0"}', encoding="utf-8")
    assert _compiler_version(project) != first  # an upgrade changes the snapshot key
