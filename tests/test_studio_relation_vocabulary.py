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
from ts_runner import read_syntax

ROOT = Path(__file__).resolve().parents[1]


def _text(path: str) -> str:
    return (ROOT / path).read_text(encoding="utf-8")


def _str(node: ast.expr | None) -> str | None:
    return node.value if isinstance(node, ast.Constant) and isinstance(node.value, str) else None


class CannotRead(AssertionError):
    """A kind or resolution is not a plain literal. The test fails: it never skips such a form."""


# The only two non-literal forms in the real sources. Each passes on a value that another read
# covers: `kind` is a column of the table of sections, `data["status"]` is a Rust `Status` value.
PASS_THROUGH = {"relation_kind": "kind", "a resolution": 'data["status"]'}


def _literal(node: ast.expr | None, where: str) -> str | None:
    """The string of a literal, None for the one named pass-through form, else the test fails."""
    text = _str(node)
    if (
        text is None
        and node is not None
        and ast.unparse(node).replace("'", '"') == PASS_THROUGH.get(where)
    ):
        return None
    if text is None:
        raise CannotRead(f"cannot read this form of {where}: {ast.unparse(node) if node else '?'}")
    return text


def python_kinds(source: str) -> set[str]:
    """Read the closed relation kind vocabulary and reject unsupported literal forms."""
    kinds: set[str] = set()
    for node in ast.walk(ast.parse(source)):
        if isinstance(node, ast.ClassDef) and node.name == "RelationKind":
            for member in node.body:
                if isinstance(member, ast.Assign):
                    value = _str(member.value)
                    if value is None:
                        raise CannotRead("cannot read this form of a relation kind")
                    kinds.add(value)
        if isinstance(node, ast.Tuple) and len(node.elts) == 4 and _str(node.elts[0]) is not None:
            scope = node.elts[2]
            if _str(scope) is not None or (isinstance(scope, ast.Constant) and scope.value is None):
                if (kind := _literal(node.elts[1], "a relation kind")) is not None:
                    kinds.add(kind)
        if isinstance(node, ast.Assign) and any(
            isinstance(t, ast.Name) and t.id == "relation_kind" for t in node.targets
        ):
            if (
                isinstance(node.value, ast.Attribute)
                and ast.unparse(node.value.value) == "RelationKind"
            ):
                continue
            if (kind := _literal(node.value, "relation_kind")) is not None:
                kinds.add(kind)
    return kinds


def _call_resolution(tree: ast.AST) -> str:
    """Read the literal call fallback and confirm that the other branch forwards Rust status."""
    assignments = {
        node.targets[0].id: node.value
        for node in ast.walk(tree)
        if isinstance(node, ast.Assign)
        and len(node.targets) == 1
        and isinstance(node.targets[0], ast.Name)
    }
    fallback = assignments.get("resolution")
    status = assignments.get("status")
    if (
        isinstance(fallback, ast.IfExp)
        and isinstance(fallback.orelse, ast.Name)
        and fallback.orelse.id == "status"
        and _literal(status, "a resolution") is None
        and (value := _str(fallback.body)) is not None
    ):
        return value
    raise CannotRead("cannot read the call resolution fallback")


def python_resolutions(records: str, queries: str) -> set[str]:
    """The `"resolution"` entries of a dict, and the default of `row.get("resolution", d)`."""
    found: set[str] = set()
    record_tree = ast.parse(records)
    for node in ast.walk(record_tree):
        if isinstance(node, ast.Dict):
            for key, value in zip(node.keys, node.values, strict=True):
                if _str(key) == "resolution":
                    if isinstance(value, ast.Name) and value.id == "resolution":
                        found.add(_call_resolution(record_tree))
                    elif (text := _literal(value, "a resolution")) is not None:
                        found.add(text)
    for node in ast.walk(ast.parse(queries)):
        if (
            isinstance(node, ast.Call)
            and isinstance(node.func, ast.Attribute)
            and node.func.attr == "get"
            and len(node.args) == 2
            and _str(node.args[0]) == "resolution"
        ):
            if (text := _literal(node.args[1], "a resolution default")) is not None:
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


OPEN, CLOSE = "([{", ")]}"


def _top_level(block: list[Token]) -> list[int]:
    """The indexes of the tokens that sit at the depth of the block itself."""
    depth, found = 0, []
    for index, (kind, value) in enumerate(block):
        if kind == "p" and value in CLOSE:
            depth -= 1
        if depth == 0:
            found.append(index)
        if kind == "p" and value in OPEN:
            depth += 1
    return found


def rust_status(vocab: str) -> set[str]:
    """`Name = "value",` inside `enum Status { ... }`. Any other form after `=` fails."""
    block = _block(rust_tokens(vocab), [("id", "enum"), ("id", "Status")])
    values: set[str] = set()
    for k in _top_level(block):
        if block[k] != ("p", "="):
            continue
        after = block[k + 1 : k + 3]
        if len(after) < 1 or after[0][0] != "str" or (len(after) > 1 and after[1] != ("p", ",")):
            raise CannotRead(f"cannot read this form of a Status value: {block[k - 1 : k + 4]}")
        values.add(after[0][1])
    return values


