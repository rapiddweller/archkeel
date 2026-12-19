// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use crate::survey::targets::tests::survey_of;
use archkeel_source::test_tree::Tree;

#[test]
fn receiver_navigation_respects_scope_and_method_kind() {
    let tree = Tree::new(&[(
        "src/pkg/ui.py",
        r"
class View:
    def draw(self): pass
    def run(this):
        this.draw()
        def inner(this):
            this.draw()
        return lambda this: this.draw()
    def replaced(self):
        self = another()
        self.draw()
    @staticmethod
    def utility(self):
        self.draw()
    @classmethod
    def construct(cls):
        cls.draw()
    def unknown(self):
        self.external()
        self.utility()
",
    )]);
    let found = survey_of(&tree, &["src"], "pkg", true);
    let rows: Vec<_> = found
        .source_call_candidates
        .into_iter()
        .filter(|c| {
            !matches!(
                c.binding,
                archkeel_facts::nested::NavigationBinding::Analyzer { .. }
            )
        })
        .collect();
    assert_eq!(rows.len(), 1);
    assert_eq!(
        (&*rows[0].expression, &*rows[0].target),
        ("this.draw", "pkg.ui.View.draw")
    );
}
