// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The path rules of an inside reference. They read no file.

/// The parts of a relative POSIX path, as Python `PurePosixPath(value).parts` gives them: no empty
/// part and no `.` part.
fn parts(value: &str) -> Vec<&str> {
    value
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect()
}

/// A safe reference is not absolute and has no backslash or `..` part.
fn relative(value: &str) -> bool {
    !value.starts_with('/') && !value.contains('\\') && !value.split('/').any(|part| part == "..")
}

/// The repository path that a reference names, or `None` when it names no file.
pub(crate) fn identity(value: &str) -> Option<String> {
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