IMPORT_MATCH = [
    (("id" if w.isalpha() else "p"), w)
    for w in ("let", "(", "resolution", ",", "target", ",", "reason", ")", "=", "match", "target")
]


def rust_import_resolutions(explorer: str) -> set[str]:
    """The first string of each arm `=> ("<resolution>", ...)`. An arm of another form fails."""
    block = _block(rust_tokens(explorer), IMPORT_MATCH)
    values: set[str] = set()
    for k in _top_level(block):
        if block[k] == ("p", "=") and block[k + 1 : k + 2] == [("p", ">")]:
            after = block[k + 2 : k + 4]
            if after[:1] != [("p", "(")] or len(after) < 2 or after[1][0] != "str":
                raise CannotRead(f"cannot read this form of an import arm: {block[k : k + 6]}")
            values.add(after[1][1])
    return values


def publisher_kinds() -> set[str]:
    return python_kinds(_text("src/archkeel/explorer/map/relation_publish.py"))


def publisher_resolutions() -> set[str]:
    return (
        rust_status(_text("src/engine/facts/src/vocab.rs"))
        | rust_import_resolutions(_text("src/engine/report/src/explorer.rs"))
        | python_resolutions(
            _text("src/archkeel/explorer/records/rows.py"),
            _text("src/archkeel/explorer/map/relation_publish.py"),
        )
    )


def studio_values(type_name: str, record_name: str) -> tuple[set[str], set[str]]:
    """The union in `studio-model.ts` and the record in `studio-api-source.ts`."""
    sides = []
    for command, file, name in (
        ("union", "src/studio/src/model/studio-model.ts", type_name),
        ("record", "src/studio/src/api/studio-api-source.ts", record_name),
    ):
        result = read_syntax(command, ROOT / file, name)
        assert result["unreadable"] == 0, f"{file}: {name} cannot be read"
        names = result["names"]
        assert isinstance(names, list)
        sides.append({str(item) for item in names})
    return sides[0], sides[1]


def differences(publisher: set[str], studio: set[str]) -> tuple[set[str], set[str]]:
    """Values that Studio refuses but the publisher writes, and the reverse."""
    return publisher - studio, studio - publisher


def test_studio_relation_kinds_equal_the_publisher_kinds() -> None:
    union, record = studio_values("RelationKind", "relationKinds")
    assert union == record
    assert len(publisher_kinds()) >= 6
    assert differences(publisher_kinds(), union) == (set(), set())


def test_studio_resolutions_equal_the_publisher_resolutions() -> None:
    union, record = studio_values("Resolution", "resolutions")
    assert union == record
    assert len(publisher_resolutions()) >= 10
    assert differences(publisher_resolutions(), union) == (set(), set())


def test_a_value_on_one_side_only_fails() -> None:
    kinds, _ = studio_values("RelationKind", "relationKinds")
    assert differences(publisher_kinds() | {"reexport"}, kinds) == ({"reexport"}, set())
    assert differences(publisher_kinds(), kinds | {"calls"}) == (set(), {"calls"})
    values, _ = studio_values("Resolution", "resolutions")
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
        Some(T::A) => ("local", x, None), Some(T::B) => (r"raw", y, None) }"""
    assert rust_import_resolutions(arms) == {"local", "raw"}


@pytest.mark.parametrize(
    "form",
    ['"re" + "export"', 'f"{name}"', "build()", "NAME"],
    ids=["expression", "f-string", "call", "name"],
)
def test_a_python_kind_or_resolution_that_is_not_a_literal_fails(form: str) -> None:
    with pytest.raises(CannotRead, match="cannot read this form"):
        python_kinds(f'TABLE = [("section", {form}, "module", ())]')
    with pytest.raises(CannotRead, match="cannot read this form"):
        python_kinds(f"relation_kind = {form}")
    with pytest.raises(CannotRead, match="cannot read this form"):
        python_resolutions(f'R = {{"resolution": {form}}}', "")
    with pytest.raises(CannotRead, match="cannot read this form"):
        python_resolutions("", f'row.get("resolution", {form})')


def test_a_rust_value_that_is_not_a_plain_literal_fails() -> None:
    status = 'closed! { pub enum Status { A = "a", B = concat!("b", "c"), } }'
    with pytest.raises(CannotRead, match="cannot read this form"):
        rust_status(status)
    head = "let (resolution, target, reason) = match target {"
    for arm in (
        'Some(T::A) => (concat!("lo", "cal"), x)',
        "Some(T::A) => ('c', x)",
        "None => value",
    ):
        with pytest.raises(CannotRead, match="cannot read this form"):
            rust_import_resolutions(f"{head} {arm}, }}")
