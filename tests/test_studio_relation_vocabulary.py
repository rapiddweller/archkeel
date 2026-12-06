# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Studio's closed relation kinds and resolutions equal the values that the publisher writes.

The publisher lists are read from the source files that write them. The test holds no list.
Python is read with `ast`, TypeScript with the compiler API. No Rust parser is installed, so
Rust is read as tokens: comments are dropped, and normal, raw and character literals are told
apart. No spelling of a quote hides a value.
"""

import ast
from pathlib import Path

import pytest
from ts_runner import read_syntax, toolchain_missing

ROOT = Path(__file__).resolve().parents[1]
pytestmark = pytest.mark.skipif(toolchain_missing() is not None, reason=toolchain_missing() or "")


def _text(path: str) -> str:
    return (ROOT / path).read_text(encoding="utf-8")


def _str(node: ast.expr | None) -> str | None:
    return node.value if isinstance(node, ast.Constant) and isinstance(node.value, str) else None


def python_kinds(source: str) -> set[str]:
    """The kind of each section tuple (section, kind, scope, rows), and the inferred receiver."""
    kinds: set[str] = set()
    for node in ast.walk(ast.parse(source)):
        if isinstance(node, ast.Tuple) and len(node.elts) == 4:
            section, kind, scope = (_str(item) for item in node.elts[:3])
            if (
                section
                and kind
                and (
                    scope or (isinstance(node.elts[2], ast.Constant) and node.elts[2].value is None)
                )
            ):
                kinds.add(kind)
        if isinstance(node, ast.Assign) and any(
            isinstance(t, ast.Name) and t.id == "relation_kind" for t in node.targets
        ):
            if (value := _str(node.value)) is not None:
                kinds.add(value)
    return kinds


def python_resolutions(records: str, queries: str) -> set[str]:
    """The `"resolution"` entries of a dict, and the default of `row.get("resolution", d)`."""
    found: set[str] = set()
    for node in ast.walk(ast.parse(records)):
        if isinstance(node, ast.Dict):
            for key, value in zip(node.keys, node.values, strict=True):
                if _str(key) == "resolution" and (text := _str(value)) is not None:
                    found.add(text)
    for node in ast.walk(ast.parse(queries)):
        if (
            isinstance(node, ast.Call)
            and isinstance(node.func, ast.Attribute)
            and node.func.attr == "get"
            and len(node.args) == 2
            and _str(node.args[0]) == "resolution"
            and (text := _str(node.args[1])) is not None
        ):
            found.add(text)
    return found


Token = tuple[str, str]


def rust_tokens(source: str) -> list[Token]:
    """Rust source as ("str", value), ("id", name) and ("p", char) tokens, without comments."""
    tokens: list[Token] = []
    i, n = 0, len(source)
    while i < n:
        c = source[i]
        if source.startswith("//", i):
            end = source.find("\n", i)
            i = n if end < 0 else end
        elif source.startswith("/*", i):
            depth = 0
            while i < n:
                if source.startswith("/*", i):
                    depth, i = depth + 1, i + 2
                elif source.startswith("*/", i):
                    depth, i = depth - 1, i + 2
                    if depth == 0:
                        break
                else:
                    i += 1
        elif c in "rb" and _raw_start(source, i) is not None:
            hashes, begin = _raw_start(source, i) or (0, i)
            end = source.index('"' + "#" * hashes, begin)
            tokens.append(("str", source[begin:end]))
            i = end + 1 + hashes
        elif c == '"' or (c == "b" and source.startswith('b"', i)):
            i += 1 if c == '"' else 2
            value = []
            while source[i] != '"':
                if source[i] == "\\":
                    i += 1
                value.append(source[i])
                i += 1
            tokens.append(("str", "".join(value)))
            i += 1
        elif c == "'":
            # A char literal closes after one character or escape. A lifetime has no closing quote.
            close = source.find("'", i + 2 + (source[i + 1] == "\\"))
            if source[i + 1] == "\\" or (close == i + 2):
                i = source.index("'", i + 2 + (source[i + 1] == "\\")) + 1
            else:
                i += 1
        elif c.isalnum() or c == "_":
            j = i
            while j < n and (source[j].isalnum() or source[j] == "_"):
                j += 1
            tokens.append(("id", source[i:j]))
            i = j
        else:
            if not c.isspace():
                tokens.append(("p", c))
            i += 1
    return tokens


def _raw_start(source: str, i: int) -> tuple[int, int] | None:
    """The hash count and the first content index of a raw string that starts at `i`, or None."""
    j = i + 1 if source[i] == "r" else i + 2 if source.startswith("br", i) else -1
    if j < 0:
        return None
    hashes = 0
    while j < len(source) and source[j] == "#":
        hashes, j = hashes + 1, j + 1
    return (hashes, j + 1) if j < len(source) and source[j] == '"' else None


def _block(tokens: list[Token], head: list[Token]) -> list[Token]:
    """The tokens inside the braces that follow the first occurrence of the `head` tokens."""
    for start in range(len(tokens) - len(head)):
        if tokens[start : start + len(head)] == head:
            depth = 0
            inside: list[Token] = []
            for token in tokens[start + len(head) :]:
                if token == ("p", "{"):
                    depth += 1
                    if depth == 1:
                        continue
                if token == ("p", "}"):
                    depth -= 1
                    if depth == 0:
                        return inside
                inside.append(token)
    raise AssertionError(f"no block after {[t[1] for t in head]}")


def rust_status(vocab: str) -> set[str]:
    """`Name = "value"` inside `enum Status { ... }`."""
    block = _block(rust_tokens(vocab), [("id", "enum"), ("id", "Status")])
    return {
        block[k + 2][1]
        for k in range(len(block) - 2)
        if block[k + 1] == ("p", "=") and block[k + 2][0] == "str"
    }


IMPORT_MATCH = [
    (("id" if w.isalpha() else "p"), w)
    for w in ("let", "(", "resolution", ",", "target", ",", "reason", ")", "=", "match", "target")
]


def rust_import_resolutions(explorer: str) -> set[str]:
    """The first string of each arm `=> ("<resolution>", ...)` of the import record match."""
    block = _block(rust_tokens(explorer), IMPORT_MATCH)
    return {
        block[k + 3][1]
        for k in range(len(block) - 3)
        if block[k] == ("p", "=")
        and block[k + 1] == ("p", ">")
        and block[k + 2] == ("p", "(")
        and block[k + 3][0] == "str"
    }


def publisher_kinds() -> set[str]:
    return python_kinds(_text("src/archkeel/explorer_queries.py"))


def publisher_resolutions() -> set[str]:
    return (
        rust_status(_text("native/facts/src/vocab.rs"))
        | rust_import_resolutions(_text("native/report/src/explorer.rs"))
        | python_resolutions(
            _text("src/archkeel/explorer_records.py"), _text("src/archkeel/explorer_queries.py")
        )
    )


def studio_values(type_name: str, record_name: str, work: Path) -> tuple[set[str], set[str]]:
    """The union in `studio-model.ts` and the record in `studio-api-source.ts`."""
    sides = []
    for command, file, name in (
        ("union", "studio/src/studio-model.ts", type_name),
        ("record", "studio/src/studio-api-source.ts", record_name),
    ):
        result = read_syntax(command, ROOT / file, work, name)
        assert result["unreadable"] == 0, f"{file}: {name} cannot be read"
        names = result["names"]
        assert isinstance(names, list)
        sides.append({str(item) for item in names})
    return sides[0], sides[1]


def differences(publisher: set[str], studio: set[str]) -> tuple[set[str], set[str]]:
    """Values that Studio refuses but the publisher writes, and the reverse."""
    return publisher - studio, studio - publisher


def test_studio_relation_kinds_equal_the_publisher_kinds(tmp_path: Path) -> None:
    union, record = studio_values("RelationKind", "relationKinds", tmp_path)
    assert union == record
    assert len(publisher_kinds()) >= 6
    assert differences(publisher_kinds(), union) == (set(), set())


def test_studio_resolutions_equal_the_publisher_resolutions(tmp_path: Path) -> None:
    union, record = studio_values("Resolution", "resolutions", tmp_path)
    assert union == record
    assert len(publisher_resolutions()) >= 10
    assert differences(publisher_resolutions(), union) == (set(), set())


def test_a_value_on_one_side_only_fails(tmp_path: Path) -> None:
    kinds, _ = studio_values("RelationKind", "relationKinds", tmp_path)
    assert differences(publisher_kinds() | {"reexport"}, kinds) == ({"reexport"}, set())
    assert differences(publisher_kinds(), kinds | {"calls"}) == (set(), {"calls"})
    values, _ = studio_values("Resolution", "resolutions", tmp_path)
    assert differences(publisher_resolutions() | {"maybe"}, values) == ({"maybe"}, set())
    assert differences(publisher_resolutions() - {"decided"}, values) == (set(), {"decided"})


@pytest.mark.parametrize("quote", ["'", '"'], ids=["single quote", "double quote"])
def test_a_python_value_is_found_in_any_quote_style(quote: str) -> None:
    q = quote
    table = f"TABLE = [({q}x{q}, {q}bogus{q}, {q}module{q}, ()), ({q}y{q}, {q}other{q}, None, ())]"
    assert python_kinds(table) == {"bogus", "other"}
    assert python_kinds(f"relation_kind = {quote}inferred{quote}") == {"inferred"}
    assert python_resolutions(
        f"R = {{{quote}resolution{quote}: {quote}local{quote}}}",
        f"row.get({quote}resolution{quote}, {quote}d{quote})",
    ) == {"local", "d"}


def test_rust_values_are_read_as_tokens_not_as_text() -> None:
    source = """
    closed! { pub enum Status {
        /// Doc "quoted" text
        A = "a",
        // Stale = "commented",
        /* Gone = "block", */
        B = r#"b"#,
        C = "c\\"d",
    } }
    """
    assert rust_status(source) == {"a", "b", 'c"d'}
    arms = """let (resolution, target, reason) = match target {
        Some(T::A) => ("local", x, None), Some(T::B) => (r"raw", y, None), None => ('c', 1) }"""
    assert rust_import_resolutions(arms) == {"local", "raw"}
