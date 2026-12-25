# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A search for a name in code that was not analyzed says so and names the place (#3123)."""

import json
from contextlib import ExitStack
from pathlib import Path

import pytest
from corpus_support import commit_tree

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.explorer.code.operations import open_code_tools
from archkeel.explorer.records.rows import record_object, row_iter, strings
from archkeel.explorer.source import collection_gaps, files

NOTE = "name_in_code_with_gaps"
LAST_PART = "last_part_in_code_with_gaps"
JVM = '[scan]\nlanguage = "{}"\nroots = ["src"]\nnamespace = "p"\n'
# The config files, the broken file and its text. Line 3 has the only `Lost`.
BROKEN = {
    "python": (
        {"archkeel.toml": '[scan]\nroots = ["src"]\nnamespace = "p"\n', "src/p/__init__.py": ""},
        "src/p/a.py",
        "def good(): pass\n\nclass Lost(\n    def inner(self): pass\n",
    ),
    "java": (
        {"archkeel.toml": JVM.format("java"), "src/p/B.java": "package p;\nclass B {}\n"},
        "src/p/A.java",
        "package p;\nclass Good {}\nclass Lost {\n  void inner( {\n",
    ),
    "kotlin": (
        {"archkeel.toml": JVM.format("kotlin"), "src/p/B.kt": "package p\nclass B\n"},
        "src/p/A.kt",
        "package p\n\nclass Lost { fun inner( {\n",
    ),
    "typescript": (
        {
            "tsconfig.json": '{"compilerOptions": {"strict": true}, "include": ["src"]}',
            "package.json": '{"name": "p"}',
        },
        "src/a.ts",
        "export function good() {}\n\nexport clas Lost {}\n",
    ),
    "rust": (
        {"Cargo.toml": '[package]\nname = "p"\nversion = "0.1.0"\nedition = "2021"\n'},
        "src/lib.rs",
        "pub fn good() {}\n\nbitflags! { pub struct Lost: u32 {} }\n",
    ),
    "dart": (
        {
            "pubspec.yaml": "name: p\nenvironment:\n  sdk: ^3.0.0\n",
            "lib/b.dart": "class B {}\n",
        },
        "lib/a.dart",
        "class Good {}\n\nclass Lost { void inner( {\n",
    ),
}


def project(root: Path, language: str) -> tuple[Path, str]:
    config, broken, text = BROKEN[language]
    for name, content in {**config, broken: text}.items():
        (root / name).parent.mkdir(parents=True, exist_ok=True)
        (root / name).write_text(content, encoding="utf-8")
    contract = {
        "schema": "archkeel-contract-6",
        "id": "p",
        "decided_by": "architect",
        "responsibilities": ["Hold one broken file."],
        "rules": [],
    }
    (root / ".archkeel.json").write_text(json.dumps(contract), encoding="utf-8")
    commit_tree(root)
    return root, broken


def search(core: Path, root: Path, text: str, **args: str) -> dict[str, object]:
    with ExitStack() as lease:
        tools = open_code_tools(ProjectRoot.of(root, None), core, False, None, lease)
        return tools.code_search(text, answer="complete", **args)


def places(answer: dict[str, object]) -> list[object]:
    shown = record_object(answer["coverage"]).get("collection_gaps", [])
    return [gap.get("name_at") for gap in row_iter(shown)]


@pytest.fixture(autouse=True)
def cache(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))


@pytest.mark.parametrize("language", sorted(BROKEN))
def test_a_missing_name_shows_the_unanalyzed_place(
    release_core: Path, tmp_path: Path, language: str
) -> None:
    root, broken = project(tmp_path / "p", language)
    answer = search(release_core, root, "Lost")
    assert NOTE in answer["gaps"], answer
    assert places(answer)[0] == f"{broken}:3"
    # Part of a word is not the name.
    assert NOTE not in search(release_core, root, "Los")["gaps"]


