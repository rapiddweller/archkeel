// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::{Binding, Citation, Shape, Shapes, TypeShape, Unproven, return_shape, shape_of};
use archkeel_facts::ids::FactId;

#[test]
fn only_async_returns_await_the_library_promise() {
    let promise = |binding| Shape::Applied {
        text: "Promise<string>".into(),
        head: Box::new(Shape::Known(TypeShape::Named {
            text: "Promise".into(),
            binding,
        })),
        args: vec![Shape::Known(TypeShape::Primitive {
            text: "string".into(),
            name: "text".into(),
        })],
    };
    let ids = Shapes::new();
    let library = promise(Binding::Builtin {
        target: "future".into(),
    });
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
    let held = Shape::Defined {
        text: "Page".into(),
        name: key.2.clone(),
        definition: Citation::Line {
            file: key.0.clone(),
            line: key.1,
        },
    };
    let page = |binding| TypeShape::Named {
        text: "Page".into(),
        binding,
    };
    let missing = page(Binding::Unproven {
        cause: Unproven::MissingDefinition,
    });
    assert_eq!(shape_of(&held, &ids), missing);
    let id = FactId::new("TSDEF-page");
    ids.insert(key.clone(), Some(id.clone()));
    assert_eq!(
        shape_of(&held, &ids),
        page(Binding::Defined {
            target,
            definition_id: Some(id)
        })
    );
    ids.insert(key, None);
    assert_eq!(shape_of(&held, &ids), missing);
}
