# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""One draft for `archkeel init`, MCP and Studio: the measured folders as components (AD-3422)."""

import asyncio
import json
import sqlite3
from pathlib import Path

import pytest
from core_support import run
from explorer_support import browser
from mcp_support import client_for, wait_for_snapshot
from test_verdict_after_draft import _api, _call, _project, _studio

from archkeel.cli import core_only
from archkeel.exchange.core_contract import APPLIED, REFUSED, Cause, EditResult
from archkeel.exchange.core_json import CoreError
from archkeel.explorer.draft import write as draft_write
from archkeel.explorer.draft.plan import Draft, component_folders
from archkeel.explorer.draft.scope import verdict_modules
from archkeel.explorer.records.filters import hide_test_paths
from archkeel.explorer.records.rows import read_measured_modules
from archkeel.explorer.snapshot.store import open_snapshot

NODE = ".archkeel.json"
JVM = "src/main/{0}/org/shop"
PROJECTS = {
    "python": (
        {
            "pyproject.toml": '[project]\nname = "shop"\nversion = "1"\n'
            'requires-python = ">=3.10"\n',
            "shop/__init__.py": "",
            "shop/cart/__init__.py": "",
            "shop/cart/total.py": "def total() -> int:\n    return 1\n",
            "tests/test_total.py": "def test_total() -> None: ...\n",
        },
        {"shop/cart"},
    ),
    "rust": (
        {
            "Cargo.toml": '[package]\nname = "shop"\nversion = "0.1.0"\nedition = "2021"\n',
            "src/main.rs": "mod cart;\nmod pay;\nfn main() {}\n",
            "src/cart/mod.rs": "pub fn total() {}\n",
            "src/pay/mod.rs": "pub fn pay() {}\n",
            "tests/all.rs": "#[test]\nfn all() {}\n",
        },
        {"src/cart", "src/pay"},
    ),
    "typescript": (
        {
            "package.json": '{"name": "shop"}\n',
            "tsconfig.json": '{"compilerOptions": {"module": "esnext"}, "include": ["src"]}\n',
            "src/shop.ts": "export const shop = 1;\n",
            "src/cart/total.ts": "export const total = 1;\n",
            "src/pay/pay.ts": "export const pay = 1;\n",
        },
        {"src/cart", "src/pay"},
    ),
    "java": (
        {
            "pom.xml": "<project/>\n",
            f"{JVM.format('java')}/Shop.java": "package org.shop;\npublic class Shop {}\n",
            f"{JVM.format('java')}/cart/Cart.java": "package org.shop.cart;\nclass Cart {}\n",
            f"{JVM.format('java')}/pay/Pay.java": "package org.shop.pay;\nclass Pay {}\n",
            "src/test/java/org/shop/ShopTest.java": "package org.shop;\nclass ShopTest {}\n",
        },
        {f"{JVM.format('java')}/cart", f"{JVM.format('java')}/pay"},
    ),
    "kotlin": (
        {
            "build.gradle.kts": 'plugins { kotlin("jvm") version "2.0.0" }\n',
            f"{JVM.format('kotlin')}/cart/Cart.kt": "package org.shop.cart\nclass Cart\n",
            f"{JVM.format('kotlin')}/pay/Pay.kt": "package org.shop.pay\nclass Pay\n",
        },
        {f"{JVM.format('kotlin')}/cart", f"{JVM.format('kotlin')}/pay"},
    ),
    "dart": (
        {
            "pubspec.yaml": "name: shop\nenvironment:\n  sdk: ^3.0.0\n",
            "lib/shop.dart": "export 'src/cart/total.dart';\n",
            "lib/src/cart/total.dart": "int total() => 1;\n",
            "lib/src/pay/pay.dart": "int pay() => 1;\n",
        },
        {"lib/src/cart", "lib/src/pay"},
    ),
}
WORKSPACE = {
    "Cargo.toml": '[workspace]\nresolver = "2"\nmembers = ["crates/cart", "tools/pay"]\n',
    **{
        f"{folder}/{name}": text
        for folder in ("crates/cart", "tools/pay")
        for name, text in {
            "Cargo.toml": f'[package]\nname = "{folder[-3:]}"\nversion = "0.1.0"\n',
            "src/lib.rs": "pub fn run() {}\n",
        }.items()
    },
}