@pytest.mark.parametrize(
    ("line", "name", "hit"),
    [
        ("“Lost”", "Lost", True),
        ("…Lost—x", "Lost", True),
        ("x_Lost $Lost 9Lost Lost_ Lost$ Lost9", "Lost", False),
        ("xLost.Lost(", "Lost", True),
        ("Größe", "Größe", True),
        ("Größe", "Gr", False),
        ("Größe", "e", False),
        ("Gro\u0308sse", "Gro", False),
        ("ÄLost", "Lost", False),
        ("Lost名", "Lost", False),
    ],
)
def test_only_a_letter_beside_a_name_makes_it_part_of_a_word(
    line: str, name: str, hit: bool
) -> None:
    word = collection_gaps._word(name)
    text = f"\n{line}\n".encode()
    assert collection_gaps._hit_lines(text, word) == ([2] if hit else [])
    # Text that does not decode must not raise.
    collection_gaps._hit_lines(b"\xff" + name.encode() + b"\xe2\x80", word)


def test_a_dollar_sign_belongs_to_the_name(release_core: Path, tmp_path: Path) -> None:
    root, broken = project(tmp_path / "p", "java")
    text = "package p;\nclass Good {\n  void $dollar( {\n"
    (root / broken).write_text(text, encoding="utf-8")
    assert NOTE not in search(release_core, root, "dollar")["gaps"]
    assert NOTE in search(release_core, root, "$dollar")["gaps"]


def test_the_gap_of_an_unread_python_file_names_the_error_line(
    release_core: Path, tmp_path: Path
) -> None:
    root, _ = project(tmp_path / "p", "python")
    coverage = record_object(search(release_core, root, "Lost")["coverage"])
    reason = str(next(iter(row_iter(coverage["collection_gaps"])))["reason"])
    assert "src/p/a.py:3 " in reason


QUALIFIED = {
    "kotlin": ("TypeSpec.Builder", "package p\n\nclass TypeSpec {\n  class Builder( {\n", 4),
    "python": ("Outer.Inner", "x = 1\nclass Outer:\n    class Inner(\n        pass\n", 3),
}


@pytest.mark.parametrize("language", sorted(QUALIFIED))
def test_a_missing_qualified_name_shows_the_place_of_its_last_part(
    release_core: Path, tmp_path: Path, language: str
) -> None:
    name, text, line = QUALIFIED[language]
    root, broken = project(tmp_path / "p", language)
    (root / broken).write_text(text, encoding="utf-8")
    answer = search(release_core, root, name)
    coverage = record_object(answer["coverage"])
    first = next(iter(row_iter(coverage["collection_gaps"])))
    assert first.get("last_part_at") == f"{broken}:{line}", answer
    assert coverage["last_part"] == name.split(".")[1]
    # The answer does not say that the whole name was found.
    assert LAST_PART in answer["gaps"] and NOTE not in answer["gaps"]
    assert "name_at" not in first and "collection_gaps_with_name" not in coverage


def test_a_place_with_all_parts_comes_before_a_common_last_part(
    release_core: Path, tmp_path: Path
) -> None:
    root, _ = project(tmp_path / "p", "python")
    for at in range(40):
        (root / f"src/p/b{at:02}.py").write_text("def run(\n" + "\n" * at, encoding="utf-8")
    (root / "src/p/z.py").write_text("class Order:\n  def run(\n", encoding="utf-8")
    answer = search(release_core, root, "Order.run")
    coverage = record_object(answer["coverage"])
    shown = list(row_iter(coverage["collection_gaps"]))
    assert shown[0]["last_part_at"] == "src/p/z.py:2"
    assert len(json.dumps(shown)) <= 2048 + 2
    assert coverage["collection_gaps_with_last_part"] == 41 > len(shown)


