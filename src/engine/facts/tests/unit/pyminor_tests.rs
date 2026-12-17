// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn each_supported_minor_selects_only_its_own_rules() {
    for minor in [
        PyMinor::Py311,
        PyMinor::Py312,
        PyMinor::Py313,
        PyMinor::Py314,
    ] {
        let decoded = PyMinor::decode(&minor.number().to_string()).unwrap();
        assert_eq!(decoded, minor);
        let version = PythonVersion::try_from(format!("3.{}.12", minor.number())).unwrap();
        assert_eq!(version.minor(), minor);
        assert_eq!(version.as_str(), format!("3.{}.12", minor.number()));
    }
    for minor in ["10", "15", "999", "oops"] {
        assert!(PyMinor::decode(minor).unwrap_err().contains("Python minor"));
    }
}
