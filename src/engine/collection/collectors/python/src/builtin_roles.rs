// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The Python builtin names that the collector knows: one table, one flag for each role.
//!
//! A builtin name is written once. The table holds each builtin function, class and exception
//! (`is_builtin`). A reader asks for the names of its role (`named`) or whether a name has the
//! role (`has`). The roles differ on purpose: each one is a fact that a proof reads, and the doc
//! of the role says which.

/// The role of a builtin name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Role(u16);

impl Role {
    /// A call of the name makes an instance of that type, never another object.
    pub(crate) const VALUE_CALL: Role = Role(1);
    /// An annotation or a default can read the name as a type or a value; a module that binds the
    /// name makes its text name something else.
    pub(crate) const ANNOTATION: Role = Role(1 << 1);
    /// A written type can name the class. Another builtin is a name with no proof.
    pub(crate) const WRITTEN_TYPE: Role = Role(1 << 2);
    /// The primitives among the builtin classes.
    pub(crate) const PRIMITIVE: Role = Role(1 << 3);
    /// A call gives a scalar, whatever the arguments are.
    pub(crate) const SCALAR_CALL: Role = Role(1 << 4);
    /// A call gives a container of its arguments.
    pub(crate) const CONTAINER_CALL: Role = Role(1 << 5);
    /// A module-level `def` of the name is not the builtin: the shared namespace exposure reads it.
    pub(crate) const NAME_CONTAINER: Role = Role(1 << 6);
    /// The builtin only reads the mapping that it receives.
    pub(crate) const MAPPING_READER: Role = Role(1 << 7);
    /// The builtin class is an exception class.
    pub(crate) const EXCEPTION: Role = Role(1 << 8);
}

use Role as R;

const fn roles(parts: &[Role]) -> u16 {
    let mut flags = 0;
    let mut index = 0;
    while index < parts.len() {
        flags |= parts[index].0;
        index += 1;
    }
    flags
}

/// The roles of the five scalar classes that a call makes and a written type names.
const SCALAR: u16 = roles(&[
    R::VALUE_CALL,
    R::ANNOTATION,
    R::WRITTEN_TYPE,
    R::PRIMITIVE,
    R::SCALAR_CALL,
]);
/// The roles of the five container classes.
const CONTAINER: u16 = roles(&[
    R::VALUE_CALL,
    R::ANNOTATION,
    R::WRITTEN_TYPE,
    R::CONTAINER_CALL,
]);