def test_a_qualified_name_as_written_or_indexed_needs_no_last_part(
    release_core: Path, tmp_path: Path
) -> None:
    root, broken = project(tmp_path / "p", "python")
    text = "Outer.Inner(\nclass Inner(\n"
    (root / broken).write_text(text, encoding="utf-8")
    written = search(release_core, root, "Outer.Inner")
    assert NOTE in written["gaps"] and LAST_PART not in written["gaps"]
    assert places(written)[0] == f"{broken}:1"
    good = "class Outer:\n    class Inner:\n        pass\n"
    (root / "src/p/good.py").write_text(good, encoding="utf-8")
    indexed = search(release_core, root, "Outer.Inner")
    assert not {NOTE, LAST_PART} & set(strings(indexed, "gaps"))


def test_a_full_name_in_analyzed_text_does_not_stop_the_last_part(
    release_core: Path, tmp_path: Path
) -> None:
    root, broken = project(tmp_path / "p", "kotlin")
    text = "// See Outer.Inner\npackage p\n\nclass Outer {\n  class Inner( {\n"
    (root / broken).write_text(text, encoding="utf-8")
    answer = search(release_core, root, "Outer.Inner")
    assert LAST_PART in answer["gaps"] and NOTE not in answer["gaps"], answer
    first = next(iter(row_iter(record_object(answer["coverage"])["collection_gaps"])))
    assert first["last_part_at"] == f"{broken}:5"


def test_an_indexed_name_keeps_the_answer(release_core: Path, tmp_path: Path) -> None:
    root, broken = project(tmp_path / "p", "java")
    (root / broken).write_text(
        "package p;\nclass Good {}\nclass Lost {\n  Good good( {\n", encoding="utf-8"
    )
    answer = search(release_core, root, "Good")
    assert [item["name"] for item in row_iter(answer["items"])] == ["p.p.A.Good"]
    assert NOTE not in answer["gaps"]
    assert set(places(answer)) == {None}
    # The other file does not define it, and its own gaps say nothing.
    other = search(release_core, root, "Good", file="src/p/B.java")
    assert NOTE not in other["gaps"]


@pytest.mark.parametrize(
    "code",
    [
        "bitflags! { pub struct Lost: u32 { const A = 1; } }",
        "thread_local! { static Lost: u32 = 1; }",
        "fn f() { mystery! { struct Lost; } }",
        "#[foo::gen(Lost)] pub struct A;",
    ],
)
def test_the_input_of_an_unread_rust_macro_gives_a_hint(
    release_core: Path, tmp_path: Path, code: str
) -> None:
    root, broken = project(tmp_path / "p", "rust")
    (root / broken).write_text(f"pub fn good() {{}}\n\n{code}\n", encoding="utf-8")
    answer = search(release_core, root, "Lost")
    assert NOTE in answer["gaps"], answer
    assert places(answer)[0] == f"{broken}:3"


def test_a_dart_syntax_error_hides_the_whole_file(release_core: Path, tmp_path: Path) -> None:
    root, broken = project(tmp_path / "p", "dart")
    (root / broken).write_text("class Lost {}\n\nclass Good {\n  void f( {\n", encoding="utf-8")
    answer = search(release_core, root, "Lost")
    assert NOTE in answer["gaps"], answer
    assert places(answer)[0] == f"{broken}:1"


@pytest.mark.parametrize(
    ("language", "text", "place"),
    [
        ("typescript", 'import { Lost } from "nowhere";\nLost();\n', None),
        ("java", "package p;\nimport static q.Lost.*;\nclass A {}\n", 2),
        ("java", "package p;\n// \\u000a class Lost {}\nclass A {}\n", 2),
        ("dart", "import 'nope.dart' show Lost;\nclass A {}\n", 1),
    ],
)
def test_the_gap_of_a_dependency_gives_a_hint_only_if_it_can_hide_code(
    release_core: Path, tmp_path: Path, language: str, text: str, place: int | None
) -> None:
    root, broken = project(tmp_path / "p", language)
    (root / broken).write_text(text, encoding="utf-8")
    answer = search(release_core, root, "Lost")
    assert record_object(answer["coverage"])["collection_gaps_total"]
    assert (NOTE in answer["gaps"]) == (place is not None), answer
    assert places(answer)[0] == (f"{broken}:{place}" if place else None)


