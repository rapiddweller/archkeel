// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::{Binding, Citation, FactBinding, Shapes, Unproven, linked};
use archkeel_facts::ids::FactId;

#[test]
fn a_shape_links_only_a_definition_that_the_scan_holds() {
    let mut ids = Shapes::new();
    let key = ("src/model.ts".to_owned(), 3, "Page".to_owned());
    let target = "src/model.ts#Page".to_owned();
    let held = Binding::Defined {
        target: target.clone(),
        definition: Citation::Line {
            file: key.0.clone(),
            line: key.1,
        },
    };
    let missing = FactBinding::Unproven {
        cause: Unproven::MissingDefinition,
    };
    assert_eq!(linked(&held, &ids), missing);
    let id = FactId::new("TSDEF-page");
    ids.insert(key.clone(), Some(id.clone()));
    assert_eq!(
        linked(&held, &ids),
        FactBinding::Defined {
            target,
            definition_id: Some(id)
        }
    );
    ids.insert(key, None);
    assert_eq!(linked(&held, &ids), missing);
}
