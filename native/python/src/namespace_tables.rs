// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The shared namespace exposure names of the Python collector.

pub(crate) const GLOBAL: [&str; 9] = [
    "globals",
    "builtins.globals",
    "exec",
    "builtins.exec",
    "eval",
    "builtins.eval",
    "__builtins__",
    "__import__",
    "builtins.__import__",
];
pub(crate) const LOCAL: [&str; 4] = ["locals", "vars", "builtins.locals", "builtins.vars"];
pub(crate) const GLOBALS: [&str; 2] = ["globals", "builtins.globals"];
