// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::measure;
use archkeel_facts::envelope::Coverage;
use archkeel_facts::measures::FileMeasures;

#[test]
fn rejects_missing_duplicate_and_inconsistent_rows() {
    let mut coverage = Coverage::of((1, 1), vec!["a.py".into()], vec![]);
    assert!(measure(&coverage).is_none());
    let row = FileMeasures {
        file: "a.py".into(),
        module: archkeel_facts::ids::ModuleName::new("a"),
        calls_total: 2,
        calls_unresolved: 2,
        unresolved_name: 2,
        ..FileMeasures::default()
    };
    coverage.measures = Some(vec![row.clone()]);
    assert_eq!(measure(&coverage).unwrap().calls_unresolved, 2);
    coverage.measures = Some(vec![row.clone(), row.clone()]);
    assert!(measure(&coverage).is_none());
    coverage.measures = Some(vec![FileMeasures {
        calls_total: 3,
        ..row
    }]);
    assert!(measure(&coverage).is_none());
    coverage.files_parsed = 0;
    assert!(measure(&coverage).is_none());
}