PACKAGES = {
    "package.json": '{"name": "shop", "private": true, "workspaces": ["packages/*"]}\n',
    "tsconfig.json": '{"compilerOptions": {"module": "esnext"}, "include": ["packages"]}\n',
    **{
        f"packages/{name}/{file}": text
        for name in ("cart", "pay")
        for file, text in {
            "package.json": f'{{"name": "@shop/{name}", "version": "1.0.0"}}\n',
            "src/index.ts": "export const run = 1;\n",
        }.items()
    },
}


def _jvm(language: str, suffix: str, manifest: str) -> dict[str, str]:
    """Two build modules below one root manifest."""
    return {manifest: ""} | {
        f"{name}/{file}": text
        for name in ("cart", "pay")
        for file, text in {
            manifest: "",
            f"src/main/{language}/org/shop/{name}/Run.{suffix}": f"package org.shop.{name}"
            + (";\nclass Run {}\n" if language == "java" else "\nclass Run\n"),
        }.items()
    }


CASES = PROJECTS | {
    "java modules": (_jvm("java", "java", "pom.xml"), {"cart", "pay"}),
    "kotlin modules": (
        _jvm("kotlin", "kt", "build.gradle.kts")
        | {"pay/src/main/kotlin/org/shop/pay/Run.jvm.kt": "package org.shop.pay\nclass Other\n"},
        {"cart", "pay"},
    ),
    "rust workspace": (WORKSPACE, {"crates/cart", "tools/pay"}),
    "typescript workspace": (PACKAGES, {"packages/cart", "packages/pay"}),
}


def _names(cache: Path, snapshot: str) -> set[tuple[str, str]]:
    [path] = cache.rglob(f"{snapshot}.sqlite3")
    with open_snapshot(path) as db:
        return {
            (module.name, module.path) for module in read_measured_modules(db) if not module.is_test
        }


def _read_files(cache: Path, snapshot: str) -> set[str]:
    """Every file that the scan read as a module, with no rule of the draft applied."""
    [path] = cache.rglob(f"{snapshot}.sqlite3")
    with open_snapshot(path) as db:
        return {row[0] for row in db.execute("SELECT path FROM element WHERE kind='module'")}


def _nodes(root: Path) -> set[str]:
    return {path.parent.relative_to(root).as_posix() for path in root.rglob(NODE)}


@pytest.mark.parametrize("case", CASES)
@pytest.mark.usefixtures("release_core")
def test_init_and_mcp_draft_the_same_components_and_reach_a_verdict(
    tmp_path: Path, case: str
) -> None:
    files, folders = CASES[case]
    root = _project(tmp_path / "shop", files)
    code, document = run("init", "--root", str(root), "--out", str(tmp_path / "init"))
    assert code == 0, document
    assert _nodes(tmp_path / "init") == {".", *folders}

    async def drive() -> None:
        async with client_for(root, tmp_path / "cache") as client:
            await wait_for_snapshot(client, root)
            plan = await _call(client, "contract_draft")
            assert plan["outcome"] == "planned" and plan["authorized"] is False, plan
            assert {item["directory"] for item in plan["components"]} == folders
            assert _nodes(root) == set(), "a plan writes nothing"
            wrong = await _call(client, "contract_draft", confirm_snapshot="another")
            assert wrong["outcome"] == "refused" and _nodes(root) == set(), wrong

            done = await _call(client, "contract_draft", confirm_snapshot=plan["snapshot"])
            assert done["outcome"] == "written", done
            assert _nodes(root) == {".", *folders}
            for node in root.rglob(NODE):
                document = json.loads(node.read_text())
                assert not {"requires", "provides", "decided_by"} & document.keys(), document
            first = await _call(client, "rescan")
            assert first["status"] in {"PASS", "FAIL", "UNKNOWN"}, first.get("reason")
            assert first["contract_state"] == "Contract: uncommitted draft, not authorized"

            names = [_names(tmp_path, answer["snapshot"]) for answer in (plan, first)]
            assert names[0] == names[1], "the draft must not rename a module"

            before = {node: node.read_bytes() for node in root.rglob(NODE)}
            again = await _call(client, "contract_draft", confirm_snapshot=first["snapshot"])
            assert again["outcome"] == "refused" and "exists already" in again["message"], again
            assert before == {node: node.read_bytes() for node in root.rglob(NODE)}

    asyncio.run(drive())