def test_the_outline_of_a_file_shows_its_own_gaps_first(release_core: Path, tmp_path: Path) -> None:
    root, _ = project(tmp_path / "p", "java")
    lines = "".join(f"  void m{at}( {{\n" for at in range(60))
    (root / "src/p/A.java").write_text(f"package p;\nclass A {{\n{lines}", encoding="utf-8")
    (root / "src/p/Z.java").write_text("package p;\nclass Z {\n  void z( {\n", encoding="utf-8")
    shown = record_object(search(release_core, root, "", file="src/p/Z.java")["coverage"])
    first = next(iter(row_iter(shown["collection_gaps"])))
    assert "Z.java" in str(first["reason"]), shown


def test_a_search_without_a_name_and_a_file_reports_no_file_limit(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root, _ = project(tmp_path / "p", "java")
    monkeypatch.setattr(collection_gaps, "_READ_FILES", 0)
    assert "gap_files_not_searched" in search(release_core, root, "Lost")["gaps"]
    answer = search(release_core, root, "")
    assert "gap_files_not_searched" not in answer["gaps"]
    assert "gap_files_not_searched" not in record_object(answer["coverage"])
    assert record_object(answer["coverage"])["collection_gaps"]


def test_the_byte_limits_state_what_is_left_out(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root, _ = project(tmp_path / "p", "java")
    for at in range(40):
        text = "package p;\nclass Lost {\n  void inner( {\n"
        (root / f"src/p/N{at}.java").write_text(text, encoding="utf-8")
    coverage = record_object(search(release_core, root, "inner")["coverage"])
    shown = list(row_iter(coverage["collection_gaps"]))
    assert len(json.dumps(shown)) <= 2048 + 2
    assert int(str(coverage["collection_gaps_with_name"])) >= 41 > len(shown)
    monkeypatch.setattr(collection_gaps, "_READ_BYTES", 100)
    answer = search(release_core, root, "inner")
    assert "gap_files_not_searched" in answer["gaps"]
    assert int(str(record_object(answer["coverage"])["gap_files_not_searched"])) >= 38


def test_a_file_that_changed_after_the_scan_gives_no_hit(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root, broken = project(tmp_path / "p", "java")
    read = files.source_path

    def edited(base: Path, name: str) -> Path:
        path = read(base, name)
        path.write_text("class Lost {} // edited during the search\n", encoding="utf-8")
        return path

    monkeypatch.setattr(files, "source_path", edited)
    with pytest.raises(ValueError, match="source changed since scan"):
        search(release_core, root, "Lost")
    assert (root / broken).read_text(encoding="utf-8").endswith("search\n")


def test_the_file_limit_keeps_the_longest_gap_and_counts_the_rest(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root, _ = project(tmp_path / "p", "java")
    for name in ("C", "D"):
        text = f"package p;\nimport static q.Lost.*;\nclass {name} {{}}\n"
        (root / f"src/p/{name}.java").write_text(text, encoding="utf-8")
    everything = search(release_core, root, "Lost")
    assert "gap_files_not_searched" not in everything["gaps"]
    assert {"src/p/A.java:3", "src/p/C.java:2", "src/p/D.java:2"} == set(places(everything))
    monkeypatch.setattr(collection_gaps, "_READ_FILES", 1)
    answer = search(release_core, root, "Lost")
    assert set(places(answer)) == {"src/p/A.java:3"}
    assert "gap_files_not_searched" in answer["gaps"]
    assert record_object(answer["coverage"])["gap_files_not_searched"] == 2
