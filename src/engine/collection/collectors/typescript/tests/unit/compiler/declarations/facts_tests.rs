// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::{
    Binding, Citation, FactBinding, Shape, Shapes, TypeShape, Unproven, linked, return_shape,
};
use archkeel_facts::ids::FactId;

#[test]
fn only_async_returns_await_the_library_promise() {
    let promise = |binding| Shape::Applied {
        text: "Promise<string>".into(),
        head: Box::new(Shape::Named {
            text: "Promise".into(),
            binding,
        }),
        args: vec![Shape::Primitive {
            text: "string".into(),
            name: "string",
        }],
    };
    let ids = Shapes::new();
    let library = promise(Binding::Builtin { target: "Promise" });
    assert!(
        matches!(return_shape(&library, true, &ids), Some(TypeShape::Primitive { name, .. }) if name == "text")
    );
    assert!(matches!(
        return_shape(&library, false, &ids),
        Some(TypeShape::Applied { .. })
    ));
    let local = promise(Binding::Imported {
        target: "custom#Promise".into(),
    });
    assert_eq!(return_shape(&local, true, &ids), None);
}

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
