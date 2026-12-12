# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check the declaration provider of a TypeScript project (AD-3420) with its own compiler."""

import json
import os
import shutil
import subprocess
from pathlib import Path

import pytest

ROOT = Path(__file__).parents[1]
PROVIDER = ROOT / "src" / "native" / "typescript" / "provider" / "provider.cjs"
COMPILER = ROOT / "tools" / "browser-runtime" / "node_modules"

pytestmark = pytest.mark.skipif(
    shutil.which("node") is None or not (COMPILER / "typescript").is_dir(),
    reason="Install Node.js 22 and run `make browser-runtime-install`.",
)

TSCONFIG = json.dumps(
    {
        "compilerOptions": {
            "strict": True,
            "module": "ES2022",
            "target": "ES2022",
            "moduleResolution": "bundler",
        },
        "include": ["src"],
    }
)


def provide(
    project: Path,
    files: dict[str, str | bytes],
    *,
    toolchain: bool = True,
    tsconfig: str | None = TSCONFIG,
    node_path: str = "",
    preload: Path | None = None,
) -> dict:
    """Write a project, run the provider on it, and return its document."""
    if tsconfig is not None:
        (project / "tsconfig.json").write_text(tsconfig, encoding="utf-8")
    for name, text in files.items():
        (project / "src" / name).parent.mkdir(parents=True, exist_ok=True)
        (project / "src" / name).write_bytes(
            text if isinstance(text, bytes) else text.encode("utf-8")
        )
    # The compiler of a project stands in its `node_modules`: the tests link the one of the repo.
    modules = project / "node_modules"
    if toolchain and not modules.exists():
        modules.mkdir()
        (modules / "typescript").symlink_to(COMPILER / "typescript")
    environment = {**os.environ, "NODE_PATH": node_path}
    done = subprocess.run(
        [
            "node", *(["--require", str(preload)] if preload else []), str(PROVIDER),
            "--tsconfig", str(project / "tsconfig.json"), "--root", str(project),
        ],  # fmt: skip
        capture_output=True, text=True, check=True, env=environment, timeout=60,
    )  # fmt: skip
    return json.loads(done.stdout)


def symbols(document: dict) -> dict[str, dict]:
    return {record["name"]: record for record in document["symbols"]}


MODEL = """\
export interface Item { id: string; parent?: string | null; }
export interface Page { items: Item[]; next: string | null; total?: number; }
"""
API = """\
import type { Page, Item } from "./model.js";
export async function fetchPage(
  parent: string, cursor: string | null, limit: number,
): Promise<Page> {
  return { items: [], next: cursor };
}
function hidden(value: number): number { return value; }
export const arrow = (item: Item): string => item.id;
export function inferred(value: number) { return { total: value }; }
export function generic<T>(value: T): T { return value; }
export function shadow<Item>(value: Item): Item { return value; }
"""


def test_an_exported_operation_has_its_written_signature_and_linked_types(tmp_path: Path) -> None:
    document = provide(tmp_path, {"model.ts": MODEL, "api.ts": API})
    assert document["provider"]["typescript"] and document["provider"]["tsconfig_sha256"]
    page = symbols(document)["fetchPage"]
    assert [p["name"] for p in page["parameters"]] == ["parent", "cursor", "limit"]
    assert page["parameters"][1]["shape"]["shape"] == "union"
    returns = page["returns"]["shape"]
    assert returns["head"]["binding"]["binding"] == "builtin"
    target = returns["args"][0]["binding"]
    assert target["binding"] == "defined" and target["definition"]["file"] == "src/model.ts"
    fields = {field["name"]: field for field in symbols(document)["Page"]["fields"]}
    assert fields["next"]["shape"]["shape"] == "union" and not fields["next"]["optional"]
    assert fields["total"]["optional"] and fields["total"]["written"] == "number"
    assert fields["items"]["shape"]["args"][0]["binding"]["definition"]["line"] == 1


def test_a_declaration_that_is_not_exported_has_no_record(tmp_path: Path) -> None:
    document = provide(tmp_path, {"model.ts": MODEL, "api.ts": API})
    assert "hidden" not in symbols(document)
    (tmp_path / "again").mkdir()
    changed = {"api.ts": API.replace("function hidden", "export function hidden")}
    exported = provide(tmp_path / "again", changed)
    assert "hidden" in symbols(exported)