@pytest.mark.usefixtures("release_core", "studio_assets")
def test_studio_shows_the_plan_and_writes_it_on_request(tmp_path: Path) -> None:
    files, folders = PROJECTS["typescript"]
    root = _project(tmp_path / "shop", files)
    with _studio(root, tmp_path / "cache") as port, browser(tmp_path / "profile") as page:
        page.send("Page.navigate", url=f"http://127.0.0.1:{port}/")
        page.wait("document.querySelector('#draft-contract') !== null", 30)
        page.evaluate("document.querySelector('#draft-contract summary').click()")
        shown = page.evaluate("document.querySelector('#draft-contract').innerText")
        assert all(folder in shown for folder in folders), shown
        assert _nodes(root) == set()
        (root / "src/new").mkdir()
        (root / "src/new/new.ts").write_text("export const n = 1;\n")
        page.evaluate("document.querySelector('#write-draft').click()")
        page.wait("document.querySelector('#draft-rescan') !== null", 30)
        assert _nodes(root) == set(), "an old plan writes nothing"
        page.evaluate("document.querySelector('#draft-rescan').click()")
        page.wait(
            "document.querySelector('#write-draft') !== null && "
            "document.querySelector('#draft-contract').innerText.includes('src/new')",
            30,
        )
        folders = {*folders, "src/new"}
        page.evaluate("document.querySelector('#write-draft').click()")
        page.wait("document.querySelector('#contract-state') !== null", 30)
        assert _nodes(root) == {".", *folders}
        assert page.evaluate("document.querySelector('#draft-contract') === null")
        status, _ = _api(port, "POST", "/api/v1/contract/draft", {"write": True})
        assert status == 400


@pytest.mark.parametrize(
    ("paths", "package", "folders"),
    [
        (["a.py", "b.py"], False, {}),
        (["app/a.ts", "app/b.ts"], False, {}),
        (["src/main.rs", "src/exec/a.rs"], False, {"src/exec": 1}),
        (["shop/__init__.py", "shop/core/x/a.py", "shop/core/y/b.py"], True, {"shop/core": 2}),
        (
            ["lib/a.dart", "lib/src/x/a.dart", "lib/src/y/b.dart"],
            False,
            {"lib/src/x": 1, "lib/src/y": 1},
        ),
        (["one/a.kt", "two/deep/b.kt"], False, {"one": 1, "two": 1}),
    ],
)
def test_the_folders_that_divide_the_files_are_the_components(
    paths: list[str], package: bool, folders: dict[str, int]
) -> None:
    assert component_folders(paths, stop_at_files=package) == folders


