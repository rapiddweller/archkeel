// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The scan settings declared at a component boundary.

use crate::error::{invalid, Parsed};
use crate::json::Object;
use crate::policy::reference::safe;
use crate::read::{nonempty_field, present, strings_field, text};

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

pub(crate) fn parse_scan_scope(item: &Object) -> Parsed<ScanScope> {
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
    use crate::{parse_node, NODE_SCHEMA};

    fn node(scan: &str) -> String {
        format!(
            r#"{{"schema":"{NODE_SCHEMA}","id":"shop","responsibilities":[],
            "forbidden_responsibilities":[],"scan":{scan}}}"#
        )
    }

    #[test]
    fn scan_scope_rejects_bad_paths_and_unknown_keys() {
        for input in [
            r#"{"language":"rust","roots":["../x"],"namespace":""}"#,
            r#"{"language":"rust","roots":[],"namespace":""}"#,
            r#"{"language":"rust","roots":["src"],"namespace":"","extra":true}"#,
            r#"{"language":"rust","roots":["src"],"namespace":"","tsconfig":"/x"}"#,
        ] {
            assert!(parse_node(node(input).as_bytes()).is_err());
        }
        let input = r#"{"language":"future","roots":["."],"namespace":""}"#;
        assert!(parse_node(node(input).as_bytes()).is_ok());
    }
}