def test_a_type_parameter_that_shadows_an_exported_type_is_not_linked(tmp_path: Path) -> None:
    document = provide(tmp_path, {"model.ts": MODEL, "api.ts": API})
    binding = symbols(document)["shadow"]["parameters"][0]["shape"]["binding"]
    assert binding == {"binding": "unproven", "cause": "generic_parameter"}


def test_an_inferred_return_type_is_recorded_apart_from_a_written_one(tmp_path: Path) -> None:
    document = provide(tmp_path, {"model.ts": MODEL, "api.ts": API})
    written = symbols(document)["fetchPage"]["returns"]
    inferred = symbols(document)["inferred"]["returns"]
    assert written["written"] == "Promise<Page>" and written["inferred"] is None
    assert inferred["written"] is None and inferred["shape"] is None
    assert inferred["inferred"] == "{ total: number; }"


def test_a_re_export_names_the_origin_and_a_rename_keeps_both_names(tmp_path: Path) -> None:
    files = {
        "model.ts": MODEL,
        "api.ts": API,
        "index.ts": 'export { fetchPage as load } from "./api.js";\nexport * from "./model.js";\n',
    }
    document = provide(tmp_path, files)
    renamed = next(
        r for r in document["symbols"] if r["module"] == "src/index.ts" and r["name"] == "load"
    )
    assert renamed["alias"] and renamed["declared_name"] == "fetchPage"
    assert renamed["declaration"]["file"] == "src/api.ts"


def test_an_unresolved_type_stays_unresolved_and_the_gap_is_visible(tmp_path: Path) -> None:
    files = {
        "api.ts": (
            'import type { Thing } from "missing-package";\n'
            "export function use(value: Thing): Thing { return value; }\n"
        )
    }
    document = provide(tmp_path, files)
    binding = symbols(document)["use"]["parameters"][0]["shape"]["binding"]
    assert binding["binding"] == "unproven"
    assert "defined" not in json.dumps(binding)
    assert any(gap["cause"] == "module_not_resolved" for gap in document["gaps"])


def test_a_missing_toolchain_reports_the_gap_and_states_no_symbol(tmp_path: Path) -> None:
    document = provide(tmp_path, {"api.ts": API}, toolchain=False)
    assert document["symbols"] == [] and document["provider"] is None
    assert [gap["cause"] for gap in document["gaps"]] == ["typescript_not_found"]


def test_a_document_larger_than_a_pipe_buffer_arrives_whole(tmp_path: Path) -> None:
    """A pipe takes the output in chunks: the process may not exit before the last chunk."""
    functions = "".join(
        f"export function f{i}(value: number): number {{ return value; }}\n" for i in range(900)
    )
    document = provide(tmp_path, {"many.ts": functions})
    assert len(json.dumps(document)) > 200_000
    assert len(document["symbols"]) == 900


def test_a_configuration_that_fails_to_load_is_a_gap(tmp_path: Path) -> None:
    broken = json.dumps({"extends": "./missing.json", "include": ["src"]})
    document = provide(tmp_path, {"a.ts": "export const a = 1;\n"}, tsconfig=broken)
    causes = [gap["cause"] for gap in document["gaps"]]
    assert "tsconfig_error" in causes, document["gaps"]
    # Facts of a run on fallback settings are not those of the project: none is published.
    assert document["symbols"] == [] and document["inputs"] == []
    # No input file is the same kind of failure.
    (tmp_path / "empty" / "src").mkdir(parents=True)
    empty = provide(tmp_path / "empty", {}, tsconfig=json.dumps({"include": ["nothing"]}))
    assert "tsconfig_error" in [gap["cause"] for gap in empty["gaps"]]
    # A loadable configuration states no such gap.
    (tmp_path / "clean").mkdir()
    clean = provide(tmp_path / "clean", {"a.ts": "export const a = 1;\n"})
    assert "tsconfig_error" not in [gap["cause"] for gap in clean["gaps"]]


def test_the_input_digest_is_the_digest_of_the_file_bytes_with_a_byte_order_mark(
    tmp_path: Path,
) -> None:
    import hashlib

    text = "\ufeffexport const a = 1;\n"
    document = provide(tmp_path, {"a.ts": text})
    (digest,) = [row["sha256"] for row in document["inputs"] if row["path"] == "src/a.ts"]
    assert digest == hashlib.sha256((tmp_path / "src" / "a.ts").read_bytes()).hexdigest()
    assert (tmp_path / "src" / "a.ts").read_bytes().startswith(b"\xef\xbb\xbf")