/// Each builtin name with its roles. The order of the rows is the order in which the annotation
/// readers list the names that a module shadows. A name with no role is still a builtin.
const TABLE: &[(&str, u16)] = &[
    ("int", SCALAR),
    ("str", SCALAR),
    ("float", SCALAR),
    ("bool", SCALAR),
    ("bytes", SCALAR),
    ("bytearray", roles(&[R::ANNOTATION])),
    (
        "complex",
        roles(&[R::ANNOTATION, R::WRITTEN_TYPE, R::PRIMITIVE, R::SCALAR_CALL]),
    ),
    (
        "list",
        CONTAINER | roles(&[R::NAME_CONTAINER, R::MAPPING_READER]),
    ),
    ("dict", CONTAINER | roles(&[R::MAPPING_READER])),
    (
        "set",
        CONTAINER | roles(&[R::NAME_CONTAINER, R::MAPPING_READER]),
    ),
    ("frozenset", CONTAINER | roles(&[R::NAME_CONTAINER])),
    (
        "tuple",
        CONTAINER | roles(&[R::NAME_CONTAINER, R::MAPPING_READER]),
    ),
    ("object", roles(&[R::ANNOTATION, R::WRITTEN_TYPE])),
    ("type", roles(&[R::ANNOTATION])),
    ("range", roles(&[R::ANNOTATION])),
    ("slice", roles(&[R::ANNOTATION])),
    ("memoryview", roles(&[R::ANNOTATION])),
    ("property", roles(&[R::ANNOTATION])),
    (
        "sorted",
        roles(&[R::CONTAINER_CALL, R::NAME_CONTAINER, R::MAPPING_READER]),
    ),
    (
        "len",
        roles(&[R::SCALAR_CALL, R::NAME_CONTAINER, R::MAPPING_READER]),
    ),
    ("repr", roles(&[R::SCALAR_CALL])),
    ("hash", roles(&[R::SCALAR_CALL])),
    ("ord", roles(&[R::SCALAR_CALL])),
    ("abs", 0),
    ("all", 0),
    ("any", 0),
    ("ascii", 0),
    ("bin", 0),
    ("callable", 0),
    ("chr", 0),
    ("classmethod", 0),
    ("compile", 0),
    ("delattr", 0),
    ("dir", 0),
    ("divmod", 0),
    ("enumerate", 0),
    ("eval", 0),
    ("exec", 0),
    ("filter", 0),
    ("format", 0),
    ("getattr", 0),
    ("globals", 0),
    ("hasattr", 0),
    ("hex", 0),
    ("id", 0),
    ("input", 0),
    ("isinstance", 0),
    ("issubclass", 0),
    ("iter", 0),
    ("locals", 0),
    ("map", 0),
    ("max", 0),
    ("min", 0),
    ("next", 0),
    ("oct", 0),
    ("open", 0),
    ("pow", 0),
    ("print", 0),
    ("reversed", 0),
    ("round", 0),
    ("setattr", 0),
    ("staticmethod", 0),
    ("sum", 0),
    ("super", 0),
    ("vars", 0),
    ("zip", 0),
    ("ArithmeticError", roles(&[R::EXCEPTION])),
    ("AssertionError", roles(&[R::EXCEPTION])),
    ("AttributeError", roles(&[R::EXCEPTION])),
    ("BaseException", roles(&[R::EXCEPTION])),
    ("BlockingIOError", roles(&[R::EXCEPTION])),
    ("BrokenPipeError", roles(&[R::EXCEPTION])),
    ("BufferError", roles(&[R::EXCEPTION])),
    ("BytesWarning", roles(&[R::EXCEPTION])),
    ("ChildProcessError", roles(&[R::EXCEPTION])),
    ("ConnectionAbortedError", roles(&[R::EXCEPTION])),
    ("ConnectionError", roles(&[R::EXCEPTION])),
    ("ConnectionRefusedError", roles(&[R::EXCEPTION])),
    ("ConnectionResetError", roles(&[R::EXCEPTION])),
    ("DeprecationWarning", roles(&[R::EXCEPTION])),
    ("EOFError", roles(&[R::EXCEPTION])),
    ("EnvironmentError", roles(&[R::EXCEPTION])),
    ("Exception", roles(&[R::EXCEPTION])),
    ("FileExistsError", roles(&[R::EXCEPTION])),
    ("FileNotFoundError", roles(&[R::EXCEPTION])),
    ("FloatingPointError", roles(&[R::EXCEPTION])),
    ("FutureWarning", roles(&[R::EXCEPTION])),
    ("GeneratorExit", roles(&[R::EXCEPTION])),
    ("IOError", roles(&[R::EXCEPTION])),
    ("ImportError", roles(&[R::EXCEPTION])),
    ("ImportWarning", roles(&[R::EXCEPTION])),
    ("IndentationError", roles(&[R::EXCEPTION])),
    ("IndexError", roles(&[R::EXCEPTION])),
    ("InterruptedError", roles(&[R::EXCEPTION])),
    ("IsADirectoryError", roles(&[R::EXCEPTION])),
    ("KeyError", roles(&[R::EXCEPTION])),
    ("KeyboardInterrupt", roles(&[R::EXCEPTION])),
    ("LookupError", roles(&[R::EXCEPTION])),
    ("MemoryError", roles(&[R::EXCEPTION])),
    ("ModuleNotFoundError", roles(&[R::EXCEPTION])),
    ("NameError", roles(&[R::EXCEPTION])),
    ("NotADirectoryError", roles(&[R::EXCEPTION])),
    ("NotImplementedError", roles(&[R::EXCEPTION])),
    ("OSError", roles(&[R::EXCEPTION])),
    ("OverflowError", roles(&[R::EXCEPTION])),
    ("PendingDeprecationWarning", roles(&[R::EXCEPTION])),
    ("PermissionError", roles(&[R::EXCEPTION])),
    ("ProcessLookupError", roles(&[R::EXCEPTION])),
    ("RecursionError", roles(&[R::EXCEPTION])),
    ("ReferenceError", roles(&[R::EXCEPTION])),
    ("ResourceWarning", roles(&[R::EXCEPTION])),
    ("RuntimeError", roles(&[R::EXCEPTION])),
    ("RuntimeWarning", roles(&[R::EXCEPTION])),
    ("StopAsyncIteration", roles(&[R::EXCEPTION])),
    ("StopIteration", roles(&[R::EXCEPTION])),
    ("SyntaxError", roles(&[R::EXCEPTION])),
    ("SyntaxWarning", roles(&[R::EXCEPTION])),
    ("SystemError", roles(&[R::EXCEPTION])),
    ("SystemExit", roles(&[R::EXCEPTION])),
    ("TabError", roles(&[R::EXCEPTION])),
    ("TimeoutError", roles(&[R::EXCEPTION])),
    ("TypeError", roles(&[R::EXCEPTION])),
    ("UnboundLocalError", roles(&[R::EXCEPTION])),
    ("UnicodeDecodeError", roles(&[R::EXCEPTION])),
    ("UnicodeEncodeError", roles(&[R::EXCEPTION])),
    ("UnicodeError", roles(&[R::EXCEPTION])),
    ("UnicodeTranslateError", roles(&[R::EXCEPTION])),
    ("UnicodeWarning", roles(&[R::EXCEPTION])),
    ("UserWarning", roles(&[R::EXCEPTION])),
    ("ValueError", roles(&[R::EXCEPTION])),
    ("Warning", roles(&[R::EXCEPTION])),
    ("ZeroDivisionError", roles(&[R::EXCEPTION])),
];

/// The names that have the role, in the order of the table.
pub(crate) fn named(role: Role) -> impl Iterator<Item = &'static str> {
    TABLE
        .iter()
        .filter(move |(_, flags)| flags & role.0 != 0)
        .map(|(name, _)| *name)
}

/// True when the name has the role.
pub(crate) fn has(name: &str, role: Role) -> bool {
    named(role).any(|candidate| candidate == name)
}

/// True when the name is a builtin function, class or exception.
pub(crate) fn is_builtin(name: &str) -> bool {
    TABLE.iter().any(|(candidate, _)| *candidate == name)
}
