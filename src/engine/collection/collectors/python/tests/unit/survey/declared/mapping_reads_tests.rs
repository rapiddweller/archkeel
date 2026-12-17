// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn a_comprehension_that_exposes_the_receiver_opens_the_mapping() {
    use super::super::member_scope::AttributeUses;
    for (member, closed) in [("run", true), ("__dict__", false), ("__class__", false)] {
        let source =
            format!("a = [v.{member} for v in m.values()]\na[0]['run'] = other\nreturn m[0].run");
        let tree = ruff_python_parser::parse_module(&source)
            .unwrap()
            .into_syntax();
        let uses = AttributeUses::of(&tree.body, None);
        let (last, _) = uses.attributes.last().unwrap();
        assert_eq!(
            uses.mappings.owner(&last.value).is_some(),
            closed,
            "{member}"
        );
    }
}