def test_a_re_exported_overload_set_is_one_alias_record(tmp_path: Path) -> None:
    files = {
        "impl.ts": (
            "export function f(a: string): void;\n"
            "export function f(a: number): void;\n"
            "export function f(a: unknown): void {}\n"
        ),
        "index.ts": 'export { f as g } from "./impl.js";\n',
    }
    document = provide(tmp_path, files)
    aliases = [r for r in document["symbols"] if r["name"] == "g"]
    assert len(aliases) == 1 and aliases[0]["alias"] is True, aliases
    # The public surface is the two overload signatures, not the implementation with a body.
    overloads = [r for r in document["symbols"] if r["name"] == "f"]
    assert [r["declaration"]["line"] for r in overloads] == [1, 2], overloads
    # The alias names the first overload only: a named gap says so.
    assert "alias_overloads_not_carried" in [gap["cause"] for gap in document["gaps"]]


def test_the_digest_is_taken_from_the_bytes_that_the_compiler_read(tmp_path: Path) -> None:
    import hashlib

    original = "export const a = 1;\n"
    target = tmp_path / "src" / "a.ts"
    # A preload that changes the file right after the first read of it: a second read by the
    # provider would hash the new bytes while the compiler parsed the old ones.
    preload = tmp_path / "preload.cjs"
    preload.write_text(
        """
const fs = require("fs");
const read = fs.readFileSync;
let changed = false;
fs.readFileSync = function (file, ...rest) {
  const result = read.call(this, file, ...rest);
  if (!changed && String(file).endsWith("src/a.ts")) {
    changed = true;
    fs.writeFileSync(file, "export const a = 2;\\n");
  }
  return result;
};
""",
        encoding="utf-8",
    )
    document = provide(tmp_path, {"a.ts": original}, preload=preload)
    (digest,) = [row["sha256"] for row in document["inputs"] if row["path"] == "src/a.ts"]
    assert target.read_text(encoding="utf-8") != original  # the file did change during the run
    assert digest == hashlib.sha256(original.encode()).hexdigest()


def test_a_missing_tsconfig_is_tsconfig_unreadable_and_not_a_failed_run(tmp_path: Path) -> None:
    document = provide(tmp_path, {"a.ts": "export const a = 1;\n"}, tsconfig=None)
    assert [gap["cause"] for gap in document["gaps"]] == ["tsconfig_unreadable"], document["gaps"]
    assert document["symbols"] == []


def test_a_compiler_that_only_a_global_folder_holds_is_not_the_compiler_of_the_project(
    tmp_path: Path,
) -> None:
    # `NODE_PATH` is a global search folder of Node: the snapshot key never sees what it holds.
    document = provide(
        tmp_path, {"a.ts": "export const a = 1;\n"}, toolchain=False, node_path=str(COMPILER)
    )
    assert [gap["cause"] for gap in document["gaps"]] == ["typescript_not_found"]
    assert document["symbols"] == []


def test_a_utf_16_file_is_read_as_the_compiler_reads_it_and_digested_as_bytes(
    tmp_path: Path,
) -> None:
    import hashlib

    source = "export function f(x: string): string { return x; }\n"
    for name, bom, codec in (
        ("be.ts", b"\xfe\xff", "utf-16-be"),
        ("le.ts", b"\xff\xfe", "utf-16-le"),
    ):
        raw = bom + source.encode(codec)
        project = tmp_path / codec
        project.mkdir()
        document = provide(project, {name: raw})
        assert "f" in {record["name"] for record in document["symbols"]}, codec
        (digest,) = [row["sha256"] for row in document["inputs"] if row["path"] == f"src/{name}"]
        assert digest == hashlib.sha256(raw).hexdigest(), codec


def test_a_reexport_measures_its_local_declaration_file_without_publishing_it(
    tmp_path: Path,
) -> None:
    import hashlib

    source = "export interface Order { id: string; }\n"
    document = provide(
        tmp_path,
        {"api.ts": 'export type { Order } from "./order.js";\n', "order.d.ts": source},
    )
    (alias,) = document["symbols"]
    assert alias["alias_site"]["file"] == "src/api.ts"
    assert alias["fields"][0]["declaration"]["file"] == "src/order.d.ts"
    assert {
        "path": "src/order.d.ts",
        "sha256": hashlib.sha256(source.encode()).hexdigest(),
    } in document["inputs"]
