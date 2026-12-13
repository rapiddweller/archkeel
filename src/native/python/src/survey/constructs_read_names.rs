// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The names of other packages that the survey reads as no `Any` (AD-3950). Each row is a claim
//! about code that ArchKeel does not read. The AD states the reason and the version of each group.
//! A name that is not in the table keeps the hold, also a name of the standard library.

/// The qualified names, as an import binds them, that are no `Any`.
const KNOWN: &[&str] = &[
    // pydantic 2.10.5: a class.
    "pydantic.BaseModel",
    // pydantic 2.10.5: `Annotated[<builtin>, Strict()]`.
    "pydantic.StrictStr",
    "pydantic.StrictInt",
    "pydantic.StrictFloat",
    "pydantic.StrictBool",
    "pydantic.StrictBytes",
    // pydantic 2.10.5: a union of `str`, `bool`, `int`, `float`, `None` and itself.
    "pydantic.JsonValue",
    // lxml 5.3.1: a class.
    "lxml.etree._Element",
    // Standard library: each name is a class in Python 3.10 to 3.13 (`inspect.isclass`).
    "ast.AST",
    "ast.expr",
    "ast.stmt",
    "argparse.ArgumentParser",
    "argparse.Namespace",
    "collections.OrderedDict",
    "collections.defaultdict",
    "collections.deque",
    "collections.abc.Container",
    "collections.abc.Hashable",
    "collections.abc.Iterable",
    "collections.abc.KeysView",
    "collections.abc.Mapping",
    "collections.abc.Sequence",
    "collections.abc.Set",
    "collections.abc.Sized",
    "contextlib.AbstractContextManager",
    "contextlib.ExitStack",
    "decimal.Decimal",
    "enum.Enum",
    "fractions.Fraction",
    "io.BytesIO",
    "io.IOBase",
    "io.StringIO",
    "io.TextIOBase",
    "json.JSONDecoder",
    "json.JSONEncoder",
    "logging.Handler",
    "logging.Logger",
    "os.PathLike",
    "os.stat_result",
    "queue.Queue",
    "re.Match",
    "re.Pattern",
    "sqlite3.Connection",
    "sqlite3.Cursor",
    "subprocess.CompletedProcess",
    "subprocess.Popen",
    "threading.Event",
    "threading.Thread",
    "types.ModuleType",
    "types.TracebackType",
    "uuid.UUID",
];

pub(super) fn contains(target: &str) -> bool {
    KNOWN.contains(&target)
}
