// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The repository path checks of `ir/contract_paths.py`, without file system access.

/// `contract_relative_path(value) is not None`: not absolute, no `..` segment and no backslash.
fn relative(value: &str) -> bool {
    !value.starts_with('/') && !value.contains('\\') && !value.split('/').any(|part| part == "..")
}

/// `str(PurePosixPath(value)) == value` for a relative path: no empty or `.` segment, and `.`
/// for an empty path.
fn normal(value: &str) -> bool {
    let parts: Vec<&str> = value
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    let joined = if parts.is_empty() {
        ".".to_owned()
    } else {
        parts.join("/")
    };
    joined == value
}

/// A file path of a module entity: relative and written in its normal form.
pub(crate) fn normal_relative_path(value: &str) -> bool {
    relative(value) && normal(value)
}
