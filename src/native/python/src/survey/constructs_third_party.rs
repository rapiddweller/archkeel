// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The third-party names that the survey reads without reading the package (AD-3950). Each row is
//! a claim about code that ArchKeel does not read. The AD states the reason of each row and the
//! version of the package in which the definition was read.

/// The only third-party names, as an import binds them, that the survey treats as no `Any`.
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
];

pub(super) fn contains(target: &str) -> bool {
    KNOWN.contains(&target)
}
