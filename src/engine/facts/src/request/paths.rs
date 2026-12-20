// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Validate collection roots and resolver paths before reading project inputs.

use crate::identity::inside;

pub(super) fn check_roots(roots: &[String]) -> Result<(), String> {
    for root in roots {
        relative(root, "scope.roots")?;
    }
    // Linear and sorted, not pairwise: a request may carry some hundred thousand roots.
    let mut seen = std::collections::HashSet::new();
    if !roots.iter().all(|root| seen.insert(root)) {
        return Err("scope.roots must not repeat".to_owned());
    }
    let mut parts: Vec<Vec<&str>> = roots.iter().map(|root| path_parts(root)).collect();
    parts.sort_unstable();
    // A path sorts directly before its extensions, so an overlap is always a neighbour pair.
    if parts.windows(2).any(|pair| nested(&pair[0], &pair[1])) {
        return Err("scope.roots must not overlap".to_owned());
    }
    Ok(())
}

/// Whether one path is a proper prefix of the other.
fn nested(left: &[&str], right: &[&str]) -> bool {
    let (short, long) = if left.len() <= right.len() {
        (left, right)
    } else {
        (right, left)
    };
    short.len() < long.len() && long.starts_with(short)
}

pub(super) fn text(value: &str, label: &str) -> Result<(), String> {
    if value.is_empty() || value.contains('\0') {
        return Err(format!("{label} must be a nonempty string"));
    }
    Ok(())
}

pub(super) fn relative(path: &str, label: &str) -> Result<(), String> {
    text(path, label)?;
    if !inside(path) {
        return Err(format!("{label} must stay inside the source tree"));
    }
    Ok(())
}

// The parts PurePosixPath keeps: no empty part and no "." part.
fn path_parts(path: &str) -> Vec<&str> {
    path.split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect()
}

pub(super) fn is_absolute(root: &str) -> bool {
    let bytes = root.as_bytes();
    let posix = root.starts_with('/') && !root.contains('\\');
    let drive = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'/' | b'\\');
    let unc = root.starts_with("\\\\") || root.starts_with("//");
    let windows = (drive || unc) && !(root.contains('/') && root.contains('\\'));
    posix || windows
}
