// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Declared scan scope and empty configuration stubs (OD-4).

use toml::{Table, Value};

/// Scan settings declared in a contract node or derived from deterministic project evidence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DeclaredScan {
    pub(crate) language: String,
    pub(crate) roots: Vec<String>,
    pub(crate) namespace: String,
    pub(crate) tsconfig: Option<String>,
}

impl DeclaredScan {
    pub(crate) fn from_tuple(
        scan: Option<(&str, &[String], &str, Option<&str>)>,
    ) -> Option<DeclaredScan> {
        scan.map(|(language, roots, namespace, tsconfig)| DeclaredScan {
            language: language.to_owned(),
            roots: roots.to_vec(),
            namespace: namespace.to_owned(),
            tsconfig: tsconfig.map(str::to_owned),
        })
    }
}

/// True when `payload` is a valid TOML file whose only table is an empty `[scan]` placeholder
/// (optionally containing only the shell's `root` locator) with no measurement settings.
pub(crate) fn is_empty_scan_stub(payload: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(payload) else {
        return false;
    };
    let Ok(raw) = text.parse::<Table>() else {
        return false;
    };
    if raw.len() != 1 {
        return false;
    }
    let Some(Value::Table(scan)) = raw.get("scan") else {
        return false;
    };
    scan.is_empty() || (scan.len() == 1 && scan.contains_key("root"))
}
