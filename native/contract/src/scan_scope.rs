// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The scan settings declared at a component boundary.

use crate::error::{invalid, Parsed};
use crate::json::Json;
use crate::policy::reference::safe;
use crate::read::{fields, nonempty_field, present, strings_field, text};

record!(
    pub(crate),
    /// The scan settings of one measurement boundary.
    ScanScope {
        /// The stated language. Collect validates its vocabulary when it uses this scope.
        language: String,
        /// The repository-relative source roots.
        roots: Vec<String>,
        /// The stated namespace.
        namespace: String,
        /// The repository-relative TypeScript configuration, when stated.
        tsconfig: Option<String>,
    }
);

pub(crate) fn parse_scan_scope(raw: &Json) -> Parsed<ScanScope> {
    let item = fields(
        raw,
        &["language", "roots", "namespace"],
        &["tsconfig"],
        "scan",
    )?;
    let roots: Vec<String> = strings_field(item, "roots", "scan", true)?;
    if roots.iter().any(|path| !safe(path) && path != ".") {
        return Err(invalid("scan.roots must be safe repository paths"));
    }
    let tsconfig = crate::json::field(item, "tsconfig")
        .map(|value| {
            let path: String = crate::read::nonempty(value, "scan.tsconfig")?;
            if !safe(&path) {
                return Err(invalid("scan.tsconfig must be a safe repository path"));
            }
            Ok(path)
        })
        .transpose()?;
    Ok(ScanScope {
        language: nonempty_field(item, "language", "scan")?,
        roots,
        namespace: text(present(item, "namespace", "scan")?, "scan.namespace")?.to_owned(),
        tsconfig,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_scope_rejects_bad_paths_and_unknown_keys() {
        for input in [
            r#"{"language":"rust","roots":["../x"],"namespace":""}"#,
            r#"{"language":"rust","roots":[],"namespace":""}"#,
            r#"{"language":"rust","roots":["src"],"namespace":"","extra":true}"#,
            r#"{"language":"rust","roots":["src"],"namespace":"","tsconfig":"/x"}"#,
        ] {
            assert!(parse_scan_scope(&crate::json::read(input.as_bytes()).unwrap()).is_err());
        }
        let input = br#"{"language":"future","roots":["."],"namespace":""}"#;
        assert!(parse_scan_scope(&crate::json::read(input).unwrap()).is_ok());
    }
}
