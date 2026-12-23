// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The repository path checks of `ir/contract_paths.py` and of an inside reference, without file
//! system access.

/// The parts of a relative POSIX path, as Python `PurePosixPath(value).parts` gives them: no empty
/// part and no `.` part.
fn parts(value: &str) -> Vec<&str> {
    value
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect()
}

/// `contract_relative_path(value) is not None`: not absolute, no `..` segment and no backslash.
fn relative(value: &str) -> bool {
    !value.starts_with('/') && !value.contains('\\') && !value.split('/').any(|part| part == "..")
}

/// `str(PurePosixPath(value)) == value` for a relative path: no empty or `.` segment, and `.`
/// for an empty path.
fn normal(value: &str) -> bool {
    let parts = parts(value);
    if parts.is_empty() {
        value == "."
    } else {
        parts.join("/") == value
    }
}

/// A file path of a module entity: relative and written in its normal form.
pub(crate) fn normal_relative_path(value: &str) -> bool {
    relative(value) && normal(value)
}

/// The repository path that a reference names, or `None` when it names no file.
fn identity(value: &str) -> Option<String> {
    let parts = parts(value);
    (relative(value) && !value.contains('\0') && !parts.is_empty()).then(|| parts.join("/"))
}

/// A reference that a mount can read: its text is its identity. `./deep.json`, `a//deep.json`,
/// `a/./deep.json` and `deep.json/` name the file of `deep.json`, but they are another text, so a
/// mount with one of them is refused (#1067). A reference with a `:` is refused too. `identity`
/// itself refuses `""`, `.` and `..`.
pub(crate) fn safe(value: &str) -> bool {
    identity(value).as_deref() == Some(value) && !value.contains(':')
}
