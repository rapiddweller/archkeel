# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""TypeScript declaration facts reach the Shared Query through the real core (AD-3420)."""

import json
import shutil
import sqlite3
from pathlib import Path

import pytest

from archkeel.exchange import scan as scan_request
from archkeel.exchange.core_binding import ProjectRoot
from archkeel.explorer.publish import prepare as publisher
from archkeel.explorer.query.dispatch import query
from archkeel.git.repository import prepare_disposable_git

ROOT = Path(__file__).parents[1]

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
    if clean:
        config_path = root / "tsconfig.json"
        settings = json.loads(config_path.read_text())
        settings["compilerOptions"]["target"] = "ES2018"
        config_path.write_text(json.dumps(settings))
    if broken:
        (root / "src" / "domain" / "broken.ts").write_text(
            'export const wrong: number = "text";\n', encoding="utf-8"
        )
    if asked:
        config = (root / "archkeel.toml").read_text(encoding="utf-8")
        (root / "archkeel.toml").write_text(config + "typescript_declarations = true\n")
    prepare_disposable_git(root)
    return ProjectRoot.of(root, None)


def _snapshot(project: ProjectRoot, core: Path) -> tuple[Path, Path]:
    def scan(target: ProjectRoot):
        options = scan_request.ScanOptions(topology=True, explorer=True)
        return scan_request.exchange_scan(options, target, core, [])

    path, _ = publisher.prepare_snapshot(project, core, scan, observed=False)
    return path, project.path


def _frame(project: ProjectRoot, core: Path) -> dict:
    options = scan_request.ScanOptions(topology=True, explorer=True)
    raw, _ = scan_request.exchange_scan(options, project, core, [])
    return json.loads(raw)["frame"]


def test_the_declarations_reach_the_shared_query_with_every_control(
    release_core: Path,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    project = _project(tmp_path)
    path, root = _snapshot(project, release_core)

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
    assert "TypeScript" in _frame(project, release_core)["premise"]


def test_a_project_that_does_not_type_check_states_the_diagnostics_as_a_gap(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    project = _project(tmp_path, name="broken")
    (project.path / "src" / "domain" / "broken.ts").write_text(
        'export const wrong: number = "text";\n', encoding="utf-8"
    )
    prepare = project.path / "archkeel.toml"
    assert prepare.is_file()
    path, root = _snapshot(project, release_core)
    premise = query(path, root, "unknowns", {})["scope_premise"]["text"]
    assert "typescript_diagnostics" in premise and "TS2322" in premise
    # The same diagnostic is a limitation with its place, and the page states its bound.
    listed = query(path, root, "limitations", {"cause": "diagnostic", "limit": 5})
    wrong = [item for item in listed["items"] if item["code"] == "TS2322"]
    assert len(wrong) == 1 and wrong[0]["file"].endswith("broken.ts") and wrong[0]["line"] == 1
    assert listed["total"] >= 1 and listed["truncated"] is (listed["total"] > listed["shown"])
    # The declarations that the compiler could read are still published.
    assert [i for i in query(path, root, "search", {"text": "fetchPage"})["items"]]


def _without_symbol_counts(path: Path) -> dict:
    """Read the import coverage from the native store, without declaration counts."""
    with sqlite3.connect(path) as db:
        db.row_factory = sqlite3.Row
        rows = db.execute(
            "SELECT part, language, state_source, state_windows, state_source_calls, "
            "files_indexed, files_with_calls, calls_count, imports_count, "
            "entry_points_json, selected_files_json, source_call_limitations_json, inputs_count, "
            "gap_ids_json "
            "FROM coverage_part ORDER BY part"
        ).fetchall()
    return {
        "complete": bool(rows) and all(row["state_source"] == "complete" for row in rows),
        "parts": [dict(row) for row in rows],
    }


_IMPORT_SCOPE = ("status", "violations", "rules", "scope_holds", "coverage")


@pytest.mark.parametrize("broken", [False, True], ids=["clean", "type-error"])
def test_declarations_do_not_change_import_verdicts_or_import_coverage(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch, broken: bool
) -> None:
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    frames = {}
    for name, asked in (("plain", False), ("asked", True)):
        project = _project(
            tmp_path,
            asked=asked,
            name=name,
            clean=True,
            broken=broken,
        )
        path, root = _snapshot(project, release_core)
        reply = query(path, root, "verdict", {})
        frame = _frame(project, release_core)
        frames[name] = (
            {**frame, "coverage": _without_symbol_counts(path)},
            {key: reply[key] for key in ("status", "exit_code", "rules_violated")},
            query(path, root, "unknowns", {}),
        )
    plain, asked = frames["plain"], frames["asked"]
    assert plain[0]["coverage"]["complete"] is True
    assert asked[1] == plain[1]
    for key in _IMPORT_SCOPE:
        assert asked[0][key] == plain[0][key], key
    premise = asked[2]["scope_premise"]["text"]
    assert ("typescript_diagnostics" in premise) == broken, premise
    # A limitation is evidence in the frame. It never reached a verdict above (AD-4421).
    codes = [item.get("code") for item in asked[0].get("limitations", [])]
    assert ("TS2322" in codes) == broken, codes
    # Only a producer that records limitations lets an empty list prove absence (Q20).
    assert asked[0].get("limitations_recorded") is True


def test_a_project_installed_compiler_is_never_run(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    project = _project(tmp_path, clean=True)
    package = project.path / "node_modules" / "typescript"
    (package / "lib").mkdir(parents=True)
    (package / "package.json").write_text('{"name":"typescript","version":"5.9.3"}')
    marker = tmp_path / "external-compiler-ran"
    (package / "lib" / "typescript.js").write_text(
        f'require("fs").writeFileSync({json.dumps(str(marker))}, "x");\n'
    )

    path, root = _snapshot(project, release_core)
    assert query(path, root, "search", {"text": "fetchPage"})["items"]
    assert not marker.exists()


def test_a_declaration_and_a_field_cite_the_line_that_writes_them(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    path, root = _snapshot(_project(tmp_path), release_core)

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