def test_a_refused_writer_leaves_no_file(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    refusal = EditResult(REFUSED, Cause.INVALID, None, (), "refused")
    monkeypatch.setattr(draft_write, "run_edit", lambda *_: refusal)
    plan = Draft("[scan]\n", "shop", [("cart", "cart")])
    with pytest.raises(CoreError, match="rolled back"):
        draft_write.write_draft(tmp_path, tmp_path / "core", plan)
    assert list(tmp_path.iterdir()) == []


WEB = {
    "web/package.json": '{"name": "web"}\n',
    "web/tsconfig.json": '{"compilerOptions": {"module": "esnext"}, "include": ["src"]}\n',
    "web/src/w.ts": "export const w = 1;\n",
}
PYTHON = {
    "pyproject.toml": '[project]\nname = "x"\nversion = "1"\nrequires-python = ">=3.11"\n',
    "x/__init__.py": "",
    **{f"x/{name}/{file}": "" for name in ("a", "b") for file in ("__init__.py", "m.py")},
}
OWN = "a project of its own; the scan of the root project does not read it"
TEST = "test code; the verdict reads production code only"
UNREAD = "the scan does not read these files"
#: The files, the drafted folders and the folders that the plan leaves out: files and reason.
LEFT_OUT = {
    "python beside typescript": (
        PYTHON | WEB | {"scripts/run.py": "", "tests/test_a.py": "", "x/a/test_a.py": ""},
        {"x/a", "x/b"},
        {("scripts", 1, UNREAD), ("tests", 1, UNREAD), ("x/a", 1, TEST), ("web", 1, OWN)},
    ),
    "rust targets": (
        PROJECTS["rust"][0]
        | {"benches/speed.rs": "fn main() {}\n", "examples/show.rs": "fn main() {}\n"},
        {"src/cart", "src/pay"},
        {("benches", 1, TEST), ("examples", 1, TEST), ("tests", 1, TEST)},
    ),
    "kotlin test source set": (
        PROJECTS["kotlin"][0] | {"src/jvmTest/kotlin/org/shop/T.kt": "package org.shop\nclass T\n"},
        PROJECTS["kotlin"][1],
        {("src/jvmTest", 1, TEST)},
    ),
    "tests beside the code": (
        PROJECTS["typescript"][0] | {"src/cart/total.test.ts": "export const t = 1;\n"},
        {"src/cart", "src/pay"},
        {("src/cart", 1, TEST)},
    ),
}


@pytest.mark.parametrize("case", LEFT_OUT)
@pytest.mark.usefixtures("release_core")
def test_the_plan_holds_what_the_verdict_reads_and_names_the_rest(
    tmp_path: Path, case: str
) -> None:
    files, folders, left_out = LEFT_OUT[case]
    root = _project(tmp_path / "shop", files)

    async def drive() -> None:
        async with client_for(root, tmp_path / "cache") as client:
            await wait_for_snapshot(client, root)
            plan = await _call(client, "contract_draft")
            assert {item["directory"] for item in plan["components"]} == folders, plan
            if case == "python beside typescript":
                observed = _read_files(tmp_path, plan["snapshot"])
                assert "x/a/test_a.py" in observed and "tests/test_a.py" not in observed
            stated = {(i["directory"], i["files"], i["reason"]) for i in plan["left_out"]}
            assert stated == left_out, plan
            done = await _call(client, "contract_draft", confirm_snapshot=plan["snapshot"])
            assert done["outcome"] == "written", done
            verdict = await _call(client, "rescan")
            assert verdict["status"] in {"PASS", "FAIL", "UNKNOWN"}, verdict
            read = _read_files(tmp_path, verdict["snapshot"])
            assert all(any(f.startswith(folder + "/") for f in read) for folder in folders)
            source = {f for f in files if f.endswith((".py", ".rs", ".ts", ".kt"))}
            assert len(source - read) == sum(item[1] for item in left_out), read

    asyncio.run(drive())


@pytest.mark.usefixtures("release_core")
def test_two_python_packages_below_3_11_get_a_pin_and_a_verdict(tmp_path: Path) -> None:
    root = _project(
        tmp_path / "shop",
        {
            "pyproject.toml": '[project]\nname = "s"\nversion = "1"\nrequires-python = ">=3.10"\n',
            **{f"src/{name}/{file}": "" for name in ("x", "y") for file in ("__init__.py", "m.py")},
        },
    )

    async def drive() -> None:
        async with client_for(root, tmp_path / "cache") as client:
            await wait_for_snapshot(client, root)
            plan = await _call(client, "contract_draft")
            assert 'python = "3.11"' in plan["scan_configuration"], plan
            await _call(client, "contract_draft", confirm_snapshot=plan["snapshot"])
            first = await _call(client, "rescan")
            assert first["status"] == "UNKNOWN", first
            assert _names(tmp_path, plan["snapshot"]) == _names(tmp_path, first["snapshot"])

    asyncio.run(drive())


@pytest.mark.usefixtures("release_core")
def test_a_plan_from_before_a_source_change_writes_nothing(tmp_path: Path) -> None:
    root = _project(tmp_path / "shop", PYTHON)

    async def drive() -> None:
        async with client_for(root, tmp_path / "cache") as client:
            await wait_for_snapshot(client, root)
            plan = await _call(client, "contract_draft")
            (root / "x/new").mkdir()
            (root / "x/new/m.py").write_text("")
            (root / "x/b/m.py").unlink()
            old = await _call(client, "contract_draft", confirm_snapshot=plan["snapshot"])
            assert old["outcome"] == "refused" and old["cause"] == "stale", old
            assert "scan again" in old["message"], old
            assert _nodes(root) == set()
            await _call(client, "rescan")
            fresh = await _call(client, "contract_draft")
            assert "x/new" in {item["directory"] for item in fresh["components"]}
            done = await _call(client, "contract_draft", confirm_snapshot=fresh["snapshot"])
            assert done["outcome"] == "written", done

    asyncio.run(drive())


@pytest.mark.parametrize("changed", ["archkeel.toml", NODE, f"cart/{NODE}"])
def test_a_failed_draft_keeps_a_file_that_the_user_changed(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, changed: str
) -> None:
    def edit(root: Path, _binary: Path, _revision: str, asked: dict[str, object]) -> EditResult:
        folder = asked.get("directory", ".")
        if folder == "pay":
            (root / changed).write_text("the work of the user\n")
            return EditResult(REFUSED, Cause.STALE, None, (), "the contract changed")
        name = (Path(str(folder)) / NODE).as_posix()
        (root / name).parent.mkdir(exist_ok=True)
        (root / name).write_text("{}\n")
        return EditResult(APPLIED, None, "one", (name,), None)

    monkeypatch.setattr(draft_write, "run_edit", edit)
    plan = Draft("[scan]\n", "shop", [("cart", "cart"), ("pay", "pay")])
    with pytest.raises(CoreError, match="kept") as refused:
        draft_write.write_draft(tmp_path, tmp_path / "core", plan)
    assert changed in str(refused.value)
    left = {p.relative_to(tmp_path).as_posix() for p in tmp_path.rglob("*") if p.is_file()}
    assert left == {changed}
    assert (tmp_path / changed).read_text() == "the work of the user\n"


@pytest.mark.usefixtures("release_core")
def test_init_does_not_claim_that_a_manifest_draft_left_nothing_out(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    """The manifests name no unread file, so an empty list would be a false answer (Q20)."""
    files = {
        "pyproject.toml": PYTHON["pyproject.toml"],
        **{f"{name}/__init__.py": "" for name in ("src/x", "src/x/a", "y")},
    }
    root = _project(tmp_path / "shop", files)
    code, document = run("init", "--root", str(root), "--out", str(tmp_path / "json"))
    assert code == 0 and document["left_out"] is None, document
    capsys.readouterr()
    assert core_only.run(["init", "--root", str(root), "--out", str(tmp_path / "text")]) == 0
    assert "Not checked: folders that the verdict does not read" in capsys.readouterr().out


def test_file_scope_comes_from_the_collector_even_when_the_path_suggests_otherwise() -> None:
    with sqlite3.connect(":memory:") as db:
        db.executescript(
            """
            CREATE TABLE element(id, parent, kind, name, path, language, part, is_test);
            CREATE TABLE relation(source, target);
            INSERT INTO element VALUES
              ('a', NULL, 'module', 'keep', 'src/main/java/__tests__/A.java', 'java', '.', 0),
              ('b', NULL, 'module', 'omit', 'extra/main.rs', 'rust', '.', 1),
              ('c', 'b', 'function', 'child', NULL, 'rust', '.', NULL),
              ('d', NULL, 'module', 'unknown', 'src/lib.rs', 'rust', '.', NULL);
            INSERT INTO relation VALUES ('a', 'c');
            """
        )
        modules = read_measured_modules(db)
        assert [m.name for m in verdict_modules(modules)] == ["keep"]
        assert hide_test_paths(db) == 1
        assert set(db.execute("SELECT name FROM element")) == {("keep",), ("unknown",)}
        assert not db.execute("SELECT * FROM relation").fetchall()
